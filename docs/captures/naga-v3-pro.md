# Naga V3 Pro button map

Recorded from a Naga V3 Pro with its 12-button side plate, through its
receiver (1532:00e8), with `tools/capture.py`. The logs beside this file are
the captures, with the pointer-motion reports (interface 0 reports with no button bit set) taken out: `naga-v3-pro-normal.log` before driver mode,
`naga-v3-pro-driver.log` with OpenRazer's driver mode (`device_mode` 03 00).

| Button | Normal mode | Driver mode | Interface |
|---|---|---|---|
| Side 1–12 | KEY_1 … KEY_0, KEY_MINUS, KEY_EQUAL | the same | 2 |
| Left click edge, front | (raises the mouse's DPI: report `05 02` on if01) | KEY_F13 | 1 |
| Left click edge, back | (lowers the mouse's DPI) | KEY_F14 | 1 |
| Behind the wheel, front | (vendor report `05 39 01` on if01: scroll mode) | KEY_KPSLASH | 1 |
| Behind the wheel, back | nothing | KEY_F18 | 1 |
| Wheel tilt left / right | REL_HWHEEL −1 / +1, repeating | KEY_F15 / KEY_F16, and bits 0x20 / 0x40 of byte 0 of if00's report | 0 |
| Wheel click | BTN_MIDDLE | BTN_MIDDLE | 0 |
| Underside | nothing | nothing | — |

Interface 0 also carries the pointer, so it is never held: the tilt is read
from its HID report, and the F15 / F16 it sends there reach the desktop too.

## Side plates

`naga-v3-pro-plates.log` records the plates being swapped in driver mode.
The mouse reports every swap on interface 1:

| Report | Meaning |
|---|---|
| `05 0e 00` | plate taken off |
| `05 0e 01` | 2-button plate on |
| `05 0e 04` | 6-button plate on |
| `05 0e 03` | 12-button plate on |

It says nothing about the plate at any other time, so the daemon keeps the
last one it saw in its state file and the window can set it.

The 6-button plate sends KEY_1 … KEY_6 on interface 2, the same as the
12-button plate's first six. It numbers its buttons in a ring: front to back
the top row is 1, 2, 3 and the bottom row 6, 5, 4.

The 2-button plate sends BTN_EXTRA (front) and BTN_SIDE (back) on interface
0, the pointer's node, so they stay the mouse's Forward and Back.
