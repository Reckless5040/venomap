//! Starting Venomap at login, through the desktop's autostart entries
//! (the XDG Autostart spec, which GNOME, KDE and the rest follow).
//!
//! The package installs a system-wide entry in /etc/xdg/autostart. A user's
//! own entry of the same name in ~/.config/autostart takes its place, so one
//! user can turn starting at login off, or on where the package left none.

use std::io;
use std::path::{Path, PathBuf};

/// The entry's file name, the same as the package's, so the user's copy
/// overrides it.
pub const ENTRY_NAME: &str = "venomap-daemon.desktop";

/// The user's own entry, under their config directory.
pub fn user_entry(config_home: &Path) -> PathBuf {
    config_home.join("autostart").join(ENTRY_NAME)
}

/// The system-wide entries, in the order the desktop looks at them.
pub fn system_entries(config_dirs: Option<&str>) -> Vec<PathBuf> {
    config_dirs
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or("/etc/xdg")
        .split(':')
        .filter(|dir| !dir.is_empty())
        .map(|dir| Path::new(dir).join("autostart").join(ENTRY_NAME))
        .collect()
}

/// Whether an entry, as written, starts the program: not when it is hidden
/// or GNOME's own switch for it is off.
pub fn entry_enabled(contents: &str) -> bool {
    let mut in_entry = false;
    for line in contents.lines().map(str::trim) {
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "Hidden" if value == "true" => return false,
            "X-GNOME-Autostart-enabled" if value == "false" => return false,
            _ => {}
        }
    }
    true
}

/// Whether Venomap starts at login: the user's own entry if they have
/// one, otherwise the first system-wide entry there is.
pub fn is_enabled(user: &Path, system: &[PathBuf]) -> bool {
    if let Ok(contents) = std::fs::read_to_string(user) {
        return entry_enabled(&contents);
    }
    system
        .iter()
        .find_map(|path| std::fs::read_to_string(path).ok())
        .is_some_and(|contents| entry_enabled(&contents))
}

/// The user's entry, turned on or off. It is a whole entry either way, so
/// it also works where the package installed none.
pub fn entry_text(enabled: bool) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Venomap\n\
         Exec=venomap-daemon\n\
         NoDisplay=true\n\
         Hidden={}\n\
         X-GNOME-Autostart-enabled={enabled}\n",
        !enabled
    )
}

/// Turns starting at login on or off for this user.
pub fn set_enabled(user: &Path, enabled: bool) -> io::Result<()> {
    if let Some(dir) = user.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(user, entry_text(enabled))
}

/// The user's config directory: `$XDG_CONFIG_HOME`, else `~/.config`.
pub fn config_home() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| directories::BaseDirs::new().map(|base| base.config_dir().to_path_buf()))
}

/// Whether Venomap starts at login for the user running it.
pub fn current() -> bool {
    let Some(config) = config_home() else {
        return false;
    };
    let config_dirs = std::env::var("XDG_CONFIG_DIRS").ok();
    is_enabled(
        &user_entry(&config),
        &system_entries(config_dirs.as_deref()),
    )
}

/// Turns starting at login on or off for the user running it.
pub fn set_current(enabled: bool) -> io::Result<()> {
    let config = config_home()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no home directory"))?;
    set_enabled(&user_entry(&config), enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("venomap-autostart-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_package_entry_and_hidden_or_switched_off_entries_read_right() {
        let package = "[Desktop Entry]\nType=Application\nName=Venomap\n\
                       Exec=venomap-daemon\nX-GNOME-Autostart-enabled=true\nNoDisplay=true\n";
        assert!(entry_enabled(package));
        assert!(!entry_enabled("[Desktop Entry]\nHidden=true\n"));
        assert!(!entry_enabled(
            "[Desktop Entry]\nX-GNOME-Autostart-enabled=false\n"
        ));
        assert!(
            entry_enabled("[Desktop Action x]\nHidden=true\n[Desktop Entry]\nName=a\n"),
            "only the main group counts"
        );
        assert!(entry_enabled(&entry_text(true)));
        assert!(!entry_enabled(&entry_text(false)));
    }

    #[test]
    fn the_user_entry_overrides_the_package_one_both_ways() {
        let dir = scratch("override");
        let system = dir.join("etc/autostart").join(ENTRY_NAME);
        std::fs::create_dir_all(system.parent().unwrap()).unwrap();
        std::fs::write(&system, entry_text(true)).unwrap();
        let user = user_entry(&dir.join("config"));
        let systems = vec![system.clone()];

        assert!(is_enabled(&user, &systems), "on as packaged");
        set_enabled(&user, false).unwrap();
        assert!(!is_enabled(&user, &systems), "the user turned it off");
        set_enabled(&user, true).unwrap();
        assert!(is_enabled(&user, &systems));

        std::fs::remove_file(&system).unwrap();
        std::fs::remove_file(&user).unwrap();
        assert!(!is_enabled(&user, &systems), "nothing installed: off");
        set_enabled(&user, true).unwrap();
        assert!(
            is_enabled(&user, &systems),
            "the user's own entry starts it"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn system_entries_follow_xdg_config_dirs() {
        assert_eq!(
            system_entries(None),
            vec![PathBuf::from("/etc/xdg/autostart").join(ENTRY_NAME)]
        );
        assert_eq!(
            system_entries(Some("/a:/b")),
            vec![
                PathBuf::from("/a/autostart").join(ENTRY_NAME),
                PathBuf::from("/b/autostart").join(ENTRY_NAME),
            ]
        );
    }
}
