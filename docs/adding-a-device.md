# Adding a device

Every device Venomap supports is described once, in `crates/venomap-core/src/devices/`. The daemon, the validator and the window read that description. Only the window names models, to pick the drawing and the "connected" label. The Naga Left-Handed (`devices/naga.rs`) is the worked example for a mouse, the Tartarus keypads (`devices/tartarus.rs`) for keypads.

You can follow the steps by hand, or give the prompt under [Using an AI agent](#using-an-ai-agent) to a coding agent and work through them together.

## 1. Record what the buttons send

With the device plugged in and nothing grabbing it:

```
python3 -I tools/capture.py --pid 008d --seconds 120 --log docs/captures/<device>.log
```

Until the device has a udev rule (step 7), reading its nodes needs `sudo`. Press each button in turn, with a pause between them, and write down the order. The log names the node (and its USB interface) each event came from. Note:

- which evdev node and code each button sends,
- buttons that send nothing on evdev but change a byte on a hidraw node (the Naga's tilt),
- whether the device needs OpenRazer's driver mode for some buttons to report on their own. Write `03 00` to its `device_mode` sysfs node and record again.

Write the result up next to the capture, as `docs/captures/naga-v3-pro.md` does for the Naga V3 Pro.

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
| `layout_model` | the model itself, or another one it shares every key with: both then use one layout per profile (`devices/orbweaver.rs`) |
| `has_key`, `keymap` | from steps 2 and 3 |
| `needs_driver_mode` | true if some buttons only report in driver mode |
| `extra_input` | the hidraw interface and a `HidDecoder` that turns its reports into `(code, value)` edges |
| `normal_mode_hint` | how to notice the device fell back to normal mode: keys on a given interface, or codes the key map does not know |
| `grab_interfaces` | the USB interfaces whose evdev nodes to hold. Leave a mouse's motion interface out. `None` holds every node. `Some(&[])` holds nothing: the device only gets lighting and performance, and the window drops its Keys tab (`devices/pro_click.rs`) |
| `side_plate_interface` | the interface that reports side plate swaps, or `None` |
| `caps` | DPI maximum, polling rates, lighting zones and effects, if OpenRazer can set them, and whether the backlight has a single colour |
| `default_profile` | the id of a shipped profile for the device |

## 5. Default profile

Add `crates/venomap-core/profiles/<id>.json` with `device_models` naming only the new model. List its id in `pack::DEVICE_DEFAULT_IDS` and `pack::shipped_json`.

## 6. Window

A keypad is drawn by `crates/venomap-qt/src/draw/keypad.rs`, a mouse by `mouse.rs` and the Tartarus V2 Pro by `v2_pro.rs` beside it. Add the device's layout there: where each key sits, and what an unbound key shows. `mouse.rs` is the Naga Left-Handed's own shape; a mouse of another shape gets a file of its own, as `naga_v3_pro.rs` does. `draw/mod.rs` picks the drawing for each model.

Add the model to `device_pill_text` in `state.rs`, with its text in `theme/strings.rs`.

## 7. udev and README

Add `input` and `hidraw` lines for the USB id to `packaging/udev/70-venomap.rules`, with the `venomap` group and the `uaccess` tag. Add the id to the `udev_rule_allow_list_only` test in `crates/venomap-core/tests/packaging_files.rs`, and the device to the table in `README.md`.

## 8. Check

`cargo test --workspace` checks that every spec has a unique id, that each key map only sends keys its device has, and that the drawing shows every key once. Then run the daemon from the build tree, press every button, and check what comes out with `evtest` on "Venomap Keyboard".

## Using an AI agent

A coding agent that can read and edit files and run commands (Claude Code, Codex, Cursor and the like) can do most of the work. You still have to do what it cannot: press the buttons, run anything that needs `sudo`, and say whether the result works. You need the device itself. Without it there is nothing to record, and a guessed key map will be sent back.

Open the agent in your copy of this repository, fill in the first four lines and paste this:

```text
Add support for a new device to Venomap, in this repository.

Device: <full name, e.g. Razer Naga X>
USB id: <from lsusb, e.g. 1532:0096; give both ids if it has a receiver>
Type: <keypad or mouse>
Buttons: <each one and where it sits, e.g. "12 on the thumb side in 4 rows of 3">

Read docs/adding-a-device.md and CONTRIBUTING.md in full first, then the code
of the supported device closest to this one, in
crates/venomap-core/src/devices/. Follow the guide's steps in order.

Rules:

- Never guess what the hardware does. Key codes, USB interfaces, HID reports
  and whether driver mode is needed come from a capture of this device. DPI
  limits, polling rates and lighting zones come from OpenRazer's source for
  this USB id. Do not copy values from another device or from memory. If you
  cannot find something out, stop and ask me.
- I have the device and you do not. When you need a capture, give me the exact
  command and the order to press the buttons in, then wait. Do not write the
  key map before you have read the log.
- Do not run sudo, install packages, change udev rules on my system or write
  to the device yourself. Give me the command, say what it does, and wait.
- Do not change how the supported devices behave. If a test for one of them
  fails, fix your change, not the test. Adding the new device to a test that
  lists every device is fine.
- Commit and push only when I ask.

Work in this order, and stop for my answer after 1, 2 and 5:

1. Check that the device is not supported already, and whether OpenRazer
   supports it. Tell me which existing device you will follow and why, and
   what the capture has to answer.
2. Take me through the capture, with driver mode as well if some buttons send
   nothing without it. Save the log in docs/captures/ and write the button
   table next to it, as docs/captures/naga-v3-pro.md does. Show me the table,
   with any button that is missing or unclear, so I can check it.
3. Make the changes in steps 2 to 7 of the guide. Let the compiler find every
   match on DeviceModel that needs the new device. Add tests that pin the key
   map to the captured codes.
4. Run these until all three are clean:
     cargo fmt --all --check
     cargo test --workspace
     cargo clippy --workspace --all-targets -- -D warnings
5. Give me a checklist to try on the real device: every button, every lighting
   zone, DPI and polling rate, and unplugging it while a button is held. Fix
   what I report.
6. Draft the pull request text: what was added, what I tested on the real
   device, and what was not tested. Never say something was tested unless I
   told you it was.
```

Read the changes before you open the pull request, and say in it that an agent helped. You are the one vouching that the device works.
