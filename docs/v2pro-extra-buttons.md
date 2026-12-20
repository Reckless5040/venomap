# Tartarus V2 Pro thumb buttons

Recorded on 2026-11-27 from a real V2 Pro (`1532:02eb`), with OpenRazer's
`razerkbd` (PR #2980 build) bound, using the script that became
`tools/capture.py`. The raw logs are not in this repository.

The pad has no onboard profile or lighting button. Thumbs 2 and 3 handle
onboard profile and keymap switching, and lighting is done in software.

## USB interfaces

| if | class | driver | evdev | role |
|----|-------|--------|-------|------|
| 0 | vendor (XInput) | xpad | "Generic X-Box pad" | thumbstick, stick click (`BTN_THUMBR` here) |
| 1 | HID | razerkbd | keyboard (has `mouse` handler) | face keys **in driver mode**; vendor reports `0x04` (thumbs) and `0x0b` (analog key depth) |
| 2 | HID boot keyboard | razerkbd | keyboard | face keys **in normal mode** |
| 3 | HID | razerkbd | none | control: `device_mode`, `matrix_*` |
| 4 | HID | razerkbd | none | nothing seen |

## Normal mode (`device_mode` = `00 00`, the default)

The thumb buttons arrive on the boot keyboard (if2) as plain letters:

| button | HID usage | evdev |
|--------|-----------|-------|
| thumb 1 (top) | 0x05 | `KEY_B` (48), the same code as face key 26 |
| thumb 2 | 0x10 | `KEY_M` (50) |
| thumb 3 (bottom) | 0x06 | `KEY_C` (46), the same code as face key 19 |

## Driver mode (`device_mode` = `03 00`)

- Face keys move to interface 1 (report `0x01`, standard 8-byte keyboard) and
  keep their codes.
- Each face key press also streams `0b 1f HH LL` reports on if1's hidraw node:
  a 16-bit analog depth ramp up to `ff ff` and back down. This is not used yet.
- The thumb buttons send **no evdev events**. They arrive only as a `0x04`
  report on if1's hidraw node: byte 0 is `04`, and the bytes after it hold
  the codes of the buttons being held:

| button | code |
|--------|------|
| thumb 1 | `0x01` |
| thumb 2 | `0x67` |
| thumb 3 | `0x68` |

  Release is `04 00 …`.
- The stick and stick click are unchanged (xpad on if0).

## What Venomap does with this

While it holds a V2 Pro, the daemon (`crates/venomap-daemon/src/v2pro_extra.rs`):

1. writes `03 00` to `device_mode`;
2. reads if1's hidraw node and turns the `0x04` report into key events with
   codes `KEY_MACRO1`–`KEY_MACRO3`, which map to `thumb_button_1`–`3`;
3. if a key arrives on the boot keyboard (meaning the pad fell back to normal
   mode), writes `03 00` again, at most once every 2 s;
4. on quit, writes `00 00`.

An unbound thumb button passes on B, M or C, the same letter it sends in
normal mode.
