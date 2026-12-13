# Built locally with the user's own Rust toolchain (rustup), so cargo is not
# a BuildRequires. Use packaging/rpm/build-rpm.sh to build.
%global debug_package %{nil}

Name:           opensynapse
Version:        0.1.0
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
# OpenSynapse replaces both: it drives the same devices.
Obsoletes:      opentartarus < 1:0
Obsoletes:      opennaga < 1:0

%description
OpenSynapse remaps Razer devices on Linux and sets their DPI, polling rate
and lighting through OpenRazer: the Tartarus V2, Tartarus Pro and Tartarus
V2 Pro keypads, the Naga Left-Handed Edition and Naga V3 Pro mice, and the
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
install -Dm755 target/release/opensynapse-daemon %{buildroot}%{_bindir}/opensynapse-daemon
install -Dm755 target/release/opensynapse-ui %{buildroot}%{_bindir}/opensynapse-ui
install -Dm755 target/release/opensynapse-fix-permissions \
    %{buildroot}%{_libexecdir}/opensynapse-fix-permissions
install -Dm644 packaging/udev/70-opensynapse.rules \
    %{buildroot}%{_udevrulesdir}/70-opensynapse.rules
install -Dm644 packaging/polkit/com.opensynapse.fix-permissions.policy \
    %{buildroot}%{_datadir}/polkit-1/actions/com.opensynapse.fix-permissions.policy
install -Dm644 packaging/desktop/opensynapse.desktop \
    %{buildroot}%{_datadir}/applications/opensynapse.desktop
install -Dm644 packaging/autostart/opensynapse-daemon.desktop \
    %{buildroot}%{_sysconfdir}/xdg/autostart/opensynapse-daemon.desktop
install -Dm644 packaging/systemd/opensynapse-daemon.service \
    %{buildroot}%{_userunitdir}/opensynapse-daemon.service
install -Dm644 packaging/icons/opensynapse.svg \
    %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/opensynapse.svg

%post
getent group opensynapse >/dev/null || groupadd --system opensynapse
udevadm control --reload-rules >/dev/null 2>&1 || :
udevadm trigger --subsystem-match=input --subsystem-match=hidraw --subsystem-match=misc >/dev/null 2>&1 || :

%postun
udevadm control --reload-rules >/dev/null 2>&1 || :

%files
%license LICENSE
%doc README.md docs/adding-a-device.md
%{_bindir}/opensynapse-daemon
%{_bindir}/opensynapse-ui
%{_libexecdir}/opensynapse-fix-permissions
%{_udevrulesdir}/70-opensynapse.rules
%{_datadir}/polkit-1/actions/com.opensynapse.fix-permissions.policy
%{_datadir}/applications/opensynapse.desktop
%config(noreplace) %{_sysconfdir}/xdg/autostart/opensynapse-daemon.desktop
%{_userunitdir}/opensynapse-daemon.service
%{_datadir}/icons/hicolor/scalable/apps/opensynapse.svg

%changelog
* Thu Dec 03 2026 platypus - 0.1.0-1
- First package: Tartarus V2, Pro and V2 Pro, and the Naga Left-Handed.
