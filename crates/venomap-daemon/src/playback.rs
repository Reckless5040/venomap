use crate::handler::{apply_dpi_requests, apply_scroll_mode_toggles, switch_profile, DaemonState};
use crate::uinput_sink::UinputSink;
use std::sync::Mutex;
use venomap_core::error::ErrorCode;
use venomap_core::lighting::LightingClient;
use venomap_core::remap::{Clock, Emitted, EventSink, RawEvent, RemapEngine};

pub struct BriefLockSink<'a> {
    sink: &'a Mutex<Option<UinputSink>>,
}

impl<'a> BriefLockSink<'a> {
    pub fn new(sink: &'a Mutex<Option<UinputSink>>) -> Self {
        Self { sink }
    }
}

impl EventSink for BriefLockSink<'_> {
    fn emit(&mut self, e: Emitted) {
        if let Ok(mut held) = self.sink.lock() {
            if let Some(device) = held.as_mut() {
                device.emit(e);
            }
        }
    }
}

/// Plays one physical event through the engine. When the key was a
/// profile-switch key, carries the switch out and returns the id now live
/// (or the error the switch hit); `None` when the key asked for no switch.
pub fn remap_physical_event<L, C>(
    state: &Mutex<DaemonState<L>>,
    sink: &Mutex<Option<UinputSink>>,
    ev: RawEvent,
    clock: &mut C,
) -> Option<Result<String, ErrorCode>>
where
    L: LightingClient,
    C: Clock,
{
    let mut engine = take_engine(&mut state.lock().expect("daemon state"));
    let mut emit = BriefLockSink::new(sink);
    engine.handle(ev, &mut emit, clock);
    let switch = engine.take_profile_switch();
    let dpi_requests = engine.take_dpi_requests();
    let scroll_mode_toggles = engine.take_scroll_mode_toggles();
    let mut st = state.lock().expect("daemon state");
    restore_engine(&mut st, engine);
    apply_dpi_requests(&mut st, &dpi_requests);
    apply_scroll_mode_toggles(&mut st, scroll_mode_toggles);
    let switch = switch?;
    Some(switch_profile(&mut st, &switch))
}

pub fn tick_engine<L, C>(
    state: &Mutex<DaemonState<L>>,
    sink: &Mutex<Option<UinputSink>>,
    clock: &mut C,
) where
    L: LightingClient,
    C: Clock,
{
    let mut engine = {
        let mut st = state.lock().expect("daemon state");
        if !st.engine.has_timed_work() {
            return;
        }
        take_engine(&mut st)
    };
    let mut emit = BriefLockSink::new(sink);
    engine.tick(&mut emit, clock);
    let mut st = state.lock().expect("daemon state");
    restore_engine(&mut st, engine);
}

/// Takes the engine out to play without holding the state. Only the
/// device's own loop does this, so one engine is out at a time. The stand-in
/// left behind has the same layout and takes any change a request makes
/// meanwhile.
fn take_engine<L: LightingClient>(state: &mut DaemonState<L>) -> RemapEngine {
    let stand_in = state.engine.stand_in();
    std::mem::replace(&mut state.engine, stand_in)
}

/// Puts the engine back with the stand-in's layout. It is always the same
/// engine that goes back, because it knows which keys are held.
fn restore_engine<L: LightingClient>(state: &mut DaemonState<L>, mut engine: RemapEngine) {
    engine.adopt_layout(&state.engine);
    state.engine = engine;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handler::{handle_request, DaemonState};
    use serde_json::json;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{SystemTime, UNIX_EPOCH};
    use venomap_core::constants::{USB_PID_TARTARUS_V2, USB_VID_RAZER};
    use venomap_core::ipc::Method;
    use venomap_core::keymap::EV_KEY;
    use venomap_core::lighting::RecordingLighting;
    use venomap_core::paths::Paths;
    use venomap_core::record::Recorder;
    use venomap_core::remap::RemapEngine;
    use venomap_core::types::DeviceModel;

    const KP01_NATIVE_CODE: u16 = 2;
    const KEY_DOWN: i32 = 1;

    fn state() -> DaemonState<RecordingLighting> {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("venomap-pb-{n}"));
        let paths = Paths::from_dirs(root.join("c"), root.join("r"), root.join("s"));
        DaemonState {
            slot: DeviceModel::V2,
            paths,
            engine: RemapEngine::new(DeviceModel::V2),
            recorder: Recorder::default(),
            lighting: RecordingLighting {
                available: true,
                ..Default::default()
            },
            active_id: None,
            device_present: true,
            model: Some(DeviceModel::V2),
            usb_pid: None,
            openrazer_available: true,
            evdev_ok: true,
            uinput_ok: true,
            grab_conflict: None,
            stick_rotation_deg: 0,
            side_plate: None,
            battery: None,
            dpi: Default::default(),
        }
    }

    #[test]
    fn a_rotation_set_while_the_engine_is_out_survives_the_restore() {
        let mut st = state();
        st.stick_rotation_deg = 45;
        st.engine.set_stick_rotation(45);
        let taken = take_engine(&mut st);
        assert_eq!(st.engine.stick_rotation_deg(), 45, "the stand-in has it");
        handle_request(
            &mut st,
            Method::SetStickRotation,
            json!({"degrees": -90}),
            0,
        )
        .unwrap();
        restore_engine(&mut st, taken);
        assert_eq!(st.engine.stick_rotation_deg(), -90);
    }

    struct PanicOnSleep;

    impl Clock for PanicOnSleep {
        fn now_ms(&self) -> u64 {
            0
        }
        fn sleep_ms(&mut self, _ms: u64) {
            panic!("macro handle must not sleep");
        }
    }

    #[test]
    fn macro_handle_does_not_sleep() {
        let mut st = state();
        bind_default_macro(&mut st);
        let state = Arc::new(Mutex::new(st));
        let sink = Arc::new(Mutex::new(None));
        remap_physical_event(&state, &sink, kp01_down(), &mut PanicOnSleep);
        assert!(state.try_lock().is_ok());
        assert!(sink.try_lock().is_ok());
        assert!(state.lock().expect("daemon state").engine.has_timed_work());
    }

    struct Collect(Vec<u16>);

    impl EventSink for Collect {
        fn emit(&mut self, e: Emitted) {
            self.0.push(e.code);
        }
    }

    struct NoSleep;

    impl Clock for NoSleep {
        fn now_ms(&self) -> u64 {
            0
        }
        fn sleep_ms(&mut self, _ms: u64) {}
    }

    const KP02_NATIVE_CODE: u16 = 3;

    fn key_down(code: u16) -> RawEvent {
        RawEvent {
            vid: USB_VID_RAZER,
            pid: USB_PID_TARTARUS_V2,
            ev_type: EV_KEY,
            code,
            value: KEY_DOWN,
        }
    }

    fn kp01_down() -> RawEvent {
        key_down(KP01_NATIVE_CODE)
    }

    fn probe_codes(engine: &mut RemapEngine, code: u16) -> Vec<u16> {
        let mut collect = Collect(Vec::new());
        engine.handle(key_down(code), &mut collect, &mut NoSleep);
        collect.0
    }

    struct ApplyDuringSleep {
        state: Arc<Mutex<DaemonState<RecordingLighting>>>,
        apply_id: &'static str,
        method: Method,
        ok: bool,
        did: AtomicBool,
    }

    impl ApplyDuringSleep {
        fn apply_once(&self) {
            if self.did.swap(true, Ordering::SeqCst) {
                return;
            }
            let mut st = self.state.lock().expect("daemon state");
            let result = if self.ok {
                handle_request(
                    &mut st,
                    self.method,
                    match self.method {
                        Method::ApplyProfile => json!({ "id": self.apply_id }),
                        Method::SetLighting => json!({
                            "profile_id": "default",
                            "lighting": { "effect": "none", "brightness": 40 }
                        }),
                        _ => json!({}),
                    },
                    0,
                )
            } else {
                handle_request(&mut st, Method::ApplyProfile, json!({ "id": "missing" }), 0)
            };
            assert_eq!(result.is_ok(), self.ok);
        }
    }

    impl Clock for ApplyDuringSleep {
        fn now_ms(&self) -> u64 {
            self.apply_once();
            0
        }

        fn sleep_ms(&mut self, _ms: u64) {
            self.apply_once();
        }
    }

    fn bind_default_macro(st: &mut DaemonState<RecordingLighting>) {
        handle_request(st, Method::ApplyProfile, json!({ "id": "default" }), 0).unwrap();
        handle_request(
            st,
            Method::SetBinding,
            json!({
                "profile_id": "default",
                "key_id": "kp01",
                "action": {
                    "type": "macro",
                    "steps": [{
                        "kind": "key",
                        "key": "q",
                        "modifiers": [],
                        "edge": "down",
                        "delay_ms": 25
                    }]
                }
            }),
            0,
        )
        .unwrap();
    }

    #[test]
    fn apply_during_playback_keeps_applied_engine() {
        let mut st = state();
        bind_default_macro(&mut st);
        let state = Arc::new(Mutex::new(st));
        let sink = Arc::new(Mutex::new(None));
        let mut clock = ApplyDuringSleep {
            state: Arc::clone(&state),
            apply_id: "dota-2",
            method: Method::ApplyProfile,
            ok: true,
            did: AtomicBool::new(false),
        };
        remap_physical_event(&state, &sink, kp01_down(), &mut clock);
        let mut st = state.lock().expect("daemon state");
        assert_eq!(st.active_id.as_deref(), Some("dota-2"));
        let codes = probe_codes(&mut st.engine, KP02_NATIVE_CODE);
        assert_eq!(
            codes,
            vec![venomap_core::keymap::token_to_evdev(
                venomap_core::types::KeyToken::W
            )],
            "applied LoL engine must survive restore"
        );
    }

    #[test]
    fn set_lighting_during_playback_does_not_drop_live_engine() {
        let mut st = state();
        bind_default_macro(&mut st);
        let state = Arc::new(Mutex::new(st));
        let sink = Arc::new(Mutex::new(None));
        let mut clock = ApplyDuringSleep {
            state: Arc::clone(&state),
            apply_id: "default",
            method: Method::SetLighting,
            ok: true,
            did: AtomicBool::new(false),
        };
        remap_physical_event(&state, &sink, kp01_down(), &mut clock);
        let mut st = state.lock().expect("daemon state");
        let codes = probe_codes(&mut st.engine, KP02_NATIVE_CODE);
        assert_eq!(
            codes,
            vec![KP02_NATIVE_CODE],
            "SetLighting keeps the live engine"
        );
    }

    #[test]
    fn failed_apply_during_playback_does_not_drop_live_engine() {
        let mut st = state();
        bind_default_macro(&mut st);
        let state = Arc::new(Mutex::new(st));
        let sink = Arc::new(Mutex::new(None));
        let mut clock = ApplyDuringSleep {
            state: Arc::clone(&state),
            apply_id: "missing",
            method: Method::ApplyProfile,
            ok: false,
            did: AtomicBool::new(false),
        };
        remap_physical_event(&state, &sink, kp01_down(), &mut clock);
        let mut st = state.lock().expect("daemon state");
        let codes = probe_codes(&mut st.engine, KP02_NATIVE_CODE);
        assert_eq!(
            codes,
            vec![KP02_NATIVE_CODE],
            "a failed ApplyProfile keeps the live engine"
        );
    }

    /// Presses KP01 with the engine out, serves `method` meanwhile, and
    /// returns the state after.
    fn serve_while_playing(
        mut st: DaemonState<RecordingLighting>,
        method: Method,
        params: serde_json::Value,
    ) -> DaemonState<RecordingLighting> {
        let mut engine = take_engine(&mut st);
        engine.handle(kp01_down(), &mut Collect(Vec::new()), &mut NoSleep);
        handle_request(&mut st, method, params, 0).unwrap();
        restore_engine(&mut st, engine);
        st
    }

    fn kp01_up_codes(st: &mut DaemonState<RecordingLighting>) -> Vec<u16> {
        let mut out = Collect(Vec::new());
        let up = RawEvent {
            value: 0,
            ..kp01_down()
        };
        st.engine.handle(up, &mut out, &mut NoSleep);
        out.0
    }

    #[test]
    fn editing_another_profile_during_playback_keeps_the_layout_and_held_keys() {
        use venomap_core::keymap::token_to_evdev;
        use venomap_core::types::KeyToken;
        let mut st = state();
        handle_request(&mut st, Method::ApplyProfile, json!({ "id": "dota-2" }), 0).unwrap();
        let mut st = serve_while_playing(
            st,
            Method::SetBinding,
            json!({
                "profile_id": "default",
                "key_id": "kp01",
                "action": { "type": "key", "key": "z", "modifiers": [] }
            }),
        );
        assert_eq!(kp01_up_codes(&mut st).len(), 1, "KP01 was still held");
        assert_eq!(
            probe_codes(&mut st.engine, KP02_NATIVE_CODE),
            vec![token_to_evdev(KeyToken::W)]
        );
    }

    #[test]
    fn a_profile_created_or_deleted_during_playback_is_the_one_that_plays() {
        use venomap_core::keymap::token_to_evdev;
        use venomap_core::types::KeyToken;
        let mut st = state();
        handle_request(&mut st, Method::ApplyProfile, json!({ "id": "default" }), 0).unwrap();
        let mut st = serve_while_playing(
            st,
            Method::CreateProfile,
            json!({ "name": "Mine", "copy_from": "dota-2" }),
        );
        assert_eq!(
            kp01_up_codes(&mut st),
            vec![KP01_NATIVE_CODE],
            "let go as it was pressed, under the old profile"
        );
        let w = token_to_evdev(KeyToken::W);
        assert_eq!(probe_codes(&mut st.engine, KP02_NATIVE_CODE), vec![w]);

        let mut st = serve_while_playing(st, Method::DeleteProfile, json!({ "id": "mine" }));
        assert_eq!(st.active_id.as_deref(), Some("default"));
        let up = RawEvent {
            value: 0,
            ..key_down(KP02_NATIVE_CODE)
        };
        st.engine.handle(up, &mut Collect(Vec::new()), &mut NoSleep);
        assert_eq!(
            probe_codes(&mut st.engine, KP02_NATIVE_CODE),
            vec![KP02_NATIVE_CODE]
        );
    }

    #[test]
    fn apply_winning_lock_before_take_keeps_applied_engine() {
        let mut st = state();
        bind_default_macro(&mut st);
        let state = Arc::new(Mutex::new(st));
        let sink = Arc::new(Mutex::new(None));
        let mut held = state.lock().expect("daemon state");
        let worker_state = Arc::clone(&state);
        let worker_sink = Arc::clone(&sink);
        let worker = std::thread::spawn(move || {
            remap_physical_event(&worker_state, &worker_sink, kp01_down(), &mut NoSleep);
        });
        std::thread::sleep(std::time::Duration::from_millis(50));
        handle_request(
            &mut held,
            Method::ApplyProfile,
            json!({ "id": "dota-2" }),
            0,
        )
        .unwrap();
        drop(held);
        worker.join().expect("remap worker");
        let mut st = state.lock().expect("daemon state");
        assert_eq!(st.active_id.as_deref(), Some("dota-2"));
        let codes = probe_codes(&mut st.engine, KP02_NATIVE_CODE);
        assert_eq!(
            codes,
            vec![venomap_core::keymap::token_to_evdev(
                venomap_core::types::KeyToken::W
            )],
            "apply that wins the mutex before take must not be discarded on restore"
        );
    }

    fn bind_kp01_switch(st: &mut DaemonState<RecordingLighting>, target: &str) {
        handle_request(st, Method::ApplyProfile, json!({ "id": "default" }), 0).unwrap();
        handle_request(
            st,
            Method::SetBinding,
            json!({
                "profile_id": "default",
                "key_id": "kp01",
                "action": { "type": "switch_profile", "profile": target }
            }),
            0,
        )
        .unwrap();
    }

    #[test]
    fn a_switch_key_makes_the_profile_live_and_bumps_the_epoch() {
        let mut st = state();
        bind_kp01_switch(&mut st, "dota-2");
        let state = Arc::new(Mutex::new(st));
        let sink = Arc::new(Mutex::new(None));
        let applied = remap_physical_event(&state, &sink, kp01_down(), &mut NoSleep);
        assert_eq!(applied, Some(Ok("dota-2".to_owned())));
        let mut st = state.lock().expect("daemon state");
        assert_eq!(st.active_id.as_deref(), Some("dota-2"));
        let codes = probe_codes(&mut st.engine, KP02_NATIVE_CODE);
        assert_eq!(
            codes,
            vec![venomap_core::keymap::token_to_evdev(
                venomap_core::types::KeyToken::W
            )],
            "the pad now plays the profile it switched to"
        );
    }

    #[test]
    fn a_switch_to_a_missing_profile_reports_it_and_keeps_the_live_engine() {
        let mut st = state();
        bind_kp01_switch(&mut st, "nope");
        let state = Arc::new(Mutex::new(st));
        let sink = Arc::new(Mutex::new(None));
        let applied = remap_physical_event(&state, &sink, kp01_down(), &mut NoSleep);
        assert_eq!(applied, Some(Err(ErrorCode::NotFound)));
        let st = state.lock().expect("daemon state");
        assert_eq!(st.active_id.as_deref(), Some("default"));
    }

    #[test]
    fn an_ordinary_key_asks_for_no_switch() {
        let mut st = state();
        handle_request(&mut st, Method::ApplyProfile, json!({ "id": "default" }), 0).unwrap();
        let state = Arc::new(Mutex::new(st));
        let sink = Arc::new(Mutex::new(None));
        let applied = remap_physical_event(&state, &sink, kp01_down(), &mut NoSleep);
        assert_eq!(applied, None);
    }
}
