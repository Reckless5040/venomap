use crate::constants::{
    ANALOG_PRESS_RATIO, ANALOG_RELEASE_RATIO, STICK_FOUR_WAY_SWITCH_RATIO, TAP_HOLD_MS,
    USB_VID_RAZER,
};
use crate::keymap::{
    analog_axis_ratio, modifier_to_evdev, mouse_button_to_evdev, token_to_evdev, KeyMap, ABS_HAT0X,
    ABS_HAT0Y, ABS_RX, ABS_RY, ABS_X, ABS_Y, BTN_THUMBL, BTN_THUMBR, EV_ABS, EV_KEY, EV_REL,
    GAMEPAD_AXIS_CENTER, GAMEPAD_AXIS_MAX, REL_HWHEEL, REL_WHEEL,
};
use crate::types::{
    Action, DeviceModel, Edge, KeyId, MacroKind, MacroStep, MouseTarget, Profile, ProfileSwitch,
    ScrollDir, StickMode,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const KEY_DOWN: i32 = 1;
const KEY_UP: i32 = 0;
/// The stick's four directions, each held on or off as the stick moves.
const STICK_CARDINALS: [KeyId; 4] = [
    KeyId::AnalogUp,
    KeyId::AnalogDown,
    KeyId::AnalogLeft,
    KeyId::AnalogRight,
];
/// Each diagonal, with the two directions it lies between.
const STICK_DIAGONALS: [(KeyId, KeyId, KeyId); 4] = [
    (KeyId::AnalogUpRight, KeyId::AnalogUp, KeyId::AnalogRight),
    (
        KeyId::AnalogDownRight,
        KeyId::AnalogDown,
        KeyId::AnalogRight,
    ),
    (KeyId::AnalogDownLeft, KeyId::AnalogDown, KeyId::AnalogLeft),
    (KeyId::AnalogUpLeft, KeyId::AnalogUp, KeyId::AnalogLeft),
];
/// Every key the stick can be bound to.
const STICK_DIRECTIONS: [KeyId; 8] = [
    KeyId::AnalogUp,
    KeyId::AnalogDown,
    KeyId::AnalogLeft,
    KeyId::AnalogRight,
    KeyId::AnalogUpRight,
    KeyId::AnalogDownRight,
    KeyId::AnalogDownLeft,
    KeyId::AnalogUpLeft,
];
/// A deadline that is already due.
const DUE_NOW_MS: u64 = 0;

#[derive(Debug, Clone)]
enum MacroOp {
    Emit { kind: MacroKind, value: i32 },
    Wait(u64),
}

#[derive(Debug, Clone)]
struct MacroPlay {
    ops: Vec<MacroOp>,
    index: usize,
    due_ms: u64,
}

/// What a key did when it went down. Its release undoes exactly this, and
/// not whatever the key is bound to by then: a profile change or a new
/// binding while the key is down would otherwise leave the old key held.
#[derive(Debug, Clone)]
enum Held {
    Action(Action),
    /// One key or button with no binding behind it: an unbound key passed on
    /// under its own code, or the virtual controller's stick button.
    Output {
        keyboard: bool,
        code: u16,
    },
}

/// A hold-to-repeat key that is down. It taps what it was bound to when it
/// went down, whatever it is bound to by now. Each repeat is a release and a
/// new press, because the kernel drops a press of a key already down.
#[derive(Debug, Clone)]
struct Repeat {
    inner: Action,
    rate_ms: u64,
    /// When the key next goes up or down.
    due_ms: u64,
    down: bool,
}

impl Repeat {
    /// How long the key stays as it is now: the two halves of one repeat.
    fn phase_ms(&self) -> u64 {
        let down_ms = (self.rate_ms / 2).max(1);
        if self.down {
            down_ms
        } else {
            self.rate_ms.saturating_sub(down_ms).max(1)
        }
    }
}

/// Counts who holds each key and button of the virtual devices. Every pad
/// and mouse plays through the same ones, so two held shortcuts can need the
/// same Ctrl: it goes down with the first and comes up with the last.
#[derive(Debug, Default)]
pub struct OutputHolders {
    holders: BTreeMap<u16, u32>,
}

impl OutputHolders {
    /// Counts `e` in, and says whether it has to reach the virtual device.
    pub fn admit(&mut self, e: &Emitted) -> bool {
        if e.ev_type != EV_KEY {
            return true;
        }
        match e.value {
            KEY_DOWN => {
                let count = self.holders.entry(e.code).or_insert(0);
                *count += 1;
                *count == 1
            }
            KEY_UP => match self.holders.get_mut(&e.code) {
                Some(count) if *count > 1 => {
                    *count -= 1;
                    false
                }
                Some(_) => {
                    self.holders.remove(&e.code);
                    true
                }
                None => false,
            },
            _ => true,
        }
    }
}

/// Plays a macro's steps, keeping track of what they hold down. A macro may
/// press a key twice or release one it never pressed, so only real changes
/// go out and each press is matched by one release.
struct MacroSink<'a, S: EventSink> {
    held: &'a mut BTreeSet<(bool, u16)>,
    sink: &'a mut S,
}

impl<S: EventSink> EventSink for MacroSink<'_, S> {
    fn emit(&mut self, e: Emitted) {
        let changes = e.ev_type != EV_KEY
            || if e.value == KEY_DOWN {
                self.held.insert((e.keyboard, e.code))
            } else {
                self.held.remove(&(e.keyboard, e.code))
            };
        if changes {
            self.sink.emit(e);
        }
    }
}

/// A DPI change a key asked for. The engine records it and the daemon
/// carries it out, because only the daemon knows the stages and can reach
/// the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DpiRequest {
    Up,
    Down,
    Cycle,
    ClutchOn(u16),
    ClutchOff,
}

pub fn allow_grab(vid: u16, pid: u16) -> bool {
    crate::devices::from_usb(vid, pid).is_some()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawEvent {
    pub vid: u16,
    pub pid: u16,
    pub ev_type: u16,
    pub code: u16,
    pub value: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Emitted {
    pub keyboard: bool,
    pub ev_type: u16,
    pub code: u16,
    pub value: i32,
}

pub trait EventSink {
    fn emit(&mut self, e: Emitted);
}

pub trait Clock {
    fn now_ms(&self) -> u64;
    fn sleep_ms(&mut self, ms: u64);
}

pub struct RemapEngine {
    model: DeviceModel,
    map: KeyMap,
    /// Shared with the stand-in that takes requests while this engine plays.
    table: Arc<BTreeMap<KeyId, Action>>,
    macro_busy: bool,
    macro_play: Option<MacroPlay>,
    /// The keys and buttons macros have pressed and not released yet, as
    /// `(keyboard, code)`.
    macro_held: BTreeSet<(bool, u16)>,
    /// The hold-to-repeat keys that are down.
    repeats: BTreeMap<KeyId, Repeat>,
    /// The keys that are down now. The stick's directions are not here:
    /// they are held as `analog_*` state and let go by `release_stick`.
    held: BTreeMap<KeyId, Held>,
    profile_switch: Option<ProfileSwitch>,
    dpi_requests: Vec<DpiRequest>,
    scroll_mode_toggles: u32,
    analog_x: i32,
    analog_y: i32,
    analog_left: bool,
    analog_right: bool,
    analog_up: bool,
    analog_down: bool,
    /// The stick keys 8-direction mode has pressed. A bound diagonal stands
    /// in for its two neighbours, so this can differ from `analog_*`.
    stick_out: Vec<KeyId>,
    stick_mode: StickMode,
    stick_rotation_deg: i32,
    /// The last position sent to the virtual controller in analog mode.
    pad_out: (i32, i32),
    /// Releases owed for a stick let go with no physical event to carry
    /// them: a profile or stick mode change, or an unplug. Sent first on the
    /// next `handle` or `tick`, so they always come before new presses.
    outbox: Vec<Emitted>,
    /// The stick was let go for a change while it may still be pushed, so
    /// its current position must be read again under the new profile.
    stick_resettle: bool,
}

impl EventSink for Vec<Emitted> {
    fn emit(&mut self, e: Emitted) {
        self.push(e);
    }
}

/// Turns a stick reading, `x` right and `y` down from -1 to 1, by `degrees`
/// clockwise as the player sees it. The result is clamped back into the
/// square the stick reports, since a turned corner reaches past it.
pub fn rotate_stick(x: f32, y: f32, degrees: i32) -> (f32, f32) {
    if degrees == 0 {
        return (x, y);
    }
    let (sin, cos) = (degrees as f32).to_radians().sin_cos();
    (
        (x * cos - y * sin).clamp(-1.0, 1.0),
        (x * sin + y * cos).clamp(-1.0, 1.0),
    )
}

/// The value a virtual controller axis gets for a stick ratio.
fn pad_axis_value(ratio: f32) -> i32 {
    (ratio * GAMEPAD_AXIS_MAX as f32).round() as i32
}

impl RemapEngine {
    pub fn new(model: DeviceModel) -> Self {
        Self {
            model,
            map: KeyMap::for_model(model),
            table: Arc::default(),
            macro_busy: false,
            macro_play: None,
            macro_held: BTreeSet::new(),
            repeats: BTreeMap::new(),
            held: BTreeMap::new(),
            profile_switch: None,
            dpi_requests: Vec::new(),
            scroll_mode_toggles: 0,
            analog_x: GAMEPAD_AXIS_CENTER,
            analog_y: GAMEPAD_AXIS_CENTER,
            analog_left: false,
            analog_right: false,
            analog_up: false,
            analog_down: false,
            stick_out: Vec::new(),
            stick_mode: StickMode::default(),
            stick_rotation_deg: 0,
            pad_out: (0, 0),
            outbox: Vec::new(),
            stick_resettle: false,
        }
    }

    /// Changing what the stick does while it is pushed would leave the old
    /// keys held, or the virtual controller pushed, so the stick is let go
    /// under the old profile first and read again under the new one.
    pub fn apply_profile(&mut self, p: &Profile) {
        self.set_layout(Arc::new(p.bindings_for_model(self.model)), p.stick_mode);
    }

    /// An engine with this one's layout and nothing held. It takes the
    /// requests that come in while this one is out playing an event.
    pub fn stand_in(&self) -> Self {
        Self {
            table: Arc::clone(&self.table),
            stick_mode: self.stick_mode,
            stick_rotation_deg: self.stick_rotation_deg,
            ..Self::new(self.model)
        }
    }

    /// Takes over the layout a stand-in ended up with. What is held stays
    /// held, and is let go as it was pressed.
    pub fn adopt_layout(&mut self, stand_in: &Self) {
        self.set_layout(Arc::clone(&stand_in.table), stand_in.stick_mode);
        self.stick_rotation_deg = stand_in.stick_rotation_deg;
    }

    fn set_layout(&mut self, table: Arc<BTreeMap<KeyId, Action>>, stick_mode: StickMode) {
        if Arc::ptr_eq(&self.table, &table) && stick_mode == self.stick_mode {
            return;
        }
        let stick_changes = stick_mode != self.stick_mode
            || STICK_DIRECTIONS
                .iter()
                .any(|id| self.table.get(id) != table.get(id));
        if stick_changes {
            self.release_stick();
            self.stick_resettle = true;
        }
        self.table = table;
        self.stick_mode = stick_mode;
    }

    /// Lets go of every held stick direction and centres the virtual
    /// controller. The releases go out on the next `handle` or `tick`.
    fn release_stick(&mut self) {
        let mut out = std::mem::take(&mut self.outbox);
        // 8-direction mode records what it pressed; 4-direction mode presses
        // exactly the directions it holds.
        let sent = std::mem::take(&mut self.stick_out);
        let held: Vec<KeyId> = STICK_CARDINALS
            .into_iter()
            .filter(|id| analog_pressed(self, *id))
            .collect();
        for id in STICK_CARDINALS {
            set_analog_pressed(self, id, false);
        }
        let released = if self.stick_mode == StickMode::Keys8 {
            sent
        } else {
            held
        };
        for id in released {
            if let Some(action) = self.table.get(&id).cloned() {
                self.play_release(id, &action, &mut out);
            }
        }
        self.emit_pad_stick(0.0, 0.0, &mut out);
        self.outbox = out;
    }

    /// Lets go of everything the pad holds down: every key, the running
    /// macro and what macros left pressed, then the stick. For an unplug,
    /// which brings no release from the pad. The releases go out on the next
    /// `handle` or `tick`.
    pub fn release_all(&mut self) {
        let mut out = std::mem::take(&mut self.outbox);
        for (key_id, pressed) in std::mem::take(&mut self.held) {
            self.undo_press(key_id, &pressed, &mut out);
        }
        self.macro_play = None;
        self.macro_busy = false;
        for (keyboard, code) in std::mem::take(&mut self.macro_held) {
            out.push(Emitted {
                keyboard,
                ev_type: EV_KEY,
                code,
                value: KEY_UP,
            });
        }
        self.outbox = out;
        self.release_stick();
    }

    /// Sends the owed releases, then reads the stick again if a change let
    /// it go.
    fn settle(&mut self, sink: &mut impl EventSink, clock: &mut impl Clock) {
        for e in self.outbox.drain(..) {
            sink.emit(e);
        }
        if std::mem::take(&mut self.stick_resettle) {
            let ev = RawEvent {
                vid: USB_VID_RAZER,
                pid: self.model.usb_pid(),
                ev_type: EV_ABS,
                code: ABS_X,
                value: self.analog_x,
            };
            self.drive_stick(ev, sink, clock);
        }
    }

    /// Turns every later stick reading by `degrees`, clockwise.
    pub fn set_stick_rotation(&mut self, degrees: i32) {
        self.stick_rotation_deg = degrees;
    }

    pub fn stick_mode(&self) -> StickMode {
        self.stick_mode
    }

    pub fn stick_rotation_deg(&self) -> i32 {
        self.stick_rotation_deg
    }

    /// Whether the active profile takes the thumbstick over: it binds part
    /// of it to keys, or hands it to games through the virtual controller.
    /// While it does neither, the daemon leaves the V2 Pro's gamepad node to
    /// games as it is.
    pub fn binds_stick(&self) -> bool {
        self.stick_mode.is_analog() || self.table.keys().any(|key| key.is_stick())
    }

    pub fn has_timed_work(&self) -> bool {
        self.macro_play.is_some() || !self.repeats.is_empty() || self.has_settle_work()
    }

    fn has_settle_work(&self) -> bool {
        !self.outbox.is_empty() || self.stick_resettle
    }

    /// The profile change the last handled press asked for, if any. Taking
    /// it clears it, so one press asks exactly once.
    pub fn take_profile_switch(&mut self) -> Option<ProfileSwitch> {
        self.profile_switch.take()
    }

    /// The DPI changes keys asked for since the last call, in order.
    pub fn take_dpi_requests(&mut self) -> Vec<DpiRequest> {
        std::mem::take(&mut self.dpi_requests)
    }

    /// How many scroll mode toggles keys asked for since the last call.
    pub fn take_scroll_mode_toggles(&mut self) -> u32 {
        std::mem::take(&mut self.scroll_mode_toggles)
    }

    pub fn pending_deadline_ms(&self) -> Option<u64> {
        if self.has_settle_work() {
            return Some(DUE_NOW_MS);
        }
        let macro_due = self.macro_play.as_ref().map(|play| play.due_ms);
        self.repeats
            .values()
            .map(|repeat| repeat.due_ms)
            .chain(macro_due)
            .min()
    }

    pub fn tick(&mut self, sink: &mut impl EventSink, clock: &mut impl Clock) {
        self.settle(sink, clock);
        self.tick_macro(sink, clock);
        self.tick_repeats(sink, clock);
    }

    fn tick_macro(&mut self, sink: &mut impl EventSink, clock: &mut impl Clock) {
        let now = clock.now_ms();
        let Some(play) = self.macro_play.as_mut() else {
            return;
        };
        while play.index < play.ops.len() {
            if now < play.due_ms {
                return;
            }
            match play.ops[play.index].clone() {
                MacroOp::Emit { kind, value } => {
                    let mut sink = MacroSink {
                        held: &mut self.macro_held,
                        sink: &mut *sink,
                    };
                    play_kind_edge(&kind, value, &mut sink);
                    play.index += 1;
                }
                MacroOp::Wait(ms) => {
                    play.due_ms = play.due_ms.saturating_add(ms);
                    play.index += 1;
                    if now < play.due_ms {
                        return;
                    }
                }
            }
        }
        if now < play.due_ms {
            return;
        }
        self.macro_play = None;
        self.macro_busy = false;
    }

    fn tick_repeats(&mut self, sink: &mut impl EventSink, clock: &mut impl Clock) {
        let now = clock.now_ms();
        for repeat in self.repeats.values_mut() {
            // At most one whole repeat a tick: after a long pause the missed
            // ones are dropped, not sent in a burst.
            for _ in 0..2 {
                if now < repeat.due_ms {
                    break;
                }
                repeat.down = !repeat.down;
                let value = if repeat.down { KEY_DOWN } else { KEY_UP };
                play_action_edge(&repeat.inner, value, sink);
                repeat.due_ms = repeat.due_ms.saturating_add(repeat.phase_ms());
            }
            if repeat.due_ms <= now {
                repeat.due_ms = now.saturating_add(repeat.phase_ms());
            }
        }
    }

    pub fn handle(&mut self, ev: RawEvent, sink: &mut impl EventSink, clock: &mut impl Clock) {
        if !allow_grab(ev.vid, ev.pid) {
            return;
        }
        self.settle(sink, clock);
        if self.model == DeviceModel::V2Pro && ev.ev_type == EV_ABS {
            self.handle_v2_pro_stick(ev, sink, clock);
            return;
        }
        if ev.ev_type == EV_ABS && (ev.code == ABS_X || ev.code == ABS_Y) {
            self.handle_analog(ev, sink, clock);
            return;
        }
        let qualifier = if ev.ev_type == EV_REL {
            ev.value
        } else {
            KEY_DOWN
        };
        let Some(key_id) = self.map.get(ev.ev_type, ev.code, qualifier) else {
            return;
        };
        if ev.ev_type == EV_REL {
            self.dispatch(key_id, KEY_DOWN, ev, sink, clock);
            if self.table.contains_key(&key_id)
                && !matches!(self.table.get(&key_id), Some(Action::Macro { .. }))
            {
                self.dispatch(key_id, KEY_UP, ev, sink, clock);
            }
            return;
        }
        self.dispatch(key_id, ev.value, ev, sink, clock);
    }

    /// Synapse stores a mode for the V2 Pro's stick in each onboard profile:
    /// left stick (X/Y), right stick (RX/RY) or D-pad (the hat). Whichever
    /// the active profile uses drives the same four stick directions, so a
    /// layout keeps working when the player switches profiles on the pad.
    /// A D-pad direction counts as the stick pushed all the way. Other axes
    /// (the triggers) are not on the pad and are ignored.
    fn handle_v2_pro_stick(
        &mut self,
        ev: RawEvent,
        sink: &mut impl EventSink,
        clock: &mut impl Clock,
    ) {
        let (code, value) = match ev.code {
            ABS_X | ABS_RX => (ABS_X, ev.value),
            ABS_Y | ABS_RY => (ABS_Y, ev.value),
            ABS_HAT0X => (ABS_X, ev.value.signum() * GAMEPAD_AXIS_MAX),
            ABS_HAT0Y => (ABS_Y, ev.value.signum() * GAMEPAD_AXIS_MAX),
            _ => return,
        };
        self.handle_analog(RawEvent { code, value, ..ev }, sink, clock);
    }

    fn handle_analog(&mut self, ev: RawEvent, sink: &mut impl EventSink, clock: &mut impl Clock) {
        if ev.code == ABS_X {
            self.analog_x = ev.value;
        } else {
            self.analog_y = ev.value;
        }
        self.drive_stick(ev, sink, clock);
    }

    /// Plays the stick's current position through the stick mode.
    fn drive_stick(&mut self, ev: RawEvent, sink: &mut impl EventSink, clock: &mut impl Clock) {
        let (x, y) = rotate_stick(
            analog_axis_ratio(self.analog_x),
            analog_axis_ratio(self.analog_y),
            self.stick_rotation_deg,
        );
        match self.stick_mode {
            StickMode::Keys8 => self.apply_eight_way(x, y, ev, sink, clock),
            StickMode::Keys4 => self.apply_four_way(x, y, ev, sink, clock),
            StickMode::AnalogLeft | StickMode::AnalogRight => self.emit_pad_stick(x, y, sink),
        }
    }

    /// 8-way mode: each direction holds on or off on its own, so a diagonal
    /// push holds two. A diagonal with a binding of its own sends that
    /// instead of its two neighbours.
    fn apply_eight_way(
        &mut self,
        x: f32,
        y: f32,
        ev: RawEvent,
        sink: &mut impl EventSink,
        clock: &mut impl Clock,
    ) {
        for (id, push) in [
            (KeyId::AnalogRight, x),
            (KeyId::AnalogLeft, -x),
            (KeyId::AnalogDown, y),
            (KeyId::AnalogUp, -y),
        ] {
            let pressed = analog_pressed(self, id);
            if !pressed && push >= ANALOG_PRESS_RATIO {
                set_analog_pressed(self, id, true);
            } else if pressed && push <= ANALOG_RELEASE_RATIO {
                set_analog_pressed(self, id, false);
            }
        }
        let want = self.eight_way_keys();
        let sent = std::mem::take(&mut self.stick_out);
        for id in sent.iter().filter(|id| !want.contains(id)) {
            self.dispatch(*id, KEY_UP, ev, sink, clock);
        }
        for id in want.iter().filter(|id| !sent.contains(id)) {
            self.dispatch(*id, KEY_DOWN, ev, sink, clock);
        }
        self.stick_out = want;
    }

    /// The stick keys 8-way mode presses for the directions held now.
    fn eight_way_keys(&self) -> Vec<KeyId> {
        let held: Vec<KeyId> = STICK_CARDINALS
            .into_iter()
            .filter(|id| analog_pressed(self, *id))
            .collect();
        for (diagonal, a, b) in STICK_DIAGONALS {
            if held.contains(&a) && held.contains(&b) && self.table.contains_key(&diagonal) {
                return vec![diagonal];
            }
        }
        held
    }

    /// 4-way mode: hold only the direction pushed furthest. The held one
    /// stays until it falls below the release point or another direction is
    /// pushed clearly further.
    fn apply_four_way(
        &mut self,
        x: f32,
        y: f32,
        ev: RawEvent,
        sink: &mut impl EventSink,
        clock: &mut impl Clock,
    ) {
        let pushes = [
            (KeyId::AnalogRight, x),
            (KeyId::AnalogLeft, -x),
            (KeyId::AnalogDown, y),
            (KeyId::AnalogUp, -y),
        ];
        let (best, best_push) =
            pushes
                .into_iter()
                .fold((KeyId::AnalogUp, f32::MIN), |acc, item| {
                    if item.1 > acc.1 {
                        item
                    } else {
                        acc
                    }
                });
        let held = pushes.into_iter().find(|(id, _)| analog_pressed(self, *id));
        let keep = held.filter(|(_, push)| {
            *push > ANALOG_RELEASE_RATIO && push * STICK_FOUR_WAY_SWITCH_RATIO >= best_push
        });
        let next = keep
            .map(|(id, _)| id)
            .or_else(|| (best_push >= ANALOG_PRESS_RATIO).then_some(best));
        let held = held.map(|(id, _)| id);
        if next == held {
            return;
        }
        if let Some(id) = held {
            set_analog_pressed(self, id, false);
            self.dispatch(id, KEY_UP, ev, sink, clock);
        }
        if let Some(id) = next {
            set_analog_pressed(self, id, true);
            self.dispatch(id, KEY_DOWN, ev, sink, clock);
        }
    }

    /// Analog mode: the turned position goes to the virtual controller.
    fn emit_pad_stick(&mut self, x: f32, y: f32, sink: &mut impl EventSink) {
        let out = (pad_axis_value(x), pad_axis_value(y));
        if out == self.pad_out {
            return;
        }
        let (code_x, code_y) = if self.stick_mode == StickMode::AnalogRight {
            (ABS_RX, ABS_RY)
        } else {
            (ABS_X, ABS_Y)
        };
        for (code, value, last) in [
            (code_x, out.0, self.pad_out.0),
            (code_y, out.1, self.pad_out.1),
        ] {
            if value != last {
                sink.emit(Emitted {
                    keyboard: false,
                    ev_type: EV_ABS,
                    code,
                    value,
                });
            }
        }
        self.pad_out = out;
    }

    fn dispatch(
        &mut self,
        key_id: KeyId,
        value: i32,
        ev: RawEvent,
        sink: &mut impl EventSink,
        clock: &mut impl Clock,
    ) {
        let is_key_press = ev.ev_type == EV_KEY && value == KEY_DOWN;
        if is_key_press || (ev.ev_type == EV_KEY && value == KEY_UP) {
            // A second press without a release means the release was lost.
            if let Some(pressed) = self.held.remove(&key_id) {
                self.undo_press(key_id, &pressed, sink);
            }
            // A release of a key that was down before the daemon took the
            // device has nothing to undo.
            if value == KEY_UP {
                return;
            }
        }
        match self.table.get(&key_id).cloned() {
            // The virtual devices have no axes and no gamepad buttons, so an
            // unbound stick, hat, thumb direction or gamepad button has
            // nothing to pass on. In analog mode an unbound stick click is
            // the virtual controller's stick button, so games get the whole
            // stick.
            None if key_id == KeyId::StickClick && self.stick_mode.is_analog() => {
                let button = if self.stick_mode == StickMode::AnalogRight {
                    BTN_THUMBR
                } else {
                    BTN_THUMBL
                };
                if is_key_press {
                    self.held.insert(
                        key_id,
                        Held::Output {
                            keyboard: false,
                            code: button,
                        },
                    );
                    sink.emit(Emitted {
                        keyboard: false,
                        ev_type: EV_KEY,
                        code: button,
                        value,
                    });
                }
            }
            None if ev.ev_type == EV_ABS
                || key_id.is_stick()
                || key_id.is_thumb()
                || key_id.is_tilt() => {}
            None => {
                // An unbound V2 Pro thumb button passes on the letter the pad
                // sends for it in normal mode, not the daemon's own code.
                let code = if key_id.is_thumb_button() {
                    crate::keymap::v2_pro_thumb_pass_on_code(ev.code)
                } else {
                    ev.code
                };
                if is_key_press {
                    self.held.insert(
                        key_id,
                        Held::Output {
                            keyboard: true,
                            code,
                        },
                    );
                }
                sink.emit(Emitted {
                    keyboard: ev.ev_type == EV_KEY,
                    ev_type: ev.ev_type,
                    code,
                    value: ev.value,
                });
            }
            Some(action) => match value {
                KEY_DOWN => {
                    self.play_press(key_id, &action, sink, clock);
                    if is_key_press {
                        self.held.insert(key_id, Held::Action(action));
                    }
                }
                KEY_UP => self.play_release(key_id, &action, sink),
                _ => {}
            },
        }
    }

    fn play_press(
        &mut self,
        key_id: KeyId,
        action: &Action,
        sink: &mut impl EventSink,
        clock: &mut impl Clock,
    ) {
        match action {
            Action::Macro { .. } if self.macro_busy => {}
            Action::Macro { steps } => {
                self.macro_busy = true;
                self.macro_play = Some(compile_macro(steps, clock.now_ms()));
                self.tick_macro(sink, clock);
            }
            Action::HoldRepeat { inner, rate_ms } => {
                play_action_edge(inner, KEY_DOWN, sink);
                let mut repeat = Repeat {
                    inner: inner.as_ref().clone(),
                    rate_ms: u64::from(*rate_ms),
                    due_ms: clock.now_ms(),
                    down: true,
                };
                repeat.due_ms = repeat.due_ms.saturating_add(repeat.phase_ms());
                self.repeats.insert(key_id, repeat);
            }
            Action::SwitchProfile { profile } => {
                self.profile_switch = Some(ProfileSwitch::To(profile.clone()));
            }
            Action::NextProfile => self.profile_switch = Some(ProfileSwitch::Next),
            Action::DpiUp => self.dpi_requests.push(DpiRequest::Up),
            Action::DpiDown => self.dpi_requests.push(DpiRequest::Down),
            Action::DpiCycle => self.dpi_requests.push(DpiRequest::Cycle),
            Action::DpiClutch { dpi } => self.dpi_requests.push(DpiRequest::ClutchOn(*dpi)),
            Action::ScrollModeToggle => self.scroll_mode_toggles += 1,
            other => play_action_edge(other, KEY_DOWN, sink),
        }
    }

    fn undo_press(&mut self, key_id: KeyId, pressed: &Held, sink: &mut impl EventSink) {
        match pressed {
            Held::Action(action) => self.play_release(key_id, action, sink),
            Held::Output { keyboard, code } => sink.emit(Emitted {
                keyboard: *keyboard,
                ev_type: EV_KEY,
                code: *code,
                value: KEY_UP,
            }),
        }
    }

    fn play_release(&mut self, key_id: KeyId, action: &Action, sink: &mut impl EventSink) {
        match action {
            Action::Macro { .. } => {}
            Action::HoldRepeat { .. } => {
                if let Some(repeat) = self.repeats.remove(&key_id) {
                    if repeat.down {
                        play_action_edge(&repeat.inner, KEY_UP, sink);
                    }
                }
            }
            Action::DpiClutch { .. } => self.dpi_requests.push(DpiRequest::ClutchOff),
            other => play_action_edge(other, KEY_UP, sink),
        }
    }
}

fn analog_pressed(engine: &RemapEngine, id: KeyId) -> bool {
    match id {
        KeyId::AnalogLeft => engine.analog_left,
        KeyId::AnalogRight => engine.analog_right,
        KeyId::AnalogUp => engine.analog_up,
        KeyId::AnalogDown => engine.analog_down,
        _ => false,
    }
}

fn set_analog_pressed(engine: &mut RemapEngine, id: KeyId, value: bool) {
    match id {
        KeyId::AnalogLeft => engine.analog_left = value,
        KeyId::AnalogRight => engine.analog_right = value,
        KeyId::AnalogUp => engine.analog_up = value,
        KeyId::AnalogDown => engine.analog_down = value,
        _ => {}
    }
}

fn compile_macro(steps: &[MacroStep], now_ms: u64) -> MacroPlay {
    let mut ops = Vec::new();
    for step in steps {
        match step.edge {
            Edge::Down => ops.push(MacroOp::Emit {
                kind: step.kind.clone(),
                value: KEY_DOWN,
            }),
            Edge::Up => ops.push(MacroOp::Emit {
                kind: step.kind.clone(),
                value: KEY_UP,
            }),
            Edge::Tap => {
                ops.push(MacroOp::Emit {
                    kind: step.kind.clone(),
                    value: KEY_DOWN,
                });
                ops.push(MacroOp::Wait(TAP_HOLD_MS));
                ops.push(MacroOp::Emit {
                    kind: step.kind.clone(),
                    value: KEY_UP,
                });
            }
        }
        if step.delay_ms > 0 {
            ops.push(MacroOp::Wait(u64::from(step.delay_ms)));
        }
    }
    MacroPlay {
        ops,
        index: 0,
        due_ms: now_ms,
    }
}

fn play_kind_edge(kind: &MacroKind, value: i32, sink: &mut impl EventSink) {
    match kind {
        MacroKind::Key { key, modifiers } => {
            emit_combo(sink, *key, modifiers, value);
        }
        MacroKind::Mouse { target } => emit_mouse(sink, target, value),
    }
}

fn play_action_edge(action: &Action, value: i32, sink: &mut impl EventSink) {
    match action {
        Action::Key { key, modifiers } => emit_combo(sink, *key, modifiers, value),
        Action::Mouse { target } => emit_mouse(sink, target, value),
        Action::Macro { .. }
        | Action::HoldRepeat { .. }
        | Action::SwitchProfile { .. }
        | Action::NextProfile
        | Action::DpiUp
        | Action::DpiDown
        | Action::DpiCycle
        | Action::DpiClutch { .. }
        | Action::ScrollModeToggle => {}
    }
}

fn emit_combo(
    sink: &mut impl EventSink,
    key: crate::types::KeyToken,
    modifiers: &[crate::types::Modifier],
    value: i32,
) {
    let key_code = token_to_evdev(key);
    if value == KEY_DOWN {
        for modifier in modifiers {
            emit_key(sink, modifier_to_evdev(*modifier), KEY_DOWN);
        }
        emit_key(sink, key_code, KEY_DOWN);
    } else {
        emit_key(sink, key_code, KEY_UP);
        for modifier in modifiers.iter().rev() {
            emit_key(sink, modifier_to_evdev(*modifier), KEY_UP);
        }
    }
}

fn emit_mouse(sink: &mut impl EventSink, target: &MouseTarget, value: i32) {
    match target {
        MouseTarget::Button { button } => {
            sink.emit(Emitted {
                keyboard: false,
                ev_type: EV_KEY,
                code: mouse_button_to_evdev(*button),
                value,
            });
        }
        MouseTarget::Scroll { scroll } => {
            if value != KEY_DOWN {
                return;
            }
            let (code, wheel) = match scroll {
                ScrollDir::Up => (REL_WHEEL, 1),
                ScrollDir::Down => (REL_WHEEL, -1),
                ScrollDir::Left => (REL_HWHEEL, -1),
                ScrollDir::Right => (REL_HWHEEL, 1),
            };
            sink.emit(Emitted {
                keyboard: false,
                ev_type: EV_REL,
                code,
                value: wheel,
            });
        }
    }
}

fn emit_key(sink: &mut impl EventSink, code: u16, value: i32) {
    sink.emit(Emitted {
        keyboard: true,
        ev_type: EV_KEY,
        code,
        value,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::{USB_PID_NAGA_PRO_1, USB_PID_TARTARUS_V2, USB_VID_RAZER};
    use crate::types::{Action, DeviceModel, KeyId, KeyToken, Lighting, LightingEffect, Profile};
    use std::collections::BTreeMap;

    struct FakeSink(Vec<Emitted>);
    impl EventSink for FakeSink {
        fn emit(&mut self, e: Emitted) {
            self.0.push(e);
        }
    }
    struct FakeClock {
        t: u64,
    }
    impl Clock for FakeClock {
        fn now_ms(&self) -> u64 {
            self.t
        }
        fn sleep_ms(&mut self, ms: u64) {
            self.t += ms;
        }
    }

    fn profile_binding(key: KeyId, action: Action) -> Profile {
        let mut p = Profile {
            id: "t".into(),
            name: "t".into(),
            game: crate::types::GameId::Default,
            device_models: vec![DeviceModel::V2],
            bindings: BTreeMap::new(),
            model_bindings: BTreeMap::new(),
            stick_mode: StickMode::default(),
            lighting: Lighting {
                effect: LightingEffect::None,
                brightness: 80,
                color: None,
            },
            unknown_key_ids: false,
            performance: None,
            zones: BTreeMap::new(),
            setup_note: None,
            shipped_revision: None,
        };
        p.bindings.insert(key, action);
        p
    }

    fn engine_with(kp01: Action) -> RemapEngine {
        let mut e = RemapEngine::new(DeviceModel::V2);
        e.apply_profile(&profile_binding(KeyId::Kp01, kp01));
        e
    }

    fn key_action(key: KeyToken) -> Action {
        Action::Key {
            key,
            modifiers: vec![],
        }
    }

    fn key_edges(sink: &FakeSink) -> Vec<(u16, i32)> {
        sink.0.iter().map(|x| (x.code, x.value)).collect()
    }

    /// A player holds a movement key and presses the profile-switch key. The
    /// held key must come up as the key that went down, or it stays down
    /// until some other keyboard presses it.
    #[test]
    fn a_key_held_across_a_profile_change_is_released_as_it_was_pressed() {
        let mut e = engine_with(key_action(KeyToken::Q));
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        e.handle(press_kp01(), &mut s, &mut c);
        e.apply_profile(&profile_binding(KeyId::Kp01, key_action(KeyToken::E)));
        e.handle(
            RawEvent {
                value: KEY_UP,
                ..press_kp01()
            },
            &mut s,
            &mut c,
        );
        let q = crate::keymap::token_to_evdev(KeyToken::Q);
        assert_eq!(key_edges(&s), vec![(q, KEY_DOWN), (q, KEY_UP)]);
    }

    #[test]
    fn a_key_passed_on_unbound_is_released_as_itself_after_it_gets_a_binding() {
        let mut e = RemapEngine::new(DeviceModel::V2);
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        let raw = press_kp01();
        e.handle(raw, &mut s, &mut c);
        e.apply_profile(&profile_binding(KeyId::Kp01, key_action(KeyToken::E)));
        e.handle(
            RawEvent {
                value: KEY_UP,
                ..raw
            },
            &mut s,
            &mut c,
        );
        assert_eq!(
            key_edges(&s),
            vec![(raw.code, KEY_DOWN), (raw.code, KEY_UP)]
        );
    }

    /// An unplug brings no release from the pad, so the engine must send it.
    #[test]
    fn release_all_lets_go_of_every_held_key_once() {
        let mut e = engine_with(key_action(KeyToken::Q));
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        e.handle(press_kp01(), &mut s, &mut c);
        e.release_all();
        assert!(e.has_timed_work());
        e.tick(&mut s, &mut c);
        e.release_all();
        e.tick(&mut s, &mut c);
        let q = crate::keymap::token_to_evdev(KeyToken::Q);
        assert_eq!(key_edges(&s), vec![(q, KEY_DOWN), (q, KEY_UP)]);
    }

    fn release(ev: RawEvent) -> RawEvent {
        RawEvent {
            value: KEY_UP,
            ..ev
        }
    }

    fn repeat_action(key: KeyToken, rate_ms: u32) -> Action {
        Action::HoldRepeat {
            inner: Box::new(key_action(key)),
            rate_ms,
        }
    }

    const KP02_CODE: u16 = 3;

    fn press_kp02() -> RawEvent {
        RawEvent {
            code: KP02_CODE,
            ..press_kp01()
        }
    }

    #[test]
    fn a_repeating_key_keeps_its_old_key_across_a_profile_change() {
        let mut e = engine_with(repeat_action(KeyToken::Q, 40));
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        e.handle(press_kp01(), &mut s, &mut c);
        e.apply_profile(&profile_binding(
            KeyId::Kp01,
            repeat_action(KeyToken::E, 40),
        ));
        c.t = 40;
        e.tick(&mut s, &mut c);
        e.handle(release(press_kp01()), &mut s, &mut c);
        let q = token_to_evdev(KeyToken::Q);
        assert_eq!(key_edges(&s), vec![(q, 1), (q, 0), (q, 1), (q, 0)]);
        assert!(!e.has_timed_work());
    }

    #[test]
    fn each_repeating_key_has_its_own_rate_and_stops_on_its_own() {
        let mut e = profile_with_bindings(
            DeviceModel::V2,
            vec![
                (KeyId::Kp01, repeat_action(KeyToken::Q, 40)),
                (KeyId::Kp02, repeat_action(KeyToken::E, 100)),
            ],
        );
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        e.handle(press_kp01(), &mut s, &mut c);
        e.handle(press_kp02(), &mut s, &mut c);
        let (q, w) = (token_to_evdev(KeyToken::Q), token_to_evdev(KeyToken::E));
        let presses = |s: &FakeSink, code| key_edges(s).iter().filter(|x| **x == (code, 1)).count();
        while c.t < 200 {
            c.t += 10;
            e.tick(&mut s, &mut c);
        }
        assert_eq!(presses(&s, q), 6);
        assert_eq!(presses(&s, w), 3);
        e.handle(release(press_kp01()), &mut s, &mut c);
        s.0.clear();
        while c.t < 400 {
            c.t += 10;
            e.tick(&mut s, &mut c);
        }
        assert_eq!(presses(&s, q), 0);
        assert_eq!(presses(&s, w), 2, "the other key goes on");
    }

    #[test]
    fn every_repeat_is_a_real_press_and_a_long_pause_sends_no_burst() {
        let mut e = engine_with(repeat_action(KeyToken::Q, 40));
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        e.handle(press_kp01(), &mut s, &mut c);
        c.t = 3_600_000;
        e.tick(&mut s, &mut c);
        e.tick(&mut s, &mut c);
        let edges: Vec<i32> = key_edges(&s).iter().map(|x| x.1).collect();
        assert_eq!(edges, vec![1, 0, 1]);
    }

    fn macro_step(key: KeyToken, modifiers: Vec<crate::types::Modifier>, edge: Edge) -> MacroStep {
        MacroStep {
            kind: MacroKind::Key { key, modifiers },
            edge,
            delay_ms: 0,
        }
    }

    #[test]
    fn an_unplug_during_a_macro_lets_go_of_all_it_holds() {
        use crate::types::Modifier;
        let mut e = engine_with(Action::Macro {
            steps: vec![
                MacroStep {
                    kind: MacroKind::Mouse {
                        target: MouseTarget::Button {
                            button: crate::types::MouseButton::Left,
                        },
                    },
                    edge: Edge::Down,
                    delay_ms: 0,
                },
                macro_step(KeyToken::Q, vec![Modifier::Ctrl], Edge::Tap),
            ],
        });
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        e.handle(press_kp01(), &mut s, &mut c);
        e.release_all();
        e.tick(&mut s, &mut c);
        let mut down = BTreeSet::new();
        for x in &s.0 {
            if x.value == KEY_DOWN {
                down.insert((x.keyboard, x.code));
            } else {
                assert!(down.remove(&(x.keyboard, x.code)));
            }
        }
        assert_eq!(s.0.len(), 6);
        assert!(down.is_empty(), "still held: {down:?}");
        assert!(!e.has_timed_work());
    }

    /// Plays into the holder count every device shares, as the daemon does.
    #[derive(Default)]
    struct SharedSink {
        holders: OutputHolders,
        out: Vec<(u16, i32)>,
    }
    impl EventSink for SharedSink {
        fn emit(&mut self, e: Emitted) {
            if self.holders.admit(&e) {
                self.out.push((e.code, e.value));
            }
        }
    }

    fn combo(key: KeyToken) -> Action {
        Action::Key {
            key,
            modifiers: vec![crate::types::Modifier::Ctrl],
        }
    }

    #[test]
    fn ctrl_stays_down_until_the_last_shortcut_lets_go() {
        // Two devices, so two engines, on the one virtual keyboard.
        let mut first = engine_with(combo(KeyToken::A));
        let mut second = engine_with(combo(KeyToken::B));
        let mut s = SharedSink::default();
        let mut c = FakeClock { t: 0 };
        first.handle(press_kp01(), &mut s, &mut c);
        second.handle(press_kp01(), &mut s, &mut c);
        first.handle(release(press_kp01()), &mut s, &mut c);
        let ctrl = modifier_to_evdev(crate::types::Modifier::Ctrl);
        let (a, b) = (token_to_evdev(KeyToken::A), token_to_evdev(KeyToken::B));
        assert_eq!(s.out, vec![(ctrl, 1), (a, 1), (b, 1), (a, 0)]);
        second.handle(release(press_kp01()), &mut s, &mut c);
        assert_eq!(s.out[4..], [(b, 0), (ctrl, 0)]);
    }

    #[test]
    fn two_keys_on_one_mouse_button_release_it_once_both_are_up() {
        let click = Action::Mouse {
            target: MouseTarget::Button {
                button: crate::types::MouseButton::Left,
            },
        };
        let mut e = profile_with_bindings(
            DeviceModel::V2,
            vec![(KeyId::Kp01, click.clone()), (KeyId::Kp02, click)],
        );
        let mut s = SharedSink::default();
        let mut c = FakeClock { t: 0 };
        let left = mouse_button_to_evdev(crate::types::MouseButton::Left);
        e.handle(press_kp01(), &mut s, &mut c);
        e.handle(press_kp02(), &mut s, &mut c);
        e.handle(release(press_kp01()), &mut s, &mut c);
        assert_eq!(s.out, vec![(left, 1)]);
        e.handle(release(press_kp02()), &mut s, &mut c);
        assert_eq!(s.out, vec![(left, 1), (left, 0)]);
    }

    #[test]
    fn a_macro_that_presses_twice_still_lets_go() {
        let mut e = profile_with_bindings(
            DeviceModel::V2,
            vec![
                (
                    KeyId::Kp01,
                    Action::Macro {
                        steps: vec![macro_step(KeyToken::Q, vec![], Edge::Down)],
                    },
                ),
                (
                    KeyId::Kp02,
                    Action::Macro {
                        steps: vec![macro_step(KeyToken::Q, vec![], Edge::Up)],
                    },
                ),
            ],
        );
        let mut s = SharedSink::default();
        let mut c = FakeClock { t: 0 };
        for ev in [press_kp01(), release(press_kp01()), press_kp01()] {
            e.handle(ev, &mut s, &mut c);
        }
        e.handle(press_kp02(), &mut s, &mut c);
        let q = token_to_evdev(KeyToken::Q);
        assert_eq!(s.out, vec![(q, 1), (q, 0)]);
    }

    fn press_kp01() -> RawEvent {
        RawEvent {
            vid: USB_VID_RAZER,
            pid: USB_PID_TARTARUS_V2,
            ev_type: 1,
            code: 2,
            value: 1,
        }
    }

    #[test]
    fn kp01_emits_q() {
        let mut e = engine_with(Action::Key {
            key: KeyToken::Q,
            modifiers: vec![],
        });
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        e.handle(press_kp01(), &mut s, &mut c);
        e.handle(
            RawEvent {
                value: 0,
                ..press_kp01()
            },
            &mut s,
            &mut c,
        );
        let q = crate::keymap::token_to_evdev(KeyToken::Q);
        assert!(s
            .0
            .iter()
            .any(|x| x.keyboard && x.code == q && x.value == 1));
        assert!(s
            .0
            .iter()
            .any(|x| x.keyboard && x.code == q && x.value == 0));
    }

    #[test]
    fn combo_ctrl_c() {
        let mut e = engine_with(Action::Key {
            key: KeyToken::C,
            modifiers: vec![crate::types::Modifier::Ctrl],
        });
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        e.handle(press_kp01(), &mut s, &mut c);
        let codes: Vec<(u16, i32)> = s.0.iter().map(|x| (x.code, x.value)).collect();
        let ctrl = crate::keymap::modifier_to_evdev(crate::types::Modifier::Ctrl);
        let c_code = crate::keymap::token_to_evdev(KeyToken::C);
        assert_eq!(codes, vec![(ctrl, 1), (c_code, 1)]);
        s.0.clear();
        e.handle(
            RawEvent {
                value: 0,
                ..press_kp01()
            },
            &mut s,
            &mut c,
        );
        let up: Vec<(u16, i32)> = s.0.iter().map(|x| (x.code, x.value)).collect();
        assert_eq!(up, vec![(c_code, 0), (ctrl, 0)]);
    }

    #[test]
    fn macro_two_taps_respects_delay() {
        use crate::types::{Edge, MacroKind, MacroStep};
        let mut e = engine_with(Action::Macro {
            steps: vec![
                MacroStep {
                    kind: MacroKind::Key {
                        key: KeyToken::Num1,
                        modifiers: vec![],
                    },
                    edge: Edge::Tap,
                    delay_ms: 50,
                },
                MacroStep {
                    kind: MacroKind::Key {
                        key: KeyToken::Num2,
                        modifiers: vec![],
                    },
                    edge: Edge::Tap,
                    delay_ms: 0,
                },
            ],
        });
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        e.handle(press_kp01(), &mut s, &mut c);
        while e.has_timed_work() {
            if let Some(due) = e.pending_deadline_ms() {
                if c.t < due {
                    c.t = due;
                }
            }
            e.tick(&mut s, &mut c);
        }
        assert!(c.t >= 50);
        let one = crate::keymap::token_to_evdev(KeyToken::Num1);
        let two = crate::keymap::token_to_evdev(KeyToken::Num2);
        let first_two =
            s.0.iter()
                .position(|x| x.code == two && x.value == 1)
                .unwrap();
        let first_one =
            s.0.iter()
                .position(|x| x.code == one && x.value == 1)
                .unwrap();
        assert!(first_one < first_two);
    }

    #[test]
    fn hold_repeat_and_passthrough_and_naga() {
        let mut e = engine_with(Action::HoldRepeat {
            inner: Box::new(Action::Key {
                key: KeyToken::E,
                modifiers: vec![],
            }),
            rate_ms: 40,
        });
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        e.handle(press_kp01(), &mut s, &mut c);
        e.handle(
            RawEvent {
                value: 2,
                ..press_kp01()
            },
            &mut s,
            &mut c,
        );
        e.handle(
            RawEvent {
                value: 0,
                ..press_kp01()
            },
            &mut s,
            &mut c,
        );
        let ecode = crate::keymap::token_to_evdev(KeyToken::E);
        assert!(s.0.iter().any(|x| x.code == ecode && x.value == 1));
        assert!(s.0.iter().any(|x| x.code == ecode && x.value == 0));

        let mut s2 = FakeSink(vec![]);
        let kp02_down = RawEvent {
            vid: USB_VID_RAZER,
            pid: USB_PID_TARTARUS_V2,
            ev_type: 1,
            code: 3,
            value: 1,
        };
        e.handle(kp02_down, &mut s2, &mut c);
        e.handle(
            RawEvent {
                value: 0,
                ..kp02_down
            },
            &mut s2,
            &mut c,
        );
        assert!(s2.0.iter().any(|x| x.code == 3 && x.value == 1));
        assert!(s2.0.iter().any(|x| x.code == 3 && x.value == 0));

        assert!(!allow_grab(USB_VID_RAZER, USB_PID_NAGA_PRO_1));
        assert!(allow_grab(USB_VID_RAZER, USB_PID_TARTARUS_V2));
        assert!(allow_grab(
            USB_VID_RAZER,
            crate::constants::USB_PID_TARTARUS_PRO
        ));
    }

    #[test]
    fn naga_handle_emits_nothing() {
        let mut e = engine_with(Action::Key {
            key: KeyToken::Q,
            modifiers: vec![],
        });
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        e.handle(
            RawEvent {
                vid: USB_VID_RAZER,
                pid: USB_PID_NAGA_PRO_1,
                ev_type: 1,
                code: 2,
                value: 1,
            },
            &mut s,
            &mut c,
        );
        assert!(s.0.is_empty());
    }

    fn profile_with(model: DeviceModel, id: KeyId, action: Action) -> RemapEngine {
        profile_with_bindings(model, vec![(id, action)])
    }

    fn profile_with_bindings(model: DeviceModel, binds: Vec<(KeyId, Action)>) -> RemapEngine {
        let mut p = Profile {
            id: "t".into(),
            name: "t".into(),
            game: crate::types::GameId::Default,
            device_models: vec![model],
            bindings: BTreeMap::new(),
            model_bindings: BTreeMap::new(),
            stick_mode: StickMode::default(),
            lighting: Lighting {
                effect: LightingEffect::None,
                brightness: 80,
                color: None,
            },
            unknown_key_ids: false,
            performance: None,
            zones: BTreeMap::new(),
            setup_note: None,
            shipped_revision: None,
        };
        for (id, action) in binds {
            p.bindings.insert(id, action);
        }
        let mut e = RemapEngine::new(model);
        e.apply_profile(&p);
        e
    }

    fn naga(code: u16, value: i32) -> RawEvent {
        RawEvent {
            vid: USB_VID_RAZER,
            pid: crate::devices::naga::USB_PID_NAGA_LEFT_HANDED,
            ev_type: 1,
            code,
            value,
        }
    }

    #[test]
    fn an_unbound_naga_tilt_sends_nothing_and_a_bound_one_scrolls_sideways() {
        use crate::keymap::{NAGA_TILT_LEFT_CODE, NAGA_TILT_RIGHT_CODE, REL_HWHEEL};
        let mut e = profile_with(
            DeviceModel::NagaLeftHanded,
            KeyId::NagaTiltRight,
            Action::Mouse {
                target: MouseTarget::Scroll {
                    scroll: crate::types::ScrollDir::Right,
                },
            },
        );
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        e.handle(naga(NAGA_TILT_LEFT_CODE, 1), &mut s, &mut c);
        e.handle(naga(NAGA_TILT_LEFT_CODE, 0), &mut s, &mut c);
        assert!(s.0.is_empty(), "unbound tilt: {:?}", s.0);
        e.handle(naga(NAGA_TILT_RIGHT_CODE, 1), &mut s, &mut c);
        e.handle(naga(NAGA_TILT_RIGHT_CODE, 0), &mut s, &mut c);
        assert_eq!(
            s.0,
            vec![Emitted {
                keyboard: false,
                ev_type: EV_REL,
                code: REL_HWHEEL,
                value: 1,
            }]
        );
    }

    #[test]
    fn scroll_mode_keys_are_recorded_for_the_daemon_and_send_nothing() {
        let mut e = profile_with_bindings(
            DeviceModel::NagaLeftHanded,
            vec![(KeyId::NagaTopFront, Action::ScrollModeToggle)],
        );
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        e.handle(naga(183, 1), &mut s, &mut c);
        e.handle(naga(183, 0), &mut s, &mut c);
        e.handle(naga(183, 1), &mut s, &mut c);
        e.handle(naga(183, 0), &mut s, &mut c);
        assert_eq!(e.take_scroll_mode_toggles(), 2, "once per press");
        assert_eq!(e.take_scroll_mode_toggles(), 0, "taken once");
        assert!(s.0.is_empty(), "nothing is typed");
    }

    #[test]
    fn dpi_keys_are_recorded_for_the_daemon_and_send_nothing() {
        let mut e = profile_with_bindings(
            DeviceModel::NagaLeftHanded,
            vec![
                (KeyId::NagaTopFront, Action::DpiUp),
                (KeyId::NagaGrid01, Action::DpiClutch { dpi: 400 }),
            ],
        );
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        let one = crate::keymap::token_to_evdev(KeyToken::Num1);
        e.handle(naga(183, 1), &mut s, &mut c);
        e.handle(naga(183, 0), &mut s, &mut c);
        e.handle(naga(one, 1), &mut s, &mut c);
        assert_eq!(
            e.take_dpi_requests(),
            vec![DpiRequest::Up, DpiRequest::ClutchOn(400)]
        );
        e.handle(naga(one, 0), &mut s, &mut c);
        assert_eq!(e.take_dpi_requests(), vec![DpiRequest::ClutchOff]);
        assert!(e.take_dpi_requests().is_empty(), "taken once");
        assert!(s.0.is_empty(), "{:?}", s.0);
    }

    #[test]
    fn an_unbound_naga_grid_button_types_its_digit() {
        let mut e = profile_with_bindings(DeviceModel::NagaLeftHanded, vec![]);
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        let one = crate::keymap::token_to_evdev(KeyToken::Num1);
        e.handle(naga(one, 1), &mut s, &mut c);
        e.handle(naga(one, 0), &mut s, &mut c);
        assert_eq!(
            s.0.iter()
                .map(|x| (x.keyboard, x.code, x.value))
                .collect::<Vec<_>>(),
            vec![(true, one, 1), (true, one, 0)]
        );
    }

    #[test]
    fn the_v2_thumb_pad_arrives_as_arrow_keys_two_at_a_time() {
        // A real V2 (1532:022b) sends its thumb pad as the four arrow keys
        // on its extra-keys node, not as a hat. A corner push holds two of
        // them at once, so both bound directions fire.
        let key = |token: KeyToken| Action::Key {
            key: token,
            modifiers: vec![],
        };
        let mut e = profile_with_bindings(
            DeviceModel::V2,
            vec![
                (KeyId::ThumbN, key(KeyToken::W)),
                (KeyId::ThumbW, key(KeyToken::A)),
            ],
        );
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        let w = crate::keymap::token_to_evdev(KeyToken::W);
        let a = crate::keymap::token_to_evdev(KeyToken::A);
        let arrow = |code: u16, value: i32| RawEvent {
            vid: USB_VID_RAZER,
            pid: USB_PID_TARTARUS_V2,
            ev_type: 1,
            code,
            value,
        };
        let up = crate::keymap::token_to_evdev(KeyToken::Up);
        let left = crate::keymap::token_to_evdev(KeyToken::Left);

        // North-west: up and left are held together.
        e.handle(arrow(up, 1), &mut s, &mut c);
        e.handle(arrow(left, 1), &mut s, &mut c);
        assert!(s.0.iter().any(|x| x.code == w && x.value == 1));
        assert!(s.0.iter().any(|x| x.code == a && x.value == 1));

        // The pad repeats while a direction is held. A repeat must not
        // press the binding again.
        s.0.clear();
        e.handle(arrow(up, 2), &mut s, &mut c);
        assert!(s.0.is_empty(), "a pad repeat plays nothing");

        // Letting go of both releases both.
        e.handle(arrow(up, 0), &mut s, &mut c);
        e.handle(arrow(left, 0), &mut s, &mut c);
        assert!(s.0.iter().any(|x| x.code == w && x.value == 0));
        assert!(s.0.iter().any(|x| x.code == a && x.value == 0));

        // An unbound direction is swallowed, not leaked as its arrow key.
        s.0.clear();
        let right = crate::keymap::token_to_evdev(KeyToken::Right);
        e.handle(arrow(right, 1), &mut s, &mut c);
        assert!(s.0.is_empty(), "an unbound direction leaks nothing");
    }

    #[test]
    fn pro_remaps_the_codes_a_real_pad_sends() {
        let mut p = Profile {
            id: "t".into(),
            name: "t".into(),
            game: crate::types::GameId::Default,
            device_models: vec![DeviceModel::Pro],
            bindings: BTreeMap::new(),
            model_bindings: BTreeMap::new(),
            stick_mode: StickMode::default(),
            lighting: Lighting {
                effect: LightingEffect::None,
                brightness: 80,
                color: None,
            },
            unknown_key_ids: false,
            performance: None,
            zones: BTreeMap::new(),
            setup_note: None,
            shipped_revision: None,
        };
        let key = |token: KeyToken| Action::Key {
            key: token,
            modifiers: vec![],
        };
        p.bindings.insert(KeyId::Kp07, key(KeyToken::D));
        p.bindings.insert(KeyId::Kp20, key(KeyToken::S));
        p.bindings.insert(KeyId::ThumbN, key(KeyToken::W));
        let mut e = RemapEngine::new(DeviceModel::Pro);
        e.apply_profile(&p);
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        let press = |code: u16, value: i32| RawEvent {
            vid: USB_VID_RAZER,
            pid: crate::constants::USB_PID_TARTARUS_PRO,
            ev_type: 1,
            code,
            value,
        };
        let d = crate::keymap::token_to_evdev(KeyToken::D);
        let w = crate::keymap::token_to_evdev(KeyToken::W);
        let s_key = crate::keymap::token_to_evdev(KeyToken::S);

        // Key 07 sends Q on a real Pro, and lands on kp07, not on kp11.
        e.handle(press(16, 1), &mut s, &mut c);
        e.handle(press(16, 0), &mut s, &mut c);
        assert!(s
            .0
            .iter()
            .any(|x| x.keyboard && x.code == d && x.value == 1));
        assert!(s
            .0
            .iter()
            .any(|x| x.keyboard && x.code == d && x.value == 0));

        // The thumb space key.
        e.handle(press(57, 1), &mut s, &mut c);
        assert!(s
            .0
            .iter()
            .any(|x| x.keyboard && x.code == s_key && x.value == 1));

        // The stick: north fires its binding, and an east press with no
        // binding is swallowed rather than leaking the arrow key.
        e.handle(press(103, 1), &mut s, &mut c);
        assert!(s
            .0
            .iter()
            .any(|x| x.keyboard && x.code == w && x.value == 1));
        s.0.clear();
        e.handle(press(106, 1), &mut s, &mut c);
        assert!(s.0.is_empty(), "an unbound stick direction leaks nothing");

        // The mode button with no binding passes on what the pad sends.
        s.0.clear();
        e.handle(press(56, 1), &mut s, &mut c);
        e.handle(press(56, 0), &mut s, &mut c);
        assert!(s.0.iter().any(|x| x.code == 56 && x.value == 1));
        assert!(s.0.iter().any(|x| x.code == 56 && x.value == 0));
    }

    #[test]
    fn analog_uses_press_and_release_ratios() {
        let mut e = profile_with(
            DeviceModel::V2Pro,
            KeyId::AnalogRight,
            Action::Key {
                key: KeyToken::D,
                modifiers: vec![],
            },
        );
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        let d = crate::keymap::token_to_evdev(KeyToken::D);
        let press = RawEvent {
            vid: USB_VID_RAZER,
            pid: crate::constants::USB_PID_TARTARUS_V2_PRO,
            ev_type: 3,
            code: 0,
            // A gamepad axis: full right is 32767, so these are 43%, 31%
            // and 27% of the travel, over and under the 40% press and 30%
            // release points.
            value: 14000,
        };
        e.handle(press, &mut s, &mut c);
        assert!(s.0.iter().any(|x| x.code == d && x.value == 1));
        s.0.clear();
        e.handle(
            RawEvent {
                value: 10000,
                ..press
            },
            &mut s,
            &mut c,
        );
        assert!(s.0.is_empty());
        e.handle(
            RawEvent {
                value: 9000,
                ..press
            },
            &mut s,
            &mut c,
        );
        assert!(s.0.iter().any(|x| x.code == d && x.value == 0));
    }

    #[test]
    fn mouse_action_emits_on_mouse_device() {
        use crate::types::MouseButton;
        let mut e = engine_with(Action::Mouse {
            target: crate::types::MouseTarget::Button {
                button: MouseButton::Left,
            },
        });
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        e.handle(press_kp01(), &mut s, &mut c);
        e.handle(
            RawEvent {
                value: 0,
                ..press_kp01()
            },
            &mut s,
            &mut c,
        );
        assert!(s
            .0
            .iter()
            .any(|x| !x.keyboard && x.code == 272 && x.value == 1));
        assert!(s
            .0
            .iter()
            .any(|x| !x.keyboard && x.code == 272 && x.value == 0));
    }

    #[test]
    fn hold_repeat_emits_extra_down_when_rate_elapsed() {
        let mut e = engine_with(Action::HoldRepeat {
            inner: Box::new(Action::Key {
                key: KeyToken::E,
                modifiers: vec![],
            }),
            rate_ms: 40,
        });
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        e.handle(press_kp01(), &mut s, &mut c);
        c.t = 40;
        e.tick(&mut s, &mut c);
        let ecode = crate::keymap::token_to_evdev(KeyToken::E);
        let downs =
            s.0.iter()
                .filter(|x| x.code == ecode && x.value == 1)
                .count();
        assert_eq!(downs, 2);
    }

    #[test]
    fn hold_repeat_ignores_kernel_auto_repeat() {
        let mut e = engine_with(Action::HoldRepeat {
            inner: Box::new(Action::Key {
                key: KeyToken::E,
                modifiers: vec![],
            }),
            rate_ms: 40,
        });
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        e.handle(press_kp01(), &mut s, &mut c);
        c.t = 40;
        e.handle(
            RawEvent {
                value: 2,
                ..press_kp01()
            },
            &mut s,
            &mut c,
        );
        let ecode = crate::keymap::token_to_evdev(KeyToken::E);
        let downs =
            s.0.iter()
                .filter(|x| x.code == ecode && x.value == 1)
                .count();
        assert_eq!(downs, 1);
        e.tick(&mut s, &mut c);
        let downs =
            s.0.iter()
                .filter(|x| x.code == ecode && x.value == 1)
                .count();
        assert_eq!(downs, 2);
    }

    #[test]
    fn macro_press_does_not_sleep_and_other_keys_remap() {
        use crate::types::{Edge, MacroKind, MacroStep};
        let mut p = Profile {
            id: "t".into(),
            name: "t".into(),
            game: crate::types::GameId::Default,
            device_models: vec![DeviceModel::V2],
            bindings: BTreeMap::new(),
            model_bindings: BTreeMap::new(),
            stick_mode: StickMode::default(),
            lighting: Lighting {
                effect: LightingEffect::None,
                brightness: 80,
                color: None,
            },
            unknown_key_ids: false,
            performance: None,
            zones: BTreeMap::new(),
            setup_note: None,
            shipped_revision: None,
        };
        p.bindings.insert(
            KeyId::Kp01,
            Action::Macro {
                steps: vec![MacroStep {
                    kind: MacroKind::Key {
                        key: KeyToken::Num1,
                        modifiers: vec![],
                    },
                    edge: Edge::Tap,
                    delay_ms: 50,
                }],
            },
        );
        p.bindings.insert(
            KeyId::Kp02,
            Action::Key {
                key: KeyToken::Q,
                modifiers: vec![],
            },
        );
        let mut e = RemapEngine::new(DeviceModel::V2);
        e.apply_profile(&p);
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        e.handle(press_kp01(), &mut s, &mut c);
        assert_eq!(c.t, 0, "macro must not sleep inside handle");
        assert!(e.has_timed_work());
        let kp02 = RawEvent {
            vid: USB_VID_RAZER,
            pid: USB_PID_TARTARUS_V2,
            ev_type: 1,
            code: 3,
            value: 1,
        };
        e.handle(kp02, &mut s, &mut c);
        let q = crate::keymap::token_to_evdev(KeyToken::Q);
        assert!(s.0.iter().any(|x| x.code == q && x.value == 1));
        let one = crate::keymap::token_to_evdev(KeyToken::Num1);
        e.handle(press_kp01(), &mut s, &mut c);
        let ones = s.0.iter().filter(|x| x.code == one && x.value == 1).count();
        assert_eq!(ones, 1, "second macro press is ignored while busy");
    }

    #[test]
    fn a_switch_key_asks_for_the_profile_and_sends_nothing() {
        let mut e = engine_with(Action::SwitchProfile {
            profile: "dota-2".into(),
        });
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        e.handle(press_kp01(), &mut s, &mut c);
        assert_eq!(
            e.take_profile_switch(),
            Some(ProfileSwitch::To("dota-2".into()))
        );
        assert_eq!(e.take_profile_switch(), None, "one press asks once");
        e.handle(
            RawEvent {
                value: 0,
                ..press_kp01()
            },
            &mut s,
            &mut c,
        );
        assert!(s.0.is_empty(), "no keystroke may leak to the desktop");
        assert_eq!(e.take_profile_switch(), None, "the release asks nothing");
    }

    #[test]
    fn a_next_key_asks_for_the_next_profile() {
        let mut e = engine_with(Action::NextProfile);
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        e.handle(press_kp01(), &mut s, &mut c);
        assert_eq!(e.take_profile_switch(), Some(ProfileSwitch::Next));
        assert!(s.0.is_empty());
    }

    fn v2_pro_event(ev_type: u16, code: u16, value: i32) -> RawEvent {
        RawEvent {
            vid: USB_VID_RAZER,
            pid: crate::constants::USB_PID_TARTARUS_V2_PRO,
            ev_type,
            code,
            value,
        }
    }

    #[test]
    fn v2_pro_is_grabbed_and_its_extra_keys_remap() {
        assert!(allow_grab(
            USB_VID_RAZER,
            crate::constants::USB_PID_TARTARUS_V2_PRO
        ));
        let mut e = profile_with(
            DeviceModel::V2Pro,
            KeyId::Kp21,
            Action::Key {
                key: KeyToken::F1,
                modifiers: vec![],
            },
        );
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        let grave = 41;
        e.handle(v2_pro_event(1, grave, 1), &mut s, &mut c);
        e.handle(v2_pro_event(1, grave, 0), &mut s, &mut c);
        let f1 = crate::keymap::token_to_evdev(KeyToken::F1);
        assert_eq!(
            s.0.iter().map(|x| (x.code, x.value)).collect::<Vec<_>>(),
            vec![(f1, 1), (f1, 0)]
        );
    }

    #[test]
    fn v2_pro_gamepad_stick_presses_past_the_threshold() {
        let mut e = profile_with(
            DeviceModel::V2Pro,
            KeyId::AnalogUp,
            Action::Key {
                key: KeyToken::W,
                modifiers: vec![],
            },
        );
        assert!(e.binds_stick());
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        let w = crate::keymap::token_to_evdev(KeyToken::W);
        // Resting and small wobble around 0 do nothing.
        e.handle(v2_pro_event(3, ABS_Y, -771), &mut s, &mut c);
        e.handle(v2_pro_event(3, ABS_X, 2162), &mut s, &mut c);
        assert!(s.0.is_empty(), "{:?}", s.0);
        e.handle(v2_pro_event(3, ABS_Y, -30000), &mut s, &mut c);
        assert_eq!(s.0.last().map(|x| (x.code, x.value)), Some((w, 1)));
        e.handle(v2_pro_event(3, ABS_Y, -1000), &mut s, &mut c);
        assert_eq!(s.0.last().map(|x| (x.code, x.value)), Some((w, 0)));
    }

    #[test]
    fn v2_pro_stick_as_wasd_never_leaves_a_key_held_after_it_returns() {
        let p: Profile =
            serde_json::from_str(crate::pack::shipped_json("deadlock").unwrap()).unwrap();
        let mut e = RemapEngine::new(DeviceModel::V2Pro);
        e.apply_profile(&p);
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        let mut stick = |x: i32, y: i32, s: &mut FakeSink| {
            e.handle(v2_pro_event(3, ABS_X, x), s, &mut c);
            e.handle(v2_pro_event(3, ABS_Y, y), s, &mut c);
        };
        // Up, a diagonal, a flick straight across the centre, a slow circle,
        // then back to a resting wobble of a few hundred.
        let path = [
            (0, -32768),
            (23000, -23000),
            (32767, 0),
            (-32768, 0),
            (0, 32767),
            (-23000, 23000),
            (-32768, 0),
            (-23000, -23000),
            (0, -32768),
            (12000, -9000),
            (300, -250),
            (-120, 80),
        ];
        for (x, y) in path {
            stick(x, y, &mut s);
        }
        let mut held = std::collections::BTreeSet::new();
        for ev in &s.0 {
            match ev.value {
                1 => {
                    assert!(held.insert(ev.code), "{} pressed twice", ev.code);
                }
                0 => {
                    assert!(held.remove(&ev.code), "{} released unpressed", ev.code);
                }
                _ => {}
            }
        }
        assert!(held.is_empty(), "still held: {held:?}");
        let pressed: std::collections::BTreeSet<u16> =
            s.0.iter()
                .filter(|ev| ev.value == 1)
                .map(|ev| ev.code)
                .collect();
        let wasd: std::collections::BTreeSet<u16> =
            [KeyToken::W, KeyToken::A, KeyToken::S, KeyToken::D]
                .into_iter()
                .map(crate::keymap::token_to_evdev)
                .collect();
        assert_eq!(pressed, wasd, "the path pushes all four ways");
    }

    #[test]
    fn v2_pro_stick_drives_the_same_keys_in_every_synapse_mode() {
        let p: Profile =
            serde_json::from_str(crate::pack::shipped_json("deadlock").unwrap()).unwrap();
        let w = crate::keymap::token_to_evdev(KeyToken::W);
        let d = crate::keymap::token_to_evdev(KeyToken::D);
        let ctrl = crate::keymap::token_to_evdev(KeyToken::LeftCtrl);
        // (x code, y code, full push value, click button)
        let modes = [
            (ABS_X, ABS_Y, 32767, crate::keymap::BTN_THUMBL),
            (ABS_RX, ABS_RY, 32767, crate::keymap::BTN_THUMBR),
            (ABS_HAT0X, ABS_HAT0Y, 1, crate::keymap::BTN_THUMBR),
        ];
        for (x, y, full, click) in modes {
            let mut e = RemapEngine::new(DeviceModel::V2Pro);
            e.apply_profile(&p);
            let mut s = FakeSink(vec![]);
            let mut c = FakeClock { t: 0 };
            let codes = |s: &FakeSink| s.0.iter().map(|ev| (ev.code, ev.value)).collect::<Vec<_>>();
            e.handle(v2_pro_event(3, y, -full), &mut s, &mut c);
            e.handle(v2_pro_event(3, y, 0), &mut s, &mut c);
            assert_eq!(codes(&s), vec![(w, 1), (w, 0)], "up, mode {x}");
            s.0.clear();
            e.handle(v2_pro_event(3, x, full), &mut s, &mut c);
            e.handle(v2_pro_event(3, x, 0), &mut s, &mut c);
            assert_eq!(codes(&s), vec![(d, 1), (d, 0)], "right, mode {x}");
            s.0.clear();
            e.handle(v2_pro_event(1, click, 1), &mut s, &mut c);
            e.handle(v2_pro_event(1, click, 0), &mut s, &mut c);
            assert_eq!(codes(&s), vec![(ctrl, 1), (ctrl, 0)], "click, mode {x}");
        }
    }

    fn deadlock_on_v2_pro(mode: StickMode, rotation: i32) -> RemapEngine {
        let mut p: Profile =
            serde_json::from_str(crate::pack::shipped_json("deadlock").unwrap()).unwrap();
        p.stick_mode = mode;
        let mut e = RemapEngine::new(DeviceModel::V2Pro);
        e.apply_profile(&p);
        e.set_stick_rotation(rotation);
        e
    }

    fn push(e: &mut RemapEngine, x: i32, y: i32, s: &mut FakeSink) {
        let mut c = FakeClock { t: 0 };
        e.handle(v2_pro_event(3, ABS_X, x), s, &mut c);
        e.handle(v2_pro_event(3, ABS_Y, y), s, &mut c);
    }

    fn held_keys(s: &FakeSink) -> std::collections::BTreeSet<u16> {
        let mut held = std::collections::BTreeSet::new();
        for ev in s.0.iter().filter(|ev| ev.ev_type == EV_KEY) {
            if ev.value == 1 {
                held.insert(ev.code);
            } else if ev.value == 0 {
                held.remove(&ev.code);
            }
        }
        held
    }

    #[test]
    fn rotate_stick_turns_clockwise_and_stays_in_range() {
        let close = |(ax, ay): (f32, f32), (bx, by): (f32, f32)| {
            (ax - bx).abs() < 1e-4 && (ay - by).abs() < 1e-4
        };
        // Up (y negative) turned 90 degrees clockwise is right.
        assert!(close(rotate_stick(0.0, -1.0, 90), (1.0, 0.0)));
        // Right turned -90 (counter-clockwise) is up.
        assert!(close(rotate_stick(1.0, 0.0, -90), (0.0, -1.0)));
        assert!(close(rotate_stick(0.3, 0.4, 0), (0.3, 0.4)));
        assert!(close(rotate_stick(1.0, 0.0, 180), (-1.0, 0.0)));
        let (x, y) = rotate_stick(1.0, 1.0, 45);
        assert!(
            x.abs() <= 1.0 && y.abs() <= 1.0,
            "a turned corner is clamped"
        );
    }

    #[test]
    fn a_turned_stick_sends_the_keys_for_where_the_player_pushes() {
        let w = crate::keymap::token_to_evdev(KeyToken::W);
        // The player pushes forward but the stick reads right: -90 fixes it.
        let mut e = deadlock_on_v2_pro(StickMode::Keys8, -90);
        let mut s = FakeSink(vec![]);
        push(&mut e, 32767, 0, &mut s);
        assert_eq!(held_keys(&s), [w].into());
        push(&mut e, 0, 0, &mut s);
        assert!(held_keys(&s).is_empty());
    }

    /// Deadlock on the V2 Pro, with up-right bound to E.
    fn deadlock_with_up_right(mode: StickMode) -> Profile {
        let mut p = deadlock_with_mode(mode);
        p.layout_mut(Some(DeviceModel::V2Pro)).insert(
            KeyId::AnalogUpRight,
            Action::Key {
                key: KeyToken::E,
                modifiers: vec![],
            },
        );
        p
    }

    #[test]
    fn a_bound_diagonal_sends_its_own_key_and_an_unbound_one_holds_two() {
        let w = crate::keymap::token_to_evdev(KeyToken::W);
        let a = crate::keymap::token_to_evdev(KeyToken::A);
        let e_key = crate::keymap::token_to_evdev(KeyToken::E);
        let mut e = RemapEngine::new(DeviceModel::V2Pro);
        e.apply_profile(&deadlock_with_up_right(StickMode::Keys8));
        let mut s = FakeSink(vec![]);
        // Up-right is bound: E alone, not W and D.
        push(&mut e, 23000, -23000, &mut s);
        assert_eq!(held_keys(&s), [e_key].into());
        // Slide round to straight up: E lets go, W presses.
        push(&mut e, 0, -30000, &mut s);
        assert_eq!(held_keys(&s), [w].into());
        // Up-left is not bound: it holds W and A, as before.
        push(&mut e, -23000, -23000, &mut s);
        assert_eq!(held_keys(&s), [w, a].into());
        // Back to up-right, then let go: nothing left held.
        push(&mut e, 23000, -23000, &mut s);
        assert_eq!(held_keys(&s), [e_key].into());
        push(&mut e, 0, 0, &mut s);
        assert!(held_keys(&s).is_empty(), "{:?}", held_keys(&s));
    }

    #[test]
    fn four_way_mode_ignores_a_bound_diagonal() {
        let w = crate::keymap::token_to_evdev(KeyToken::W);
        let mut e = RemapEngine::new(DeviceModel::V2Pro);
        e.apply_profile(&deadlock_with_up_right(StickMode::Keys4));
        let mut s = FakeSink(vec![]);
        push(&mut e, 12000, -30000, &mut s);
        push(&mut e, 23000, -23000, &mut s);
        assert_eq!(held_keys(&s), [w].into());
    }

    #[test]
    fn a_profile_change_lets_go_of_a_held_diagonal() {
        let mut e = RemapEngine::new(DeviceModel::V2Pro);
        e.apply_profile(&deadlock_with_up_right(StickMode::Keys8));
        let mut s = FakeSink(vec![]);
        push(&mut e, 23000, -23000, &mut s);
        assert_eq!(held_keys(&s).len(), 1);
        // Unbinding the diagonal changes what the stick does mid-push.
        e.apply_profile(&deadlock_with_mode(StickMode::Keys8));
        tick_once(&mut e, &mut s);
        let w = crate::keymap::token_to_evdev(KeyToken::W);
        let d = crate::keymap::token_to_evdev(KeyToken::D);
        assert_eq!(
            held_keys(&s),
            [w, d].into(),
            "E let go; the push read again holds its two neighbours"
        );
        push(&mut e, 0, 0, &mut s);
        assert!(held_keys(&s).is_empty());
    }

    #[test]
    fn eight_way_holds_two_keys_on_a_diagonal_and_four_way_holds_one() {
        let w = crate::keymap::token_to_evdev(KeyToken::W);
        let d = crate::keymap::token_to_evdev(KeyToken::D);
        let mut e = deadlock_on_v2_pro(StickMode::Keys8, 0);
        let mut s = FakeSink(vec![]);
        push(&mut e, 23000, -23000, &mut s);
        assert_eq!(held_keys(&s), [w, d].into());

        let mut e = deadlock_on_v2_pro(StickMode::Keys4, 0);
        let mut s = FakeSink(vec![]);
        // Mostly up, a little right: only W.
        push(&mut e, 12000, -30000, &mut s);
        assert_eq!(held_keys(&s), [w].into());
        // Swing to an exact diagonal: W stays, no flicker to D.
        push(&mut e, 23000, -23000, &mut s);
        assert_eq!(held_keys(&s), [w].into());
        // Clearly right now: W lets go, D presses.
        push(&mut e, 32000, -5000, &mut s);
        assert_eq!(held_keys(&s), [d].into());
        let presses = s.0.iter().filter(|ev| ev.value == 1).count();
        assert_eq!(presses, 2, "one press per direction, no flicker");
        push(&mut e, 0, 0, &mut s);
        assert!(held_keys(&s).is_empty());
    }

    #[test]
    fn analog_mode_hands_the_turned_stick_to_the_virtual_controller() {
        for (mode, code_x, code_y, button) in [
            (StickMode::AnalogLeft, ABS_X, ABS_Y, BTN_THUMBL),
            (StickMode::AnalogRight, ABS_RX, ABS_RY, BTN_THUMBR),
        ] {
            let mut e = deadlock_on_v2_pro(mode, -90);
            assert!(e.binds_stick(), "analog mode takes the stick over");
            let mut s = FakeSink(vec![]);
            push(&mut e, 32767, 0, &mut s);
            let axes: Vec<(u16, i32)> =
                s.0.iter()
                    .filter(|ev| ev.ev_type == EV_ABS)
                    .map(|ev| (ev.code, ev.value))
                    .collect();
            // Read right, turned -90: straight up on the controller.
            assert_eq!(axes.last(), Some(&(code_y, -32767)), "{mode:?}: {axes:?}");
            assert!(!axes.iter().any(|(c, v)| *c == code_x && v.abs() > 1));
            assert!(held_keys(&s).is_empty(), "no keys in analog mode");

            // The click is the stick button, because Deadlock's click binding
            // is replaced by an unbound one here.
            let mut p: Profile =
                serde_json::from_str(crate::pack::shipped_json("deadlock").unwrap()).unwrap();
            p.stick_mode = mode;
            p.model_bindings
                .get_mut(&DeviceModel::V2Pro)
                .unwrap()
                .remove(&KeyId::StickClick);
            e.apply_profile(&p);
            let mut s = FakeSink(vec![]);
            let mut c = FakeClock { t: 0 };
            e.handle(
                v2_pro_event(1, crate::keymap::BTN_THUMBL, 1),
                &mut s,
                &mut c,
            );
            e.handle(
                v2_pro_event(1, crate::keymap::BTN_THUMBL, 0),
                &mut s,
                &mut c,
            );
            assert_eq!(
                s.0.iter().map(|ev| (ev.code, ev.value)).collect::<Vec<_>>(),
                vec![(button, 1), (button, 0)]
            );
        }
    }

    #[test]
    fn a_held_stick_click_is_let_go_on_unplug_and_after_a_mode_change() {
        let click = |value| v2_pro_event(1, crate::keymap::BTN_THUMBL, value);
        let mut p: Profile =
            serde_json::from_str(crate::pack::shipped_json("deadlock").unwrap()).unwrap();
        p.stick_mode = StickMode::AnalogRight;
        p.model_bindings
            .get_mut(&DeviceModel::V2Pro)
            .unwrap()
            .remove(&KeyId::StickClick);
        let right = vec![(BTN_THUMBR, 1), (BTN_THUMBR, 0)];
        let mut c = FakeClock { t: 0 };

        let mut e = RemapEngine::new(DeviceModel::V2Pro);
        e.apply_profile(&p);
        let mut s = FakeSink(vec![]);
        e.handle(click(1), &mut s, &mut c);
        e.release_all();
        e.tick(&mut s, &mut c);
        assert_eq!(key_edges(&s), right);

        let mut s = FakeSink(vec![]);
        e.handle(click(1), &mut s, &mut c);
        p.stick_mode = StickMode::AnalogLeft;
        e.apply_profile(&p);
        e.handle(click(0), &mut s, &mut c);
        assert_eq!(key_edges(&s), right);
    }

    #[test]
    fn an_unbound_stick_and_click_pass_nothing_to_the_virtual_devices() {
        let mut e = profile_with(
            DeviceModel::V2Pro,
            KeyId::Kp01,
            Action::Key {
                key: KeyToken::Q,
                modifiers: vec![],
            },
        );
        assert!(!e.binds_stick());
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        e.handle(v2_pro_event(3, ABS_X, 32767), &mut s, &mut c);
        e.handle(v2_pro_event(3, ABS_X, 0), &mut s, &mut c);
        e.handle(
            v2_pro_event(1, crate::keymap::BTN_THUMBL, 1),
            &mut s,
            &mut c,
        );
        e.handle(
            v2_pro_event(1, crate::keymap::BTN_THUMBL, 0),
            &mut s,
            &mut c,
        );
        assert!(s.0.is_empty(), "{:?}", s.0);
    }

    #[test]
    fn an_unbound_thumb_button_passes_on_its_normal_mode_letter() {
        let mut e = profile_with(
            DeviceModel::V2Pro,
            KeyId::Kp01,
            Action::Key {
                key: KeyToken::Q,
                modifiers: vec![],
            },
        );
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        let code = crate::keymap::V2_PRO_THUMB_BUTTON_2_CODE;
        e.handle(v2_pro_event(1, code, 1), &mut s, &mut c);
        e.handle(v2_pro_event(1, code, 0), &mut s, &mut c);
        let m = crate::keymap::token_to_evdev(KeyToken::M);
        assert_eq!(
            s.0.iter().map(|ev| (ev.code, ev.value)).collect::<Vec<_>>(),
            vec![(m, 1), (m, 0)]
        );
    }

    #[test]
    fn a_bound_thumb_button_plays_its_binding() {
        let mut e = profile_with(
            DeviceModel::V2Pro,
            KeyId::ThumbButton1,
            Action::Key {
                key: KeyToken::F,
                modifiers: vec![],
            },
        );
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        let code = crate::keymap::V2_PRO_THUMB_BUTTON_1_CODE;
        e.handle(v2_pro_event(1, code, 1), &mut s, &mut c);
        e.handle(v2_pro_event(1, code, 0), &mut s, &mut c);
        let f = crate::keymap::token_to_evdev(KeyToken::F);
        assert_eq!(
            s.0.iter().map(|ev| (ev.code, ev.value)).collect::<Vec<_>>(),
            vec![(f, 1), (f, 0)]
        );
    }

    #[test]
    fn a_v2_profile_drives_the_same_keys_on_the_v2_pro() {
        // The shipped Default binds kp06 to Tab; on the V2 Pro, kp06 is the
        // key that sends Tab, so the profile lands where it belongs.
        let p: Profile =
            serde_json::from_str(crate::pack::shipped_json("default").unwrap()).unwrap();
        let mut e = RemapEngine::new(DeviceModel::V2Pro);
        e.apply_profile(&p);
        let mut s = FakeSink(vec![]);
        let mut c = FakeClock { t: 0 };
        let tab = crate::keymap::token_to_evdev(KeyToken::Tab);
        e.handle(v2_pro_event(1, tab, 1), &mut s, &mut c);
        assert_eq!(s.0.last().map(|x| (x.code, x.value)), Some((tab, 1)));
    }

    fn deadlock_with_mode(mode: StickMode) -> Profile {
        let mut p: Profile =
            serde_json::from_str(crate::pack::shipped_json("deadlock").unwrap()).unwrap();
        p.stick_mode = mode;
        p
    }

    fn tick_once(e: &mut RemapEngine, s: &mut FakeSink) {
        let mut c = FakeClock { t: 0 };
        e.tick(s, &mut c);
    }

    fn last_axis(s: &FakeSink, code: u16) -> Option<i32> {
        s.0.iter()
            .rev()
            .find(|ev| ev.ev_type == EV_ABS && ev.code == code)
            .map(|ev| ev.value)
    }

    #[test]
    fn a_held_stick_lets_go_of_its_keys_when_the_mode_turns_analog() {
        let w = crate::keymap::token_to_evdev(KeyToken::W);
        let mut e = deadlock_on_v2_pro(StickMode::Keys8, 0);
        let mut s = FakeSink(vec![]);
        push(&mut e, 0, -32768, &mut s);
        assert_eq!(held_keys(&s), [w].into());

        e.apply_profile(&deadlock_with_mode(StickMode::AnalogLeft));
        assert!(e.has_timed_work(), "the release is owed");
        assert_eq!(e.pending_deadline_ms(), Some(DUE_NOW_MS));
        tick_once(&mut e, &mut s);
        assert!(held_keys(&s).is_empty(), "W is let go");
        assert_eq!(
            last_axis(&s, ABS_Y),
            Some(-GAMEPAD_AXIS_MAX),
            "the stick still pushed is read again as the controller"
        );
        assert!(!e.has_timed_work());
    }

    #[test]
    fn a_pushed_controller_is_centred_when_the_mode_turns_to_keys() {
        let d = crate::keymap::token_to_evdev(KeyToken::D);
        let mut e = deadlock_on_v2_pro(StickMode::AnalogLeft, 0);
        let mut s = FakeSink(vec![]);
        push(&mut e, 32767, 0, &mut s);
        assert_eq!(last_axis(&s, ABS_X), Some(GAMEPAD_AXIS_MAX));

        e.apply_profile(&deadlock_with_mode(StickMode::Keys8));
        tick_once(&mut e, &mut s);
        assert_eq!(last_axis(&s, ABS_X), Some(0), "the controller is centred");
        assert_eq!(held_keys(&s), [d].into(), "the push now presses D");
    }

    #[test]
    fn the_releases_go_out_before_the_next_stick_event() {
        let w = crate::keymap::token_to_evdev(KeyToken::W);
        let mut e = deadlock_on_v2_pro(StickMode::Keys8, 0);
        let mut s = FakeSink(vec![]);
        push(&mut e, 0, -32768, &mut s);
        e.apply_profile(&deadlock_with_mode(StickMode::Keys4));
        // A stick event arrives before any tick: the owed release of W
        // comes first, then W is pressed again under 4-way.
        push(&mut e, 0, -32768, &mut s);
        let edges: Vec<(u16, i32)> = s.0.iter().map(|ev| (ev.code, ev.value)).collect();
        assert_eq!(edges, vec![(w, 1), (w, 0), (w, 1)]);
        assert_eq!(held_keys(&s), [w].into());
    }

    #[test]
    fn an_edit_that_leaves_the_stick_alone_keeps_it_held() {
        let w = crate::keymap::token_to_evdev(KeyToken::W);
        let mut e = deadlock_on_v2_pro(StickMode::Keys8, 0);
        let mut s = FakeSink(vec![]);
        push(&mut e, 0, -32768, &mut s);
        let mut p = deadlock_with_mode(StickMode::Keys8);
        p.model_bindings
            .get_mut(&DeviceModel::V2Pro)
            .unwrap()
            .remove(&KeyId::Kp01);
        e.apply_profile(&p);
        assert!(!e.has_timed_work());
        tick_once(&mut e, &mut s);
        assert_eq!(held_keys(&s), [w].into(), "no release, no blip");
    }

    #[test]
    fn letting_go_of_the_stick_on_unplug_releases_without_pressing_again() {
        let mut e = deadlock_on_v2_pro(StickMode::Keys8, 0);
        let mut s = FakeSink(vec![]);
        push(&mut e, 23000, -23000, &mut s);
        assert_eq!(held_keys(&s).len(), 2);
        e.release_stick();
        tick_once(&mut e, &mut s);
        assert!(held_keys(&s).is_empty());

        let mut e = deadlock_on_v2_pro(StickMode::AnalogRight, 0);
        let mut s = FakeSink(vec![]);
        push(&mut e, 0, 32767, &mut s);
        e.release_stick();
        tick_once(&mut e, &mut s);
        assert_eq!(last_axis(&s, ABS_RY), Some(0));
    }
}
