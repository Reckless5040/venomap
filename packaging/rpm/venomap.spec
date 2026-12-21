# Built locally with the user's own Rust toolchain (rustup), so cargo is not
# a BuildRequires. Use packaging/rpm/build-rpm.sh to build.
%global debug_package %{nil}

Name:           venomap
Version:        0.2.1
Release:        1%{?dist}
Summary:        Profiles, remaps, DPI and lighting for Razer keypads and mice
License:        MIT
Source0:        %{name}-%{version}.tar.gz

BuildRequires:  systemd-rpm-macros
Requires:       hicolor-icon-theme
Requires:       polkit
Requires:       udev
# The window loads these at run time, so RPM can't see them.
Requires:       qt6-qtbase-gui
Requires:       qt6-qtdeclarative
Requires:       qt6-qtsvg
# Driver mode, DPI and lighting go through OpenRazer.
Recommends:     openrazer-daemon
# OpenTartarus drives the same keypads, and both cannot hold them at once.
Obsoletes:      opentartarus < 1:0

%description
Venomap remaps Razer devices on Linux and sets their DPI, polling rate
and lighting through OpenRazer: the Tartarus V2, Tartarus Pro and Tartarus
V2 Pro, Orbweaver and Orbweaver Chroma keypads, the Naga Left-Handed Edition and Naga V3 Pro mice, and the
Pro Click V2 mouse (DPI, polling rate and lighting only). A tray daemon does
the remapping for every connected device at once; a settings window edits
the profiles of each. Keys and buttons can send keys, shortcuts, mouse
buttons, scrolling, macros, repeats, DPI changes or profile switches.

Based on OpenTartarus.

%prep
%autosetup

%build
cargo build --release --locked --workspace

%check
cargo test --release --locked --workspace

%install
install -Dm755 target/release/venomap-daemon %{buildroot}%{_bindir}/venomap-daemon
install -Dm755 target/release/venomap-ui %{buildroot}%{_bindir}/venomap-ui
install -Dm755 target/release/venomap-fix-permissions \
    %{buildroot}%{_libexecdir}/venomap-fix-permissions
install -Dm644 packaging/udev/70-venomap.rules \
    %{buildroot}%{_udevrulesdir}/70-venomap.rules
install -Dm644 packaging/polkit/com.venomap.fix-permissions.policy \
    %{buildroot}%{_datadir}/polkit-1/actions/com.venomap.fix-permissions.policy
install -Dm644 packaging/desktop/venomap.desktop \
    %{buildroot}%{_datadir}/applications/venomap.desktop
install -Dm644 packaging/autostart/venomap-daemon.desktop \
    %{buildroot}%{_sysconfdir}/xdg/autostart/venomap-daemon.desktop
install -Dm644 packaging/systemd/venomap-daemon.service \
    %{buildroot}%{_userunitdir}/venomap-daemon.service
install -Dm644 packaging/icons/venomap.svg \
    %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/venomap.svg

%post
getent group venomap >/dev/null || groupadd --system venomap
udevadm control --reload-rules >/dev/null 2>&1 || :
udevadm trigger --subsystem-match=input --subsystem-match=hidraw --subsystem-match=misc >/dev/null 2>&1 || :

%postun
udevadm control --reload-rules >/dev/null 2>&1 || :

%files
%license LICENSE
%doc README.md docs/adding-a-device.md
%{_bindir}/venomap-daemon
%{_bindir}/venomap-ui
%{_libexecdir}/venomap-fix-permissions
%{_udevrulesdir}/70-venomap.rules
%{_datadir}/polkit-1/actions/com.venomap.fix-permissions.policy
%{_datadir}/applications/venomap.desktop
%config(noreplace) %{_sysconfdir}/xdg/autostart/venomap-daemon.desktop
%{_userunitdir}/venomap-daemon.service
%{_datadir}/icons/hicolor/scalable/apps/venomap.svg

%changelog
* Mon Dec 21 2026 platypus - 0.2.1-1
- Add Orbweaver and Orbweaver Chroma support and keypad layouts.

* Mon Dec 21 2026 platypus - 0.2.0-1
- Add theme choices, streamlined binding and profile controls, and pending edit protection.

* Thu Dec 03 2026 platypus - 0.1.0-1
- First package: Tartarus V2, Pro and V2 Pro, and the Naga Left-Handed.
