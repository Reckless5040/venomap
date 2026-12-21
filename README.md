# <img src="packaging/icons/venomap.svg" alt="" width="40" align="center"> Venomap

**A Razer Synapse replacement for Linux: key remapping, profiles, macros, DPI and RGB lighting for Razer keypads and mice.**

Supported devices:

| Device | USB id | Notes |
|---|---|---|
| Tartarus V2 | `1532:022b` | keypad |
| Tartarus Pro | `1532:0244` | keypad |
| Tartarus V2 Pro | `1532:02eb` | keypad with a thumbstick |
| Orbweaver | `1532:0113` | keypad, one-colour backlight |
| Orbweaver Chroma | `1532:0207` | keypad; not yet tried on a real one |
| Naga Left-Handed Edition | `1532:008d` | mouse: 12-button thumb grid, tilt wheel, DPI |
| Pro Click V2 | `1532:00d0` wired, `1532:00d1` receiver | mouse: DPI, polling rate and lighting; buttons not remapped |
| Naga V3 Pro (2-, 6- and 12-button side plates) | `1532:00e7` wired, `1532:00e8` receiver | mouse: swappable side plate (12, 6 or 2 buttons), wheel tilt, two buttons behind the wheel and two on the left click's edge, DPI, polling rate, lighting |

![The Venomap window: the profile list on the left, the Tartarus V2 Pro in the middle, and what the selected key sends on the right](docs/screenshots/window-keys.png)

Venomap remaps each device with its own profiles, the way Razer Synapse does on Windows, and sets lighting, DPI and polling rate through OpenRazer. Several devices can be connected at once: each keeps its own active profile, and the window switches between them from the header. If OpenRazer is not running, lighting falls back to OpenRGB for the keypads. With neither, remaps still work and the lighting controls stay off.

Two processes make up the app. A tray daemon grabs the devices, plays the remaps, and talks to OpenRazer. A window, built with Qt 6 and QML, edits profiles and shows the device. Close the window and the daemon keeps remapping. Quit from the tray menu to stop it.

Venomap is based on OpenTartarus by PikkonMG (https://github.com/PikkonMG/opentartarus). Adding another device is described in `docs/adding-a-device.md`, which also has a prompt for doing it with an AI coding agent.

Open the top-right menu to choose a theme. **Default** uses Venomap’s dark palette, **Light** uses a light palette with green accents, and **System** follows your desktop colours. The window remembers this choice in `theme.json`.

Everything Venomap keeps is in `~/.config/venomap`: your profiles in `profiles/`, and which profile each device has active in `state.json`.

## What you need

- Linux, on X11 or Wayland
- A supported device (see the table above)
- Rust and the development files of Qt 6.5 or newer, to build from this tree (on Fedora the `qt6-qtbase-devel` and `qt6-qtdeclarative-devel` packages). The window does not work with Qt 6.4 or older, which is what Ubuntu 24.04 and Debian 12 have: there, use the `.deb` from the releases page, which brings its own Qt.
- OpenRazer, if you want lighting, and on the mice for DPI, polling rate and (on the Naga) driver mode. Keys work without it. Released OpenRazer does not know the Tartarus V2 Pro yet, so on that pad the lighting needs an OpenRazer build with V2 Pro support.

Polychromatic and RazerGenie are frontends for `openrazer-daemon`, not a second driver. You can keep them open. Venomap uses the same daemon on the session bus name `org.razer`, and the same `razerkbd` sysfs nodes. Remaps stay in Venomap.

## What it does

The pad is drawn in the window. Click a key to change what it sends. A key can send:

- a key, with or without Ctrl, Shift, Alt or Super
- a bare Shift, Ctrl or Alt, for sprint, crouch and walk
- a mouse button or wheel step
- a macro, a list of key steps with delays
- the same key over and over while held
- a jump to one profile, or a step to the next one, so the pad can switch its own profile

Select a key and choose an action type. Binding changes apply immediately. Use Undo within seven seconds to restore the previous binding. Hover over a key to see its assignment. For a keyboard shortcut, press "Record a key" and then press the key you want on your keyboard or on the pad. To record a wheel step, scroll any mouse with the pointer over the window. You can also type a combo into the box, or click one of the chips.

Thirteen keypad profiles ship with the app. Default is Razer's own layout: the left of a keyboard, with 1 to 5 on the top row, Tab Q W E R under that, Caps A S D F on the rest row, Shift Z X C at the bottom, Space on the thumb key and the arrow keys on the thumb pad. Any game's own key settings work with it as is.

The other twelve are built from each game's default PC bindings: Counter-Strike 2, Deadlock, Diablo 4, Dota 2, Elden Ring, Elder Scrolls Online, Final Fantasy XIV, Guild Wars 2, Minecraft, Overwatch 2, Path of Exile and World of Warcraft. All of them run on Linux, natively or through Proton. Games that move with WASD put movement on the thumb pad and the most used actions on the rest row. Two profiles need a step inside the game first. Diablo 4 needs its Keyboard Movement preset switched on. Elden Ring uses the layout the game shipped with, and a save made after patch 1.12 has Jump and Dodge on different keys. The Keys panel keeps that note visible as you select keys.

The Tartarus V2 Pro's face is shaped differently, so every profile has a second layout made for it, and the window shows that one when a V2 Pro is plugged in. The busiest actions sit on the rest row and the rows just above and below it, so a small hand reaches them without moving. The top row and the far right column hold only menus and maps. Games that move with WASD put movement on the stick, and pressing the stick does something you want while moving, such as crouch, sprint or dodge. Editing a key on a V2 Pro changes only the V2 Pro layout.

The Orbweaver has a layout of its own in every profile too, shared by the Orbweaver Chroma. Its lower three rows match the V2 Pro layout, the top row holds menus and maps, and games that move with WASD put movement on the thumb pad.

The mice get profiles of their own: a Default for each, World of Warcraft for the Naga Left-Handed, and World of Warcraft and Path of Exile 2 for the Naga V3 Pro. The profile list only shows the profiles made for the device selected in the header.

Selecting a profile activates it immediately. The check mark shows which profile is live. Use its ⋯ menu to duplicate, rename or export it. Choose “Blank profile” to start with no bindings and keep the current lighting and performance settings. Enter a name and press Enter to activate the new profile. The menu also lets you delete a custom profile or restore a shipped profile to its defaults. Both actions ask for confirmation.

Any profile can be renamed, shipped ones included: select it and press "Rename". Enter saves the name and Escape drops it. Renaming a shipped profile counts as an edit, so that copy stops following the app and "Restore defaults" puts its own name back with the rest of it.

The tray menu lists every profile under "Profiles", your own as well as the shipped ones, under the names you gave them.

The first time you apply a shipped profile the app copies it into `~/.config/venomap/profiles/`. Edits go to that copy. A copy you have never edited follows the app: when a new version ships a better layout for that game, your copy is replaced with it. The moment you change one key, the copy becomes yours and the app stops touching it. "Restore defaults" throws your changes away and puts it back under the app's care.

## Tartarus V2

The V2 has 20 keys in rows of 5, 5, 5 and 4, a thumb key under them, a scroll wheel that clicks, and an eight-way thumb pad. The window draws that layout and numbers the keys 01 to 20 along the rows.

On its own the pad sends the left of a keyboard: 1 to 5 on the top row, Tab Q W E R under that, Caps A S D F on the rest row, Shift Z X C at the bottom, and Space on the thumb key. The wheel steps and its click use their own slots. With nothing bound, the mode button next to the wheel still sends the left Alt the pad sends.

The thumb pad sends the four arrow keys, so Venomap binds it as four directions: north, east, south and west. The pad sends no diagonal of its own. Push a corner and it holds two directions at once, so a profile that binds all four gets the diagonal without a binding for it. This was recorded from a real V2 (`1532:022b`, hardware revision `0200`) with nothing else grabbing the pad.

Another remapper that grabs keyboards, such as keyd or input-remapper, takes the V2's key nodes for itself. Venomap then sees no presses from the pad. Stop the other remapper, or leave the keypad out of its configuration.

## Tartarus Pro

The Pro has 20 keys in rows of 5, 5, 5 and 4, a thumb space key under them, a scroll wheel that clicks, and a stick that does not click. The window draws that layout and numbers the keys 01 to 20 along the rows.

On its own the pad sends the left of a keyboard: 1 to 5 on the top row, Tab Q W E R under that, Caps A S D F on the rest row, Shift Z X C at the bottom, and Space on the thumb key. Each of those keys uses the same key slot as the V2 key in the same place, so a profile made on a V2 works on it unchanged. The wheel steps and its click, and the mode button next to the wheel, use their own slots too; with nothing bound, the mode button still sends the left Alt the pad sends.

The stick shows up as the four arrow keys. Venomap binds them as the stick's four directions, the same slots the V2's thumb pad and the V2 Pro's thumbstick use, so every shipped profile's movement bindings work on it as they are. A corner push holds two directions at once. The stick has no press of its own, and it has no analog depth to read, so the analog stick modes the V2 Pro offers are not offered for the Pro.

## Tartarus V2 Pro

The V2 Pro has 27 keys in rows of 6, 6, 6, 5 and 4, a thumbstick that clicks, and no scroll wheel. The window draws that layout and numbers the keys 01 to 27 along the rows.

On its own the pad sends the left of a keyboard: `` ` `` 1 2 3 4 5, Tab Q W E R T, Caps A S D F G, Shift Z X C V, and Ctrl B I Space. Each of those keys uses the same key slot as the V2 key that sends the same thing, so a profile made on a V2 still works on it. The seven keys the V2 does not have (`` ` ``, T, G, V, Ctrl, B, I) keep sending what the pad sends until you bind them. The shipped profiles go further and carry a layout of their own for the V2 Pro, described under the profiles above.

The thumbstick shows up in Linux as a game controller. While the active profile binds no stick direction and no stick click, Venomap leaves the controller alone and games see the stick as usual. Bind any of them and Venomap takes the stick over: a direction presses its key once the stick is pushed 40% of the way, and lets go below 30%. Every shipped profile binds the stick on the V2 Pro except Path of Exile, which you play with the mouse. Synapse on Windows can set the stick to act as the left stick, the right stick or a D-pad, separately for each of the pad's onboard profiles. Venomap reads all three the same way, so a layout keeps working when you switch profiles on the pad.

Select a stick key in the window to set how the stick works. Each profile picks one of four modes:

- **Keys, 8 directions** (the default): each direction presses its key, and a diagonal holds two.
- **Keys, 4 directions**: only the direction pushed furthest presses its key, like a D-pad.
- **Analog: left stick** or **Analog: right stick**: games see the stick on a virtual controller called "Venomap Controller", with its full range. Bound directions are ignored in these modes, and an unbound stick click becomes the controller's stick click.

The rotation slider turns the stick in 15° steps, from −180° to 180°. It holds for every profile, so it suits a pad that sits turned on the desk or a hand that pushes the stick at an angle. If pushing the stick away from you moves right, try −90°.

The three thumb buttons are drawn as T1, T2 and T3 left of the stick, and each one can be bound. In normal mode the pad sends B, M and C for them, the same codes two face keys send, so Venomap puts the pad in OpenRazer's driver mode while the daemon holds it. In driver mode the face keys keep working and each thumb button reports a code of its own on the pad's interface 1 (see `docs/v2pro-extra-buttons.md`). An unbound thumb button still sends its letter. Quitting the daemon puts the pad back in normal mode. This needs OpenRazer's `razerkbd` bound to the pad, for its `device_mode` node; without it the thumb buttons stay unbindable and everything else works as before.

## Orbweaver

The Orbweaver has 20 keys in four rows of 5, a large thumb key, a mode button and a thumb pad, and no scroll wheel. The window draws the pad from above and numbers the keys 01 to 20 along the rows. The thumb pad's four directions are drawn as labelled keys beside it.

On its own the pad sends the left of a keyboard: `` ` `` 1 2 3 4 on the top row, Tab Q W E R under that, Caps A S D F on the rest row, Shift Z X C V at the bottom, and Space on the thumb key. The thumb pad sends the four arrow keys, and a corner push holds two directions at once. With nothing bound, the mode button still sends the left Alt the pad sends. This was recorded from a real Orbweaver (`1532:0113`); see `docs/captures/orbweaver.md`.

The backlight has one colour, so the Lighting tab offers static, breath, none and brightness, and no colour. A profile that asks for any other effect shows as static. Lighting on this pad needs OpenRazer, because OpenRGB does not know it.

The Orbweaver Chroma (`1532:0207`) is the same pad with RGB lighting. Its key map and effects come from OpenRazer's source, and nobody has tried it with Venomap on a real one yet. If you have one, please report whether it works.

## Naga Left-Handed

The Naga Left-Handed Edition is drawn from above, with the thumb grid on the right where a left thumb rests. Click a button to change what it sends. The two clicks and the wheel are not remapped: they share an input node with pointer motion, which Venomap leaves alone.

Remappable buttons: the 12 grid buttons, wheel tilt left and right, the two buttons behind the wheel, and the underside button. Unbound, the grid types `1` to `=`, the buttons behind the wheel send F13 and F14, the underside button sends Left, and the tilt sends nothing. The shipped Default profile scrolls sideways with the tilt and steps the DPI with the buttons behind the wheel.

On its own the mouse plays the keymap stored in its memory, where some buttons send nothing at all. While the daemon holds it, Venomap puts it in OpenRazer's driver mode, so every button reports on its own, and puts it back in normal mode on exit. The tilt is read from the mouse's raw HID report, because the kernel's mouse driver drops it.

The Performance tab sets up to five DPI stages, the stage a profile starts on, and the polling rate. In the button inspector, DPI up and down step through the stages, DPI cycle wraps round them, and a clutch holds a lower DPI while its button is down. The Lighting tab sets the logo, scroll wheel and thumb grid each on their own.

## Pro Click V2

The Pro Click V2 gets a Performance tab and a Lighting tab, and no Keys tab. Venomap sets its DPI stages, the stage a profile starts on, its polling rate and its lighting through OpenRazer, and holds none of its input: the pointer, the clicks and the side buttons go straight to the desktop. The side buttons report on the same input node as pointer motion, which Venomap leaves alone, so they are not remapped.

The mouse works wired and through its USB receiver, with one set of profiles for both. Bluetooth is not handled. The mouse is lit as one zone.

## Naga V3 Pro

The Naga V3 Pro is handled with any of its side plates. Like the Naga Left-Handed it runs in OpenRazer's driver mode, where every button reports as a key of its own: the side plate, the wheel tilt, the two buttons behind the wheel and the two on the left click's outer edge. Without driver mode the edge buttons change DPI, the front button behind the wheel switches the scroll mode and the back one does nothing, all inside the mouse, so none of those could be remapped.

The default profile gives the buttons back what they did on their own where it can: the tilt scrolls sideways and the edge buttons step DPI up and down. The buttons behind the wheel cycle DPI and step to the next profile; rebind them as you like. An unbound button sends what driver mode gives it (F13, F14, keypad `/`, F18).

The tilt also arrives as F15 and F16 on the pointer's own input node, which Venomap never holds, so applications see those two keys as well as whatever the tilt is bound to. The grid's lighting goes through OpenRazer's whole-device effects, which have no wave, starlight or brightness on this mouse: wave shows as spectrum and starlight as a steady colour.

All three side plates work. The mouse reports a swap, and the Keys tab then draws the plate that is on; it says nothing at other times, so after a fresh start the Keys tab offers a side plate picker to set it. The 6-button plate's buttons are the 12-button plate's 1 to 6, numbered round the ring, and share their bindings. The 2-button plate's buttons send the mouse's own Back and Forward on the pointer's node, so they stay Back and Forward and are not remapped.

## Game rules

Venomap is an input remapper, the same kind of tool as keyd or input-remapper. It grabs the keypad and re-emits presses through a virtual keyboard and mouse named "Venomap Keyboard" and "Venomap Mouse". It never reads or touches a game process, and it never pretends to be a different device. Every shipped profile sends exactly one action for one press, and a test enforces that.

That matters because most publishers allow rebinding but ban "one press, many actions". Blizzard applies a one action per keypress rule to World of Warcraft, Diablo IV and Overwatch 2, and counts software key repeat as a violation. Grinding Gear Games allows one server action per input in Path of Exile. ArenaNet's Guild Wars 2 policy is one key for one function. ZeniMax bans all macros in The Elder Scrolls Online. Valve bans hardware and software input automation on its Counter-Strike 2 servers, and FACEIT and ESEA have their own rules. Minecraft servers set their own rules; Hypixel bans auto-clickers at any speed.

So the plain profiles are fine to use. Macros and hold to repeat are not, in most games, and the window says so in red the moment you turn one on. Read your game's rules before you use either in play. Turbo through this app is no different from turbo through Razer Synapse in the eyes of those rules.

There are no profiles for games that do not run on Linux. Riot's Vanguard blocks League of Legends and Valorant, EA stopped Apex Legends on Linux in October 2024, and Epic has never enabled Fortnite's anti-cheat for Proton, so none of those ship.

Nobody has documented a ban for using a uinput remapper on Linux. Nobody can promise one will never happen either. The app keeps its behaviour simple and visible so that, if a publisher ever looks, there is nothing hidden to find.

## Install (Fedora)

Build the RPM from this tree and install it. It replaces the `opentartarus` package if that is installed, since both would grab the same keypad.

```
packaging/rpm/build-rpm.sh
sudo dnf install rpmbuild/RPMS/x86_64/venomap-*.rpm
```

The package installs the programs, the udev rule, the polkit policy and permissions helper, the menu entry, the login autostart entry and the icon. After installing, start Venomap from the menu or log out and back in.

## Install (other distros)

The releases page has a `.deb` for Debian, Ubuntu, Linux Mint and Pop!_OS, and an `.rpm` for Fedora and openSUSE, built by `.github/workflows/release.yml`. Both carry their own Qt 6.8 in `/usr/lib/venomap/qt`, because the window needs Qt 6.5 or newer and Ubuntu 24.04, Ubuntu 22.04 and Debian 12 ship older ones. That Qt is used only by Venomap; the rest of the system keeps its own. Its license notice is in `packaging/licenses/QT-NOTICE.txt`. They have been installed and opened on Ubuntu 22.04 and 24.04, Debian 12 and 13, Fedora and openSUSE Tumbleweed, in containers rather than on real desktops.

`packaging/arch/PKGBUILD` builds an Arch package with Arch's own Qt (from `packaging/arch`, run `makepkg -si`). It has not been tried yet.

## How to build and run

Start the daemon. It owns the tray icon.

```
cargo run -p venomap-daemon
```

Then open the window:

```
cargo run -p venomap-qt
```

The window connects to `$XDG_RUNTIME_DIR/venomap/daemon.sock`. If nothing is listening there it starts the daemon itself. It looks next to its own binary, then in Cargo's `CARGO_BIN_EXE_venomap_daemon`, `CARGO_TARGET_DIR`, `target/debug` and `target/release`. Build the daemon crate at least once so that binary exists. Neither name is on PATH until you install them.

If the window cannot start the daemon, the red banner names the missing program, the permission error, or the socket path. That message is not about OpenRazer. Lighting messages only appear once the window is talking to the daemon.

The window uses your desktop's own title bar and borders: move, resize, minimize, maximize and close it as any other window. On Wayland closing the window exits the window process. On X11 closing hides the window to the tray. The daemon runs on in both cases.

The daemon writes its log to `~/.local/state/venomap/venomap.log`, or under `$XDG_STATE_HOME` if that is set.

## How to test

```
cargo test --workspace
```

The check that talks to a real Tartarus V2 through OpenRazer sysfs is skipped unless you set:

```
VENOMAP_HW_TEST=1
```

## First-run permissions

The devices and `/dev/uinput` need the group `venomap`. The udev rule in `packaging/udev/70-venomap.rules` assigns that group to the input and hidraw nodes of every supported device and to uinput. It also tags them for the logged-in user, so the pad works right after installing, before a new group takes effect at your next login.

`venomap-fix-permissions` is a polkit helper. Its policy is in `packaging/polkit/com.venomap.fix-permissions.policy`. It creates the group, adds your user, and writes the udev rule if it is missing. The "Fix permissions" entry in the window's menu runs that helper through `pkexec` at `/usr/libexec/venomap-fix-permissions`.

After a successful fix, unplug the device, wait a second, and plug it back in. If the app still cannot open the device, sign out and back in so the new group applies.

Login start files are in `packaging/`: a systemd user unit at `packaging/systemd/venomap-daemon.service`, and `packaging/autostart/venomap-daemon.desktop`. The window launcher is `packaging/desktop/venomap.desktop`.

Only one daemon ever runs. It takes an exclusive lock on `daemon.lock`, beside its socket in the runtime directory, before it touches anything else. A second one finds the lock held, writes `already_running` to the log and stops with a success code, so having both login start files in place costs nothing and a service manager does not try again.

### Icon

The tray icon and the window icon are built into the binaries. No install step is needed for them.

To give the desktop menu the same icon, copy the SVG into your own icon directory and refresh the cache:

    mkdir -p ~/.local/share/icons/hicolor/scalable/apps
    cp packaging/icons/venomap.svg ~/.local/share/icons/hicolor/scalable/apps/
    gtk-update-icon-cache -f -t ~/.local/share/icons/hicolor

The last line is optional. Most desktops pick the file up on the next login.

## Layout

- `crates/`
  - `venomap-core`: profile format, remap engine, IPC types, and the shipped layouts in `profiles/`
  - `venomap-daemon`: tray process, device grab, remap playback, lighting
  - `venomap-qt`: the window, in Qt 6 and QML (its program is `venomap-ui`)
  - `venomap-fix-permissions`: polkit helper that installs the udev rule
- `packaging/`: udev rule, systemd user unit, polkit policy, desktop entry, login autostart, icons, the RPM spec, the Arch recipe, the deb install script, and `bundle-qt.sh`, which gathers the Qt the release packages carry
- `docs/adding-a-device.md`: how to add a device
- `tools/capture.py`: records what a device's buttons send

## If you searched for this

People look for this tool under many names. Every one of these describes Venomap:

- Razer Synapse for Linux, Razer Synapse alternative, Synapse replacement
- Razer Tartarus V2 Linux, Tartarus Pro Linux, Tartarus V2 Pro Linux, Razer keypad Linux
- Razer Orbweaver Linux, Orbweaver Chroma Linux, Orbweaver key remapping
- Razer Naga Left-Handed Linux, Naga thumb grid remap, Razer mouse DPI on Linux
- Razer Pro Click V2 Linux, Pro Click V2 DPI and lighting
- Razer Naga V3 Pro Linux, Naga V3 Pro side buttons remap
- Razer keypad remapper, keypad rebind, key remapping, macro editor
- OpenRazer GUI, OpenRazer keypad support, OpenRazer profile manager
- Razer RGB lighting on Linux, Chroma lighting without Windows
- Per-game key profiles for Counter-Strike 2, Deadlock, Diablo 4, Elden Ring, Final Fantasy XIV,
  Guild Wars 2, Minecraft, Overwatch 2, Path of Exile and World of Warcraft

Not supported yet: the Razer Nostromo and the first Tartarus. Only the devices in the table at the top are handled.

## License

MIT. Based on OpenTartarus (MIT); both notices are in `LICENSE`.
