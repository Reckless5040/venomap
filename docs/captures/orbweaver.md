# Orbweaver button map

Recorded from a Razer Orbweaver (1532:0113, bcdDevice 0200, firmware 1.1)
with `tools/capture.py`, in normal device mode (`device_mode` 00 00).

- `orbweaver-normal.log`: every button once, then the thumb pad's corners.
  Presses made after the last corner are cut off.
- `orbweaver-directions.log`: the thumb pad pushed up, then right. The first
  log has the directions in the order left, up, right, down, so this one
  settles which push sends which key.

| Button | Sends |
|---|---|
| 01 to 05 | KEY_GRAVE, KEY_1, KEY_2, KEY_3, KEY_4 |
| 06 to 10 | KEY_TAB, KEY_Q, KEY_W, KEY_E, KEY_R |
| 11 to 15 | KEY_CAPSLOCK, KEY_A, KEY_S, KEY_D, KEY_F |
| 16 to 20 | KEY_LEFTSHIFT, KEY_Z, KEY_X, KEY_C, KEY_V |
| Thumb key | KEY_SPACE |
| Mode button, above the thumb pad | KEY_LEFTALT |
| Thumb pad up, right, down, left | KEY_UP, KEY_RIGHT, KEY_DOWN, KEY_LEFT |
| Thumb pad corners | the two directions beside the corner, held together |

Everything arrives on interface 0. Interfaces 1 and 2 have input nodes of
their own but sent nothing. Every button has its own code, so the pad does
not need driver mode, and driver mode was not recorded.

## Orbweaver Chroma

No Chroma (1532:0207) has been recorded. Venomap gives it the same map
because OpenRazer lists the same codes for both pads
(`ORBWEAVER_EVENT_MAPPING`).
