use serde_json::json;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::signal::unix::{signal, Signal, SignalKind};
use tokio::sync::broadcast;
use venomap_core::constants::USB_VID_RAZER;
use venomap_core::devices::{self, NormalModeHint};
use venomap_core::error::ErrorCode;
use venomap_core::import::import_on_first_run;
use venomap_core::ipc::{EventMethod, Method};
use venomap_core::keymap::KeyMap;
use venomap_core::keymap::{
    mouse_button_to_evdev, v2_pro_thumb_pass_on_code, EV_KEY, EV_REL, REL_WHEEL,
};
use venomap_core::lighting::LightingClient;
use venomap_core::paths::Paths;
use venomap_core::record::RecordReason;
use venomap_core::remap::{Clock, RawEvent, RemapEngine};
use venomap_core::store::read_active_id;
use venomap_core::store::{
    read_lighting_sync, read_side_plate, read_stick_rotation, write_side_plate,
};
use venomap_core::types::{DeviceModel, MouseButton, ScrollDir, SidePlate};
use venomap_daemon::device::{
    busy_decision, classify_device_io, detect_status, device_ui_state, enumerate_supported,
    grab_conflict_status_value, lookup_event_holders, pick_first, pid_rank, scan_interval_ms,
    snapshot_changed, BusyDecision, DetectStatus, Detected, DeviceIoKind, DeviceUiState,
};
use venomap_daemon::extra_input::{
    evdev_interface_number, find_hid_paths, restore_normal_mode, ExtraInput,
};
use venomap_daemon::handler::{handle_request, reapply_device_settings, DaemonState};
use venomap_daemon::perms::{probe_evdev_readable, probe_uinput};
use venomap_daemon::playback::{
    commit_if_engine_replaced, remap_physical_event, tick_engine, EngineEpoch,
};
use venomap_daemon::server::{
    accept_loop, bind_exclusive, emit_event, flush_dpi_event, forward_slot_events,
    listen_error_code, Slot, Slots,
};
use venomap_daemon::spawn_ui::UiSupervisor;
use venomap_daemon::tray::{
    active_profile_name, profiles_from_rows, spawn_tray, TrayCmd, TrayDevice, TrayProfile,
};
use venomap_daemon::uinput_sink::{token_from_evdev, UinputSink};
use venomap_daemon::{daemon_lighting, set_daemon_lighting_usb, DaemonLighting};
use venomap_daemon::{log, tray};

const POLL_INTERVAL_MS: u64 = 250;
const POLL_INTERVAL: Duration = Duration::from_millis(POLL_INTERVAL_MS);
const TICK_INTERVAL_MS: u64 = 10;
const TICK_INTERVAL: Duration = Duration::from_millis(TICK_INTERVAL_MS);
const KEY_DOWN: i32 = 1;
const EV_SYN: u16 = 0;
const SUCCESS_EXIT: i32 = 0;
const FAILURE_EXIT: i32 = 1;

struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        now_ms()
    }

    fn sleep_ms(&mut self, ms: u64) {
        if ms > 0 {
            std::thread::sleep(Duration::from_millis(ms));
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Every profile the window would list, as the tray needs them. It goes
/// through the same request the window uses, so the two never disagree about
/// which profiles there are or what they are called.
fn tray_profiles<L: LightingClient>(state: &mut DaemonState<L>) -> Vec<TrayProfile> {
    match handle_request(state, Method::ListProfiles, json!({}), now_ms()) {
        Ok(result) => profiles_from_rows(&result),
        Err(code) => {
            log::write(&code.log_line(None));
            Vec::new()
        }
    }
}

/// Each connected device with its profile list and the name of the live
/// one, read together so the submenu and the tooltip come from the same
/// moment.
fn tray_devices<L: LightingClient>(slots: &[Slot<L>]) -> Vec<TrayDevice> {
    slots
        .iter()
        .filter_map(|slot| {
            let mut st = slot.state.lock().ok()?;
            if !st.device_present {
                return None;
            }
            let profiles = tray_profiles(&mut st);
            let profile_name = active_profile_name(st.active_id.as_deref(), &profiles);
            Some(TrayDevice {
                model: slot.model,
                name: slot.model.spec().name.to_owned(),
                profile_name,
                profiles,
                battery: st.battery,
            })
        })
        .collect()
}

const USB_ID_HEX_WIDTH: usize = 4;

fn usb_id_hex(id: u16) -> String {
    format!("{id:0width$x}", width = USB_ID_HEX_WIDTH)
}

fn device_event_params<L: LightingClient>(state: &DaemonState<L>) -> serde_json::Value {
    if !state.device_present {
        return json!({
            "present": false, "model": null, "vid": null, "pid": null, "slot": state.slot,
        });
    }
    match state.model {
        Some(model) => json!({
            "present": true,
            "model": model,
            "vid": usb_id_hex(USB_VID_RAZER),
            "pid": usb_id_hex(state.usb_pid.unwrap_or(model.usb_pid())),
            "slot": state.slot,
            "side_plate": state.side_plate,
        }),
        None => json!({
            "present": true, "model": null, "vid": null, "pid": null, "slot": state.slot,
        }),
    }
}

#[tokio::main]
async fn main() {
    // A machine can have more than one thing set to start the daemon at
    // login. The first one to take the lock does the work and the rest find
    // it already running, which is the wanted outcome, not a failure. Saying
    // so with a success code keeps a service manager from starting them
    // again and again.
    let code = match run().await {
        Ok(()) | Err(ErrorCode::AlreadyRunning) => SUCCESS_EXIT,
        Err(_) => FAILURE_EXIT,
    };
    std::process::exit(code);
}

async fn run() -> Result<(), ErrorCode> {
    let paths = Paths::from_env();
    log::init(&paths.log_file);

    // The lock has to outlive the socket: dropping it would let a second
    // daemon in while this one is still running.
    let (listener, _instance_lock) = match bind_exclusive(&paths.socket) {
        Ok(held) => held,
        Err(err) => {
            let code = listen_error_code(&err);
            log::write(&code.log_line(Some(&err.to_string())));
            return Err(code);
        }
    };

    // The first run brings profiles over from OpenTartarus and OpenNaga.
    if let Some(config_root) = paths.config_dir.parent() {
        if let Some(report) = import_on_first_run(&paths, config_root) {
            log::write(&format!(
                "imported: copied {:?}, converted {:?}",
                report.copied, report.converted
            ));
            for skipped in report.skipped {
                log::write(&format!("import skipped {skipped}"));
            }
        }
    }

    let mut uinput_ok = probe_uinput();
    let sink = if uinput_ok {
        match UinputSink::open() {
            Ok(sink) => Some(sink),
            Err(err) => {
                log::write(&err.log_line(None));
                uinput_ok = false;
                None
            }
        }
    } else {
        None
    };

    let (event_tx, _) = broadcast::channel(256);
    let mut events_rx = event_tx.subscribe();
    let stick_rotation_deg = read_stick_rotation(&paths);

    // One slot per supported model, plugged in or not. Each device loop
    // below watches for its own model; a profile is applied when the device
    // appears.
    let slots: Slots<DaemonLighting> = Arc::new(
        devices::all()
            .iter()
            .map(|spec| {
                let lighting = daemon_lighting(Some(USB_VID_RAZER), Some(spec.model.usb_pid()));
                let openrazer_available = lighting.available();
                let mut engine = RemapEngine::new(spec.model);
                engine.set_stick_rotation(stick_rotation_deg);
                let active_id = match read_active_id(&paths, spec.model) {
                    Ok(id) => id,
                    Err(code) => {
                        log::write(&code.log_line(None));
                        None
                    }
                };
                let state = DaemonState {
                    slot: spec.model,
                    paths: paths.clone(),
                    engine,
                    recorder: Default::default(),
                    lighting,
                    active_id,
                    device_present: false,
                    model: None,
                    usb_pid: None,
                    openrazer_available,
                    evdev_ok: true,
                    uinput_ok,
                    grab_conflict: None,
                    stick_rotation_deg,
                    side_plate: spec
                        .side_plate_interface
                        .and(read_side_plate(&paths, spec.model)),
                    battery: None,
                    dpi: Default::default(),
                };
                let (events, _) = broadcast::channel(64);
                forward_slot_events(spec.model, &events, event_tx.clone());
                Slot {
                    model: spec.model,
                    state: Arc::new(Mutex::new(state)),
                    epoch: Arc::new(EngineEpoch::new()),
                    events,
                }
            })
            .collect(),
    );

    let sink = Arc::new(Mutex::new(sink));
    let quit = Arc::new(AtomicBool::new(false));
    let clients = Arc::new(AtomicUsize::new(0));
    let (tray_tx, mut tray_rx) = tokio::sync::mpsc::unbounded_channel();

    let tray_icon = tray::VenomapTray::new(tray_devices(&slots), tray_tx.clone());
    let tray_handle = spawn_tray(tray_icon).await;
    let _tray_keep_alive = tray_tx;

    {
        let slots = Arc::clone(&slots);
        let events = event_tx.clone();
        let quit_flag = Arc::clone(&quit);
        let client_count = Arc::clone(&clients);
        tokio::spawn(async move {
            accept_loop(listener, slots, events, quit_flag, client_count).await;
        });
    }

    for slot in slots.iter() {
        let device_state = Arc::clone(&slot.state);
        let device_sink = Arc::clone(&sink);
        let events = slot.events.clone();
        let quit_flag = Arc::clone(&quit);
        let epoch = Arc::clone(&slot.epoch);
        let model = slot.model;
        std::thread::spawn(move || {
            device_loop(model, device_state, device_sink, events, quit_flag, epoch);
        });
    }

    {
        let slots = Arc::clone(&slots);
        let quit_flag = Arc::clone(&quit);
        std::thread::spawn(move || watch_batteries(&slots, &quit_flag));
    }

    {
        let slots = Arc::clone(&slots);
        let paths = paths.clone();
        std::thread::spawn(move || {
            reapply_lighting_sync(&paths);
            let watched = venomap_daemon::openrazer::watch_openrazer_devices(|| {
                reapply_lighting_sync(&paths);
                reapply_when_openrazer_gains_a_device(&slots)
            });
            if let Err(err) = watched {
                log::write(&format!("openrazer watch: {err}"));
            }
        });
    }

    let mut terminate = signal(SignalKind::terminate()).map_err(|err| {
        log::write(&ErrorCode::Io.log_line(Some(&err.to_string())));
        ErrorCode::Io
    })?;
    let mut ui = UiSupervisor::new();
    loop {
        tokio::select! {
            cmd = tray_rx.recv() => {
                match cmd {
                    Some(TrayCmd::Quit) => {
                        request_quit(&slots[0], &quit);
                        break;
                    }
                    None => {}
                    Some(TrayCmd::Open) => {
                        let connected = clients.load(Ordering::SeqCst) > 0;
                        if ui.ensure_open(connected) {
                            emit_event(&event_tx, EventMethod::FocusWindow, json!({}));
                        }
                    }
                    Some(TrayCmd::ApplyProfile(model, id)) => {
                        let Some(slot) = slots.iter().find(|slot| slot.model == model) else {
                            continue;
                        };
                        let applied = {
                            let mut st = slot.state.lock().expect("daemon state");
                            let result = handle_request(
                                &mut st,
                                Method::ApplyProfile,
                                json!({ "id": id }),
                                now_ms(),
                            );
                            commit_if_engine_replaced(
                                result.is_ok(),
                                Some(Method::ApplyProfile),
                                &slot.epoch,
                            );
                            flush_dpi_event(&mut st, &slot.events);
                            result.is_ok()
                        };
                        if applied {
                            emit_event(
                                &slot.events,
                                EventMethod::ProfileApplied,
                                json!({ "id": id }),
                            );
                        }
                    }
                }
            }
            event = events_rx.recv() => {
                let refresh = match event {
                    // A profile was applied, the set of profiles changed, a
                    // device came or went, or events were missed. In each
                    // case the tray is told again what it shows.
                    Ok(msg) => matches!(
                        msg.method,
                        EventMethod::ProfileApplied
                            | EventMethod::ProfilesChanged
                            | EventMethod::DeviceChanged
                    ),
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => true,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                };
                if refresh {
                    let devices = tray_devices(&slots);
                    if let Some(handle) = &tray_handle {
                        handle.update(|tray| tray.devices = devices).await;
                    }
                }
            }
            _ = stop_requested(&mut terminate) => {
                request_quit(&slots[0], &quit);
                break;
            }
        }
        if quit.load(Ordering::SeqCst) {
            break;
        }
    }

    quit.store(true, Ordering::SeqCst);
    restore_normal_mode();
    emit_event(&event_tx, EventMethod::DaemonStopping, json!({}));
    {
        let mut held = sink.lock().expect("uinput sink");
        *held = None;
    }
    let _ = std::fs::remove_file(&paths.socket);
    Ok(())
}

/// Resolves on Ctrl+C, or on the stop signal a service manager sends, so
/// both ends of a session leave the window told and the socket removed.
async fn stop_requested(terminate: &mut Signal) {
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = terminate.recv() => {}
    }
}

fn request_quit<L: LightingClient>(slot: &Slot<L>, quit: &AtomicBool) {
    if let Ok(mut st) = slot.state.lock() {
        let _ = handle_request(&mut st, Method::QuitDaemon, json!({}), now_ms());
    }
    emit_event(&slot.events, EventMethod::DaemonStopping, json!({}));
    quit.store(true, Ordering::SeqCst);
}

fn device_loop(
    model: DeviceModel,
    state: Arc<Mutex<DaemonState<DaemonLighting>>>,
    sink: Arc<Mutex<Option<UinputSink>>>,
    events: broadcast::Sender<venomap_core::ipc::EventMsg>,
    quit: Arc<AtomicBool>,
    epoch: Arc<EngineEpoch>,
) {
    let mut grabbed: Vec<evdev::Device> = Vec::new();
    let mut grabbed_ids: Option<(u16, u16, DeviceModel)> = None;
    let mut grabbed_nodes: Vec<PathBuf> = Vec::new();
    // Indexes into `grabbed` of gamepad nodes, and whether they are held.
    let mut gamepad_idx: Vec<usize> = Vec::new();
    let mut gamepad_held = false;
    let mut last_ui: Option<DeviceUiState> = None;
    // The device's driver mode and hidraw reader, if its spec has them, and
    // the indexes into `grabbed` of the interface where keys only arrive in
    // normal mode.
    let mut extra: Option<ExtraInput> = None;
    let mut boot_idx: Vec<usize> = Vec::new();
    // For a device that sends unknown codes in normal mode, the codes it
    // sends in driver mode.
    let unknown_key_hint = model.spec().normal_mode_hint == NormalModeHint::UnknownKey;
    let keymap = KeyMap::for_model(model);
    // A device whose spec holds nothing (lighting and performance only) has
    // no node whose read fails when it is unplugged, so it is looked for.
    let holds_nothing = model.spec().holds_nothing();
    // A mouse that comes wired and through a receiver is held on the
    // connection it ranks first. While the receiver is held, look now and
    // then for the cable, which takes over when it is plugged in.
    let has_two_connections = model.usb_pids().len() > 1;
    let mut last_connection_check = Instant::now();

    while !quit.load(Ordering::SeqCst) {
        poll_record_timeout(&state, &events);

        if grabbed_ids.is_none() {
            let detected = pick_first(
                enumerate_supported()
                    .into_iter()
                    .filter(|detected| detected.model == model)
                    .collect(),
            );
            let status = detect_status(detected.as_ref(), probe_evdev_readable);
            match (status, detected) {
                (DetectStatus::Present, Some(detected)) => match grab_nodes(&detected.nodes) {
                    Ok(devices) => {
                        grabbed = devices;
                        grabbed_ids = Some((detected.vid, detected.pid, detected.model));
                        grabbed_nodes = detected.nodes.clone();
                        gamepad_idx = grabbed_nodes
                            .iter()
                            .enumerate()
                            .filter(|(_, path)| detected.gamepad_nodes.contains(path))
                            .map(|(index, _)| index)
                            .collect();
                        gamepad_held = true;
                        let spec = detected.model.spec();
                        if spec.needs_driver_mode || spec.extra_input.is_some() {
                            let mut problems = Vec::new();
                            extra = Some(ExtraInput::start(
                                spec,
                                find_hid_paths(spec, detected.pid),
                                &mut problems,
                            ));
                            for problem in problems {
                                log::write(&ErrorCode::Io.log_line(Some(&problem)));
                            }
                        }
                        if let NormalModeHint::KeysOnInterface(interface) = spec.normal_mode_hint {
                            boot_idx = grabbed_nodes
                                .iter()
                                .enumerate()
                                .filter(|(_, path)| evdev_interface_number(path) == Some(interface))
                                .map(|(index, _)| index)
                                .collect();
                        }
                        last_ui = Some(device_ui_state(
                            DetectStatus::Present,
                            Some(detected.model),
                            false,
                        ));
                        on_device_appeared(&state, &detected, &events, &epoch);
                    }
                    Err(fail) => {
                        let grab_conflict = fail.code == ErrorCode::GrabConflict;
                        let next = device_ui_state(
                            DetectStatus::Present,
                            Some(detected.model),
                            grab_conflict,
                        );
                        publish_idle_detect(
                            &state,
                            &events,
                            &mut last_ui,
                            next,
                            Some(detected.vid),
                            Some(detected.pid),
                            Some(fail),
                        );
                    }
                },
                (DetectStatus::Permission, Some(detected)) => {
                    let next =
                        device_ui_state(DetectStatus::Permission, Some(detected.model), false);
                    publish_idle_detect(
                        &state,
                        &events,
                        &mut last_ui,
                        next,
                        Some(detected.vid),
                        Some(detected.pid),
                        Some(GrabFail {
                            code: ErrorCode::Permission,
                            os: String::new(),
                            holder: None,
                        }),
                    );
                }
                (DetectStatus::Missing, _)
                | (DetectStatus::Permission, None)
                | (DetectStatus::Present, None) => {
                    let next = device_ui_state(DetectStatus::Missing, None, false);
                    if last_ui.as_ref().is_some_and(|snap| snap.present)
                        && last_ui
                            .as_ref()
                            .is_some_and(|prev| snapshot_changed(prev, &next))
                    {
                        on_device_vanished(&state, &events);
                    }
                    last_ui = Some(next);
                }
            }
            std::thread::sleep(Duration::from_millis(scan_interval_ms(false)));
            continue;
        }

        if !grabbed_nodes.iter().all(|path| path.exists()) {
            release_held_input(&state, &sink, &epoch);
            drop_extra(&mut extra, &mut boot_idx);
            grabbed.clear();
            grabbed_ids = None;
            grabbed_nodes.clear();
            last_ui = Some(device_ui_state(DetectStatus::Missing, None, false));
            on_device_vanished(&state, &events);
            continue;
        }

        let Some((vid, pid, _)) = grabbed_ids else {
            grabbed.clear();
            continue;
        };

        if holds_nothing {
            let still_here = enumerate_supported()
                .iter()
                .any(|detected| detected.model == model && detected.pid == pid);
            if !still_here {
                grabbed_ids = None;
                last_ui = Some(device_ui_state(DetectStatus::Missing, None, false));
                on_device_vanished(&state, &events);
                continue;
            }
            std::thread::sleep(Duration::from_millis(scan_interval_ms(true)));
            continue;
        }

        if !gamepad_idx.is_empty() {
            let want = state.lock().expect("daemon state").engine.binds_stick();
            // A failed grab, say while a game holds the node, is tried
            // again on the next pass.
            if want != gamepad_held && hold_gamepads(&mut grabbed, &gamepad_idx, want) {
                gamepad_held = want;
            }
        }

        if has_two_connections && last_connection_check.elapsed() >= CONNECTION_CHECK_INTERVAL {
            last_connection_check = Instant::now();
            let better = grabbed_ids.is_some_and(|(_, held_pid, _)| {
                enumerate_supported().iter().any(|detected| {
                    detected.model == model
                        && pid_rank(model, detected.pid) < pid_rank(model, held_pid)
                })
            });
            if better {
                // Let go of the receiver without saying the mouse went away:
                // the next pass takes the cable and reports it.
                release_held_input(&state, &sink, &epoch);
                drop_extra(&mut extra, &mut boot_idx);
                grabbed.clear();
                grabbed_ids = None;
                grabbed_nodes.clear();
                continue;
            }
        }

        let mut pending = Vec::new();
        let mut disconnect = false;
        let mut normal_mode_seen = false;
        for (index, device) in grabbed.iter_mut().enumerate() {
            match device.fetch_events() {
                Ok(iter) => {
                    for ev in iter {
                        if ev.event_type().0 == EV_KEY && boot_idx.contains(&index) {
                            normal_mode_seen = true;
                        }
                        if unknown_key_hint
                            && ev.event_type().0 == EV_KEY
                            && ev.value() == KEY_DOWN
                            && keymap.get(EV_KEY, ev.code(), KEY_DOWN).is_none()
                        {
                            normal_mode_seen = true;
                        }
                        pending.push((ev.event_type().0, ev.code(), ev.value()));
                    }
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => {}
                Err(_) => {
                    disconnect = true;
                    break;
                }
            }
        }
        if disconnect {
            release_held_input(&state, &sink, &epoch);
            drop_extra(&mut extra, &mut boot_idx);
            grabbed.clear();
            grabbed_ids = None;
            grabbed_nodes.clear();
            last_ui = Some(device_ui_state(DetectStatus::Missing, None, false));
            on_device_vanished(&state, &events);
            continue;
        }
        if let Some(held) = extra.as_mut() {
            if normal_mode_seen {
                if let Some(Err(err)) = held.reassert_driver_mode() {
                    log::write(&ErrorCode::Io.log_line(Some(&format!("driver mode: {err}"))));
                }
            }
            if let Some(reader) = held.reader.as_mut() {
                match reader.read_edges() {
                    Ok(edges) => {
                        pending.extend(edges.into_iter().map(|(code, value)| (EV_KEY, code, value)))
                    }
                    Err(err) => {
                        log::write(&ErrorCode::Io.log_line(Some(&format!("hidraw: {err}"))));
                        held.reader = None;
                    }
                }
            }
            if let Some(reader) = held.side_plate.as_mut() {
                match reader.read_swap() {
                    Ok(Some(plate)) => on_side_plate(&state, &events, plate),
                    Ok(None) => {}
                    Err(err) => {
                        log::write(
                            &ErrorCode::Io.log_line(Some(&format!("side plate hidraw: {err}"))),
                        );
                        held.side_plate = None;
                    }
                }
            }
        }
        if pending.is_empty() {
            tick_remap(&state, &sink, &epoch);
            let extra_fds: Vec<i32> = extra
                .as_ref()
                .map(|extra| {
                    let hid = extra.reader.as_ref().map(|reader| reader.raw_fd());
                    let plate = extra.side_plate.as_ref().map(|reader| reader.raw_fd());
                    hid.into_iter().chain(plate).collect()
                })
                .unwrap_or_default();
            wait_for_input(&grabbed, &extra_fds, idle_sleep(&state));
            continue;
        }
        for (ev_type, code, value) in pending {
            if ev_type == EV_SYN {
                continue;
            }
            handle_physical_event(
                &state,
                &sink,
                &events,
                &epoch,
                RawEvent {
                    vid,
                    pid,
                    ev_type,
                    code,
                    value,
                },
            );
        }
        tick_remap(&state, &sink, &epoch);
    }
}

fn tick_remap(
    state: &Mutex<DaemonState<DaemonLighting>>,
    sink: &Mutex<Option<UinputSink>>,
    epoch: &EngineEpoch,
) {
    let mut clock = SystemClock;
    tick_engine(state, sink, epoch, &mut clock);
}

/// OpenRazer serves a device some seconds after it appears, and anew after
/// it moves between its cable and its receiver; settings sent before then
/// were lost, so each connected device gets its profile's settings again.
fn reapply_when_openrazer_gains_a_device(slots: &[venomap_daemon::server::Slot<DaemonLighting>]) {
    for slot in slots {
        let mut st = slot.state.lock().expect("daemon state");
        if !st.device_present {
            continue;
        }
        if let Err(code) = reapply_device_settings(&mut st) {
            log::write(&code.log_line(None));
        }
        st.openrazer_available = st.lighting.available();
        emit_event(
            &slot.events,
            EventMethod::DeviceChanged,
            device_event_params(&st),
        );
    }
}

/// Puts back the lighting sync the user chose in Venomap, which another
/// app may have changed since. Sync is one setting for all of OpenRazer, so
/// it needs no device's state. Without OpenRazer it waits for the next try,
/// when OpenRazer starts.
fn reapply_lighting_sync(paths: &Paths) {
    let Some(on) = read_lighting_sync(paths) else {
        return;
    };
    let mut openrazer = venomap_daemon::openrazer::OpenRazerClient::new(None, None);
    if openrazer.lighting_sync() == Some(on) {
        return;
    }
    if let Err(code) = openrazer.set_lighting_sync(on) {
        log::write(&code.log_line(Some("lighting sync")));
    }
}

/// How often the charge of a connected wireless device is read.
const BATTERY_POLL_INTERVAL: Duration = Duration::from_secs(10);

/// Keeps each connected wireless device's charge and charging state up to
/// date, and tells the window when either changes. OpenRazer is asked
/// without holding the device's state, so a slow answer never holds up keys.
fn watch_batteries(slots: &[venomap_daemon::server::Slot<DaemonLighting>], quit: &AtomicBool) {
    // Per device: whether its low battery was already told this discharge.
    let mut warned = vec![false; slots.len()];
    while !quit.load(Ordering::SeqCst) {
        for (index, slot) in slots.iter().enumerate() {
            if !slot.model.spec().caps.battery {
                continue;
            }
            let pid = {
                let st = slot.state.lock().expect("daemon state");
                if !st.device_present {
                    continue;
                }
                st.usb_pid.unwrap_or(slot.model.usb_pid())
            };
            let read = venomap_daemon::openrazer::read_battery(USB_VID_RAZER, pid);
            let mut st = slot.state.lock().expect("daemon state");
            // The device may have gone, or moved to its cable, meanwhile.
            if !st.device_present || st.usb_pid.unwrap_or(slot.model.usb_pid()) != pid {
                continue;
            }
            if st.battery != read {
                st.battery = read;
                emit_event(
                    &slot.events,
                    EventMethod::DeviceChanged,
                    device_event_params(&st),
                );
            }
            drop(st);
            if venomap_core::types::low_battery_alert(&mut warned[index], read) {
                let percent = read.map_or(0, |battery| battery.percent);
                let (summary, body) =
                    venomap_daemon::notify::low_battery_text(slot.model.spec().name, percent);
                if let Err(err) = venomap_daemon::notify::send(&summary, &body) {
                    log::write(&format!("low battery notification: {err}"));
                }
            }
        }
        std::thread::sleep(BATTERY_POLL_INTERVAL);
    }
}

/// Blocks until one of the pad's nodes has events to read, or `timeout`
/// passes. The timeout is only the longest wait, for the checks the loop does
/// between reads (unplug, a profile that now binds the stick, macro timers).
/// Waking on input instead of on a timer matters most for the thumbstick: it
/// sends hundreds of events a second, and a reader that sleeps through them
/// both lags and overflows the kernel's buffer, losing the stick's return to
/// the centre.
/// How often a device held through its receiver looks for its cable.
const CONNECTION_CHECK_INTERVAL: Duration = Duration::from_secs(1);

fn wait_for_input(devices: &[evdev::Device], extra_fds: &[i32], timeout: Duration) {
    use std::os::fd::AsRawFd;
    let mut fds: Vec<libc::pollfd> = devices
        .iter()
        .map(|device| device.as_raw_fd())
        .chain(extra_fds.iter().copied())
        .map(|fd| libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        })
        .collect();
    let timeout_ms = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
    // SAFETY: `fds` is a valid, initialised array of `fds.len()` pollfd
    // structs that outlives the call, and every fd in it stays open because
    // `devices` is borrowed for the whole call. A failed or interrupted poll
    // only means the loop reads again sooner.
    unsafe {
        libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout_ms);
    }
}

/// The mouse reported a side plate going on: remember it for the next
/// start, and tell the window, which draws that plate's buttons.
fn on_side_plate(
    state: &Mutex<DaemonState<DaemonLighting>>,
    events: &broadcast::Sender<venomap_core::ipc::EventMsg>,
    plate: SidePlate,
) {
    let mut st = state.lock().expect("daemon state");
    if st.side_plate == Some(plate) {
        return;
    }
    st.side_plate = Some(plate);
    if let Err(code) = write_side_plate(&st.paths, st.slot, plate) {
        log::write(&code.log_line(Some("side plate")));
    }
    emit_event(events, EventMethod::DeviceChanged, device_event_params(&st));
}

/// Lets go of a device's extras when it goes away. The device is gone, so
/// there is no mode to restore.
fn drop_extra(extra: &mut Option<ExtraInput>, boot_idx: &mut Vec<usize>) {
    if let Some(held) = extra.take() {
        held.forget();
    }
    boot_idx.clear();
}

fn idle_sleep(state: &Mutex<DaemonState<DaemonLighting>>) -> Duration {
    let st = state.lock().expect("daemon state");
    if st.engine.has_timed_work() {
        TICK_INTERVAL
    } else {
        POLL_INTERVAL
    }
}

fn publish_idle_detect(
    state: &Mutex<DaemonState<DaemonLighting>>,
    events: &broadcast::Sender<venomap_core::ipc::EventMsg>,
    last: &mut Option<DeviceUiState>,
    next: DeviceUiState,
    vid: Option<u16>,
    pid: Option<u16>,
    error: Option<GrabFail>,
) {
    if last
        .as_ref()
        .is_some_and(|prev| !snapshot_changed(prev, &next))
    {
        return;
    }
    let mut st = state.lock().expect("daemon state");
    st.device_present = next.present;
    st.model = next.model;
    st.usb_pid = pid.filter(|_| next.present);
    st.evdev_ok = next.evdev_ok;
    st.grab_conflict = if next.grab_conflict {
        Some(grab_conflict_status_value(
            error.as_ref().and_then(|fail| fail.holder.as_deref()),
        ))
    } else {
        None
    };
    match (vid, pid) {
        (Some(vid), Some(pid)) if next.present => {
            update_lighting_usb(&mut st.lighting, Some((vid, pid)))
        }
        _ => {
            let slot_ids = Some((USB_VID_RAZER, st.slot.usb_pid()));
            update_lighting_usb(&mut st.lighting, slot_ids)
        }
    }
    st.openrazer_available = st.lighting.available();
    emit_event(events, EventMethod::DeviceChanged, device_event_params(&st));
    if let Some(fail) = error {
        let os = match (&fail.holder, fail.os.is_empty()) {
            (Some(holder), false) => format!("{} holder={holder}", fail.os),
            (Some(holder), true) => format!("holder={holder}"),
            (None, false) => fail.os.clone(),
            (None, true) => String::new(),
        };
        let os_ref = if os.is_empty() {
            None
        } else {
            Some(os.as_str())
        };
        log::write(&fail.code.log_line(os_ref));
        emit_event(
            events,
            EventMethod::Error,
            json!({
                "code": fail.code.wire_name(),
                "message": fail.code.user_message(),
            }),
        );
    }
    *last = Some(next);
}

struct GrabFail {
    code: ErrorCode,
    os: String,
    holder: Option<String>,
}

fn grab_fail(kind: DeviceIoKind, err: impl ToString, holder: Option<String>) -> GrabFail {
    let os = err.to_string();
    GrabFail {
        code: classify_device_io(kind, &os),
        os,
        holder,
    }
}

fn grab_nodes(nodes: &[PathBuf]) -> Result<Vec<evdev::Device>, GrabFail> {
    let mut devices = Vec::with_capacity(nodes.len());
    for path in nodes {
        match open_and_grab(path) {
            Ok(device) => devices.push(device),
            Err(err) => {
                let os = err.to_string();
                if classify_device_io(DeviceIoKind::EvdevGrab, &os) != ErrorCode::GrabConflict {
                    return Err(grab_fail(DeviceIoKind::EvdevOpen, os, None));
                }
                let holders = lookup_event_holders(path);
                match busy_decision(&holders) {
                    BusyDecision::Share => {
                        let device = evdev::Device::open(path).map_err(|open_err| {
                            grab_fail(DeviceIoKind::EvdevOpen, open_err, None)
                        })?;
                        let _ = device.set_nonblocking(true);
                        devices.push(device);
                    }
                    BusyDecision::Conflict { holder } => {
                        return Err(GrabFail {
                            code: ErrorCode::GrabConflict,
                            os,
                            holder,
                        });
                    }
                }
            }
        }
    }
    Ok(devices)
}

/// Takes the gamepad nodes from games while the profile remaps the stick, and
/// gives them back when it does not, so an unbound stick still works as a
/// gamepad. The daemon keeps reading them either way; the remap engine drops
/// stick input it has no binding for.
///
/// Returns whether every node is now as asked. evdev skips a node that is
/// already as asked, so a retry only touches the nodes that failed.
fn hold_gamepads(devices: &mut [evdev::Device], indexes: &[usize], hold: bool) -> bool {
    let mut all_done = true;
    for &index in indexes {
        let Some(device) = devices.get_mut(index) else {
            continue;
        };
        let result = if hold { device.grab() } else { device.ungrab() };
        if let Err(err) = result {
            log::write(&ErrorCode::Io.log_line(Some(&err.to_string())));
            all_done = false;
        }
    }
    all_done
}

/// Lets go of every key and of the stick before the pad's engine is dropped,
/// so an unplug leaves no key held and the virtual controller centred.
fn release_held_input(
    state: &Mutex<DaemonState<DaemonLighting>>,
    sink: &Mutex<Option<UinputSink>>,
    epoch: &EngineEpoch,
) {
    state.lock().expect("daemon state").engine.release_all();
    tick_remap(state, sink, epoch);
}

fn open_and_grab(path: &PathBuf) -> std::io::Result<evdev::Device> {
    let mut device = evdev::Device::open(path)?;
    device.grab()?;
    let _ = device.set_nonblocking(true);
    Ok(device)
}

fn on_device_appeared(
    state: &Mutex<DaemonState<DaemonLighting>>,
    detected: &Detected,
    events: &broadcast::Sender<venomap_core::ipc::EventMsg>,
    epoch: &EngineEpoch,
) {
    let mut st = state.lock().expect("daemon state");
    let evdev_ok = detected.nodes.iter().all(|path| probe_evdev_readable(path));
    st.device_present = true;
    st.model = Some(detected.model);
    st.usb_pid = Some(detected.pid);
    st.evdev_ok = evdev_ok;
    st.grab_conflict = None;
    st.engine = RemapEngine::new(detected.model);
    let rotation = st.stick_rotation_deg;
    st.engine.set_stick_rotation(rotation);
    update_lighting_usb(&mut st.lighting, Some((detected.vid, detected.pid)));
    st.openrazer_available = st.lighting.available();
    // With nothing applied yet, the device starts on its default profile.
    let active = st
        .active_id
        .clone()
        .or_else(|| Some(st.slot.spec().default_profile.to_owned()));
    if let Some(id) = active {
        let applied = handle_request(&mut st, Method::ApplyProfile, json!({ "id": id }), now_ms());
        commit_if_engine_replaced(applied.is_ok(), Some(Method::ApplyProfile), epoch);
        if applied.is_ok() {
            emit_event(events, EventMethod::ProfileApplied, json!({ "id": id }));
        }
    }
    emit_event(events, EventMethod::DeviceChanged, device_event_params(&st));
    flush_dpi_event(&mut st, events);
}

fn on_device_vanished(
    state: &Mutex<DaemonState<DaemonLighting>>,
    events: &broadcast::Sender<venomap_core::ipc::EventMsg>,
) {
    let mut st = state.lock().expect("daemon state");
    if let Some(venomap_core::record::RecordOutcome::Cancelled { reason }) =
        st.recorder.on_disconnect()
    {
        emit_event(
            events,
            EventMethod::RecordCancelled,
            json!({ "reason": record_reason_wire(reason) }),
        );
    }
    st.device_present = false;
    st.model = None;
    st.usb_pid = None;
    st.battery = None;
    st.grab_conflict = None;
    let slot_ids = Some((USB_VID_RAZER, st.slot.usb_pid()));
    update_lighting_usb(&mut st.lighting, slot_ids);
    st.openrazer_available = st.lighting.available();
    emit_event(events, EventMethod::DeviceChanged, device_event_params(&st));
}

fn record_reason_wire(reason: RecordReason) -> &'static str {
    match reason {
        RecordReason::Timeout => "timeout",
        RecordReason::User => "user",
        RecordReason::Disconnected => "disconnected",
    }
}

fn poll_record_timeout<L: LightingClient>(
    state: &Mutex<DaemonState<L>>,
    events: &broadcast::Sender<venomap_core::ipc::EventMsg>,
) {
    let mut st = state.lock().expect("daemon state");
    if let Some(venomap_core::record::RecordOutcome::Cancelled { reason }) =
        st.recorder.on_timeout(now_ms())
    {
        emit_event(
            events,
            EventMethod::RecordCancelled,
            json!({ "reason": record_reason_wire(reason) }),
        );
    }
}

fn handle_physical_event<L: LightingClient>(
    state: &Mutex<DaemonState<L>>,
    sink: &Mutex<Option<UinputSink>>,
    events: &broadcast::Sender<venomap_core::ipc::EventMsg>,
    epoch: &EngineEpoch,
    ev: RawEvent,
) {
    {
        let mut st = state.lock().expect("daemon state");
        if st.recorder.is_active() && ev.value == KEY_DOWN {
            if let Some(params) = record_params_from_event(&ev) {
                match handle_request(&mut st, Method::SubmitRecord, params, now_ms()) {
                    Ok(result) => {
                        commit_if_engine_replaced(true, Some(Method::SubmitRecord), epoch);
                        emit_event(events, EventMethod::Recorded, result);
                        if let Some(id) = st.active_id.as_deref() {
                            emit_event(events, EventMethod::ProfileApplied, json!({ "id": id }));
                        }
                    }
                    Err(err) => {
                        log::write(&err.log_line(None));
                    }
                }
                return;
            }
        }
    }
    let mut clock = SystemClock;
    match remap_physical_event(state, sink, epoch, ev, &mut clock) {
        Some(Ok(id)) => emit_event(events, EventMethod::ProfileApplied, json!({ "id": id })),
        Some(Err(err)) => log::write(&err.log_line(None)),
        None => {}
    }
    if let Ok(mut st) = state.lock() {
        flush_dpi_event(&mut st, events);
    }
}

fn record_params_from_event(ev: &RawEvent) -> Option<serde_json::Value> {
    if ev.ev_type == EV_REL && ev.code == REL_WHEEL {
        let scroll = if ev.value > 0 {
            ScrollDir::Up
        } else {
            ScrollDir::Down
        };
        return Some(json!({ "scroll": scroll }));
    }
    if ev.ev_type == EV_KEY {
        if let Some(button) = mouse_button_from_code(ev.code) {
            return Some(json!({ "button": button }));
        }
        // A V2 Pro thumb button records as the letter it sends in normal mode.
        if let Some(key) = token_from_evdev(v2_pro_thumb_pass_on_code(ev.code)) {
            return Some(json!({ "key": key, "modifiers": [] }));
        }
    }
    None
}

fn mouse_button_from_code(code: u16) -> Option<MouseButton> {
    [
        MouseButton::Left,
        MouseButton::Right,
        MouseButton::Middle,
        MouseButton::Back,
        MouseButton::Forward,
    ]
    .into_iter()
    .find(|&button| mouse_button_to_evdev(button) == code)
}

fn update_lighting_usb(lighting: &mut DaemonLighting, ids: Option<(u16, u16)>) {
    set_daemon_lighting_usb(lighting, ids);
}
