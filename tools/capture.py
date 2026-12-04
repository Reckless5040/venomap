#!/usr/bin/env python3
"""Log every button a Razer mouse sends, on every evdev node at once.

Adapted from OpenTartarus's tools/v2pro_capture.py (MIT).

Reads each evdev node that belongs to the device (and each hidraw node that
is readable) without grabbing anything, so the mouse keeps working while it
records. Pointer motion (REL_X / REL_Y) is left out unless --motion is given.

Usage: python3 -I tools/capture.py [--pid 008d] [--seconds 120] [--motion] [--log FILE]
"""
import argparse
import glob
import os
import select
import struct
import sys
import time

VID = "1532"
EVENT = struct.Struct("llHHi")  # struct input_event on 64-bit Linux
EV_NAMES = {0x00: "SYN", 0x01: "KEY", 0x02: "REL", 0x03: "ABS", 0x04: "MSC"}
REL_NAMES = {0x00: "REL_X", 0x01: "REL_Y", 0x06: "REL_HWHEEL", 0x08: "REL_WHEEL",
             0x0B: "REL_WHEEL_HI_RES", 0x0C: "REL_HWHEEL_HI_RES"}


def interface_of(sys_dev):
    try:
        with open(os.path.join(sys_dev, "..", "bInterfaceNumber")) as f:
            return f.read().strip()
    except OSError:
        return "?"


def evdev_nodes(pid):
    out = []
    for sys_node in sorted(glob.glob("/sys/class/input/event*")):
        dev = os.path.realpath(os.path.join(sys_node, "device", "device"))
        if f":{VID.upper()}:{pid.upper()}." not in dev.upper():
            continue
        out.append((f"/dev/input/{os.path.basename(sys_node)}", interface_of(dev)))
    return out


def hidraw_nodes(pid):
    out = []
    for sys_node in sorted(glob.glob("/sys/class/hidraw/hidraw*")):
        dev = os.path.realpath(os.path.join(sys_node, "device"))
        if f":{VID.upper()}:{pid.upper()}." not in dev.upper():
            continue
        out.append((f"/dev/{os.path.basename(sys_node)}", interface_of(dev)))
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--pid", default="008d", help="USB product id (default 008d, Naga Left-Handed)")
    ap.add_argument("--seconds", type=float, default=0, help="stop after this many seconds (0 = until Ctrl+C)")
    ap.add_argument("--motion", action="store_true", help="also log REL_X / REL_Y")
    ap.add_argument("--log", help="also append the output to this file")
    args = ap.parse_args()

    log = open(args.log, "a") if args.log else None

    def out(line):
        print(line, flush=True)
        if log:
            log.write(line + "\n")
            log.flush()

    fds = {}
    for path, intf in evdev_nodes(args.pid):
        try:
            fds[os.open(path, os.O_RDONLY | os.O_NONBLOCK)] = ("evdev", path, intf)
        except OSError as e:
            out(f"# cannot open {path} (if{intf}): {e}")
    for path, intf in hidraw_nodes(args.pid):
        try:
            fds[os.open(path, os.O_RDONLY | os.O_NONBLOCK)] = ("hidraw", path, intf)
        except OSError as e:
            out(f"# skip {path} (if{intf}): {e.strerror}")
    if not any(kind == "evdev" for kind, _, _ in fds.values()):
        sys.exit(f"no readable evdev node for {VID}:{args.pid}")
    for kind, path, intf in fds.values():
        out(f"# listening {kind} {path} if{intf}")

    start = time.monotonic()
    try:
        while True:
            left = None
            if args.seconds:
                left = args.seconds - (time.monotonic() - start)
                if left <= 0:
                    break
            ready, _, _ = select.select(list(fds), [], [], left)
            for fd in ready:
                kind, path, intf = fds[fd]
                try:
                    data = os.read(fd, EVENT.size * 64 if kind == "evdev" else 64)
                except BlockingIOError:
                    continue
                t = time.monotonic() - start
                if kind == "hidraw":
                    out(f"{t:8.3f} if{intf} hidraw {data.hex(' ')}")
                    continue
                for off in range(0, len(data) - EVENT.size + 1, EVENT.size):
                    _, _, typ, code, value = EVENT.unpack_from(data, off)
                    if typ == 0x00 or (typ == 0x02 and code in (0, 1) and not args.motion):
                        continue
                    name = REL_NAMES.get(code, hex(code)) if typ == 0x02 else hex(code)
                    out(f"{t:8.3f} if{intf} {os.path.basename(path)} "
                        f"{EV_NAMES.get(typ, hex(typ))} {name} {value}")
    except KeyboardInterrupt:
        pass
    finally:
        if log:
            log.close()


if __name__ == "__main__":
    main()
