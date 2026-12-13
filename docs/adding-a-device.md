# Adding a device

Every device OpenSynapse supports is described once, in `crates/opensynapse-core/src/devices/`. The daemon, the validator and the window read that description; none of them names a model. The Naga Left-Handed (`devices/naga.rs`) is the worked example for a mouse, the Tartarus keypads (`devices/tartarus.rs`) for keypads.

## 1. Record what the buttons send

With the device plugged in and nothing grabbing it:

```
python3 -I tools/capture.py --pid 008d --seconds 120 --log docs/captures/<device>.log
```

Press each button in turn. The log names the node (and its USB interface) each event came from. Note:

- which evdev node and code each button sends,
- buttons that send nothing on evdev but change a byte on a hidraw node (the Naga's tilt),
- whether the device needs OpenRazer's driver mode for some buttons to report on their own. Write `03 00` to its `device_mode` sysfs node and record again.

Write the result up next to the capture, as `docs/button-map.md` did for the Naga in OpenNaga.

## 2. Model and keys (`types.rs`)

- Add a `DeviceModel` variant with a serde name (`naga-left-handed`) and add it to `DeviceModel::ALL`.
- Add a `KeyId` variant per remappable button, with a prefix that names the device (`naga_grid_01`), and add them to `KeyId::ALL`. Add an `is_<device>()` helper, and make the other devices' `has_key` reject the new keys.
- Give each key a name in `labels.rs` (`key_display_name`) and a position (`key_position_text`).

## 3. Key map (`keymap.rs`)

A table of `(KeyId, ev_type, code)`: the code each button sends. A button that only reports through hidraw gets a code of its own from the unused `KEY_MACRO` range (`NAGA_TILT_LEFT_CODE`), which its decoder sends. Add a `KeyMap` constructor for the table.

## 4. Spec (`devices/<family>.rs`)

Fill in a `DeviceSpec` and add it to `REGISTRY` in `devices/mod.rs`:

| Field | What to put |
|---|---|
| `pids`, `name`, `kind`, `family` | USB product ids (wired first, then a wireless receiver's: one model, one set of profiles), display name, `Keypad` or `Mouse`, the family |
| `has_key`, `keymap` | from steps 2 and 3 |
| `needs_driver_mode` | true if some buttons only report in driver mode |
| `extra_input` | the hidraw interface and a `HidDecoder` that turns its reports into `(code, value)` edges |
| `normal_mode_hint` | how to notice the device fell back to normal mode: keys on a given interface, or codes the key map does not know |
| `grab_interfaces` | the USB interfaces whose evdev nodes to hold. Leave a mouse's motion interface out. `None` holds every node. `Some(&[])` holds nothing: the device only gets lighting and performance, and the window drops its Keys tab (`devices/pro_click.rs`) |
| `caps` | DPI maximum, polling rates and lighting zones, if OpenRazer can set them |
| `default_profile` | the id of a shipped profile for the device |

## 5. Default profile

Add `crates/opensynapse-core/profiles/<id>.json` with `device_models` naming only the new model. List its id in `pack::DEVICE_DEFAULT_IDS` and `pack::shipped_json`.

## 6. Window

A keypad is drawn by `crates/opensynapse-qt/src/draw/keypad.rs`, a mouse by `mouse.rs` and the Tartarus V2 Pro by `v2_pro.rs` beside it. Add the device's layout there: where each key sits, and what an unbound key shows.

## 7. udev

Add `input` and `hidraw` lines for the USB id to `packaging/udev/70-opensynapse.rules`, with the `opensynapse` group and the `uaccess` tag.

## 8. Check

`cargo test --workspace` checks that every spec has a unique id, that each key map only sends keys its device has, and that the drawing shows every key once. Then run the daemon from the build tree, press every button, and check what comes out with `evtest` on "OpenSynapse Keyboard".
