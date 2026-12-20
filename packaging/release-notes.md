Venomap is a Linux app for Razer keypads and mice. It remaps their keys and buttons with per-game profiles, the way Synapse does on Windows, and sets DPI, polling rate and lighting through OpenRazer.

This is the first release. It has been used on Fedora and has not been through other distros yet. If something does not work, please say so, and say which device and which distro you have. CONTRIBUTING.md lists the rest of what helps.

## Supported devices

- Tartarus V2, Tartarus Pro and Tartarus V2 Pro keypads
- Naga Left-Handed Edition and Naga V3 Pro mice: thumb grid, wheel tilt and the extra buttons, DPI stages, polling rate and lighting
- Pro Click V2 mouse: DPI stages, polling rate and lighting (its buttons are not remapped)

Several devices can be connected at once, and each keeps its own active profile.

## What it does

- 13 keypad profiles built from each game's default key bindings, with a layout of each made for the Tartarus V2 Pro's keys and thumbstick
- a default profile for each mouse, plus World of Warcraft for the Naga Left-Handed and World of Warcraft and Path of Exile 2 for the Naga V3 Pro
- any key or button can send a key, a combo, a bare Shift or Ctrl, a mouse button, scrolling, a macro, a DPI change, or a profile switch
- lighting through OpenRazer, falling back to OpenRGB for the keypads
- a tray icon, so the remaps keep running with the window closed

## Install

Debian, Ubuntu, Mint, Pop!_OS:

    sudo apt install ./venomap_*_amd64.deb

Fedora:

    sudo dnf install ./venomap-*.x86_64.rpm

openSUSE:

    sudo zypper install ./venomap-*.x86_64.rpm

Both packages bring their own copy of Qt 6.8, used only by Venomap, so they work on distros whose Qt is older, such as Ubuntu 22.04 and 24.04 and Debian 12.

Arch, CachyOS, Manjaro, EndeavourOS: build the package from `packaging/arch` with `makepkg -si`. The README has the steps.

Then open the app, open the menu, and press "Fix permissions" once. That adds you to the `venomap` group, which is what lets the app open your devices at all. Unplug the device and plug it back in. If the app still cannot find it, sign out and back in.

Lighting, DPI and polling rate need the OpenRazer daemon running. The key remaps do not.

## One warning

Every shipped profile sends one action for one press, which is what game publishers allow. Macros and hold-to-repeat are not, in most games, and several ban them outright. The window turns that warning red the moment you switch one on. The Game rules section of the README has the detail.
