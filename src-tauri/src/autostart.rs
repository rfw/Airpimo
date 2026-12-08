//! Per-user desktop login registration. Independent of receiver auto_start.
//! No elevation, shell interpolation, or new background service.
use std::io;

fn optional<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

#[cfg(windows)]
mod platform {
    use super::{io, optional};
    use std::{env, ffi::OsString};
    use winreg::{enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE}, RegKey, RegValue};

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    // Matches Tauri's NSIS PRODUCTNAME and its uninstall cleanup.
    const NAME: &str = "Airpimo";
    pub type Registration = RegValue;

    pub fn read() -> io::Result<Option<Registration>> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        match optional(hkcu.open_subkey_with_flags(RUN_KEY, KEY_QUERY_VALUE))? {
            Some(key) => optional(key.get_raw_value(NAME)),
            None => Ok(None),
        }
    }

    pub fn restore(previous: Option<&Registration>) -> io::Result<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Some(value) = previous {
            let (key, _) = hkcu.create_subkey(RUN_KEY)?;
            key.set_raw_value(NAME, value)
        } else {
            if let Some(key) = optional(hkcu.open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE))? {
                optional(key.delete_value(NAME))?;
            }
            Ok(())
        }
    }

    pub fn enable() -> io::Result<()> {
        let exe = env::current_exe()?;
        // Quoting preserves spaces and non-ASCII Windows paths. Only the main
        // executable is registered, never the UxPlay sidecar.
        let mut command = OsString::from("\"");
        command.push(exe.as_os_str());
        command.push("\"");
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = hkcu.create_subkey(RUN_KEY)?;
        key.set_value(NAME, &command)
    }
}

#[cfg(any(target_os = "macos", test))]
fn launch_agent_xml(executable: &std::path::Path) -> io::Result<String> {
    use std::path::Path;
    // Launch the .app through LaunchServices for normal Dock/window behavior.
    // An unbundled development executable can also be registered explicitly.
    let bundle = executable.parent()
        .filter(|p| p.file_name().is_some_and(|n| n == "MacOS"))
        .and_then(Path::parent)
        .filter(|p| p.file_name().is_some_and(|n| n == "Contents"))
        .and_then(Path::parent)
        .filter(|p| p.extension().is_some_and(|e| e == "app"));
    let args: Vec<&Path> = match bundle {
        Some(path) => vec![Path::new("/usr/bin/open"), Path::new("-a"), path],
        None => vec![executable],
    };
    let mut strings = String::new();
    for arg in args {
        let value = arg.to_str().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Invalid UTF-8 executable path"))?;
        if value.chars().any(|c| c.is_control()) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Control character in executable path"));
        }
        let escaped = value.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        strings.push_str(&format!("    <string>{escaped}</string>\n"));
    }
    Ok(format!(concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n",
        "<plist version=\"1.0\"><dict>\n",
        "  <key>Label</key><string>com.airpimo.desktop.autostart</string>\n",
        "  <key>ProgramArguments</key><array>\n{}  </array>\n",
        "  <key>RunAtLoad</key><true/>\n",
        "  <key>LimitLoadToSessionType</key><string>Aqua</string>\n",
        "</dict></plist>\n"
    ), strings))
}

#[cfg(target_os = "macos")]
mod platform {
    use super::{io, optional, launch_agent_xml};
    use std::{env, fs, io::Write, path::PathBuf};
    pub type Registration = Vec<u8>;

    fn path() -> io::Result<PathBuf> {
        let home = env::var_os("HOME").filter(|v| !v.is_empty())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is unavailable"))?;
        Ok(PathBuf::from(home).join("Library/LaunchAgents/com.airpimo.desktop.autostart.plist"))
    }
    pub fn read() -> io::Result<Option<Registration>> { optional(fs::read(path()?)) }
    pub fn restore(previous: Option<&Registration>) -> io::Result<()> {
        let path = path()?;
        let Some(bytes) = previous else { return optional(fs::remove_file(path)).map(|_| ()); };
        let dir = path.parent().unwrap();
        fs::create_dir_all(dir)?;
        let temp = dir.join(format!(".com.airpimo.desktop.autostart.{}.tmp", std::process::id()));
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
        let result = file.write_all(bytes).and_then(|_| file.sync_all());
        drop(file);
        let result = result.and_then(|_| fs::rename(&temp, &path));
        if result.is_err() { let _ = fs::remove_file(temp); }
        result
    }
    pub fn enable() -> io::Result<()> {
        let xml = launch_agent_xml(&env::current_exe()?)?;
        restore(Some(&xml.into_bytes()))
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod platform {
    use super::io;
    pub type Registration = ();
    pub fn read() -> io::Result<Option<Registration>> { Ok(None) }
    pub fn restore(_: Option<&Registration>) -> io::Result<()> { Ok(()) }
    pub fn enable() -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "Windows/macOS only"))
    }
}

// The OS registration is authoritative, not the cached settings.json field.
pub fn is_enabled() -> io::Result<bool> { platform::read().map(|value| value.is_some()) }

// Keep a snapshot of the actual OS entry so a settings write failure can undo
// the change, even if the entry previously referred to another installation.
pub struct Previous(Option<platform::Registration>);
impl Previous {
    pub fn restore(self) -> io::Result<()> { platform::restore(self.0.as_ref()) }
}
pub fn change(enabled: bool) -> io::Result<Previous> {
    let previous = platform::read()?;
    if enabled { platform::enable()?; }
    else { platform::restore(None)?; }
    Ok(Previous(previous))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    #[test]
    fn missing_entry_is_disabled_but_access_errors_are_not_hidden() {
        assert_eq!(optional::<()>(Err(io::ErrorKind::NotFound.into())).unwrap(), None);
        assert!(optional::<()>(Err(io::ErrorKind::PermissionDenied.into())).is_err());
    }
    #[test]
    fn mac_agent_uses_bundle_path_and_xml_escapes_it() {
        let xml = launch_agent_xml(Path::new("/Applications/Air & Play.app/Contents/MacOS/airpimo")).unwrap();
        assert!(xml.contains("<string>/usr/bin/open</string>"));
        assert!(xml.contains("<string>-a</string>"));
        assert!(xml.contains("<string>/Applications/Air &amp; Play.app</string>"));
        assert!(xml.contains("<key>RunAtLoad</key><true/>"));
        assert!(!xml.contains("KeepAlive"));
    }
    #[test]
    fn mac_dev_agent_runs_the_actual_executable_without_shell() {
        let xml = launch_agent_xml(Path::new("/tmp/build dir/airpimo")).unwrap();
        assert!(xml.contains("<string>/tmp/build dir/airpimo</string>"));
        assert!(!xml.contains("/usr/bin/open"));
    }
}
