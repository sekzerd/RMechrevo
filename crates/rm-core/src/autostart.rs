//! Launch at login through the user's own `Run` key.
//!
//! nsh's own launch-at-login is a platform service that only an installed bundle
//! gets; this app also runs as one portable exe, so it writes its own path into
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` instead. The entry
//! carries [`TRAY_SWITCH`], so a login start lands in the tray instead of
//! popping the window on top of whatever the user is doing.

use rm_types::{Failure, Result};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};

/// Where Windows runs the login items from.
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// The value's name, which is also how the app's own entry is recognised.
const VALUE: &str = "RMechrevo";

/// The switch an autostart carries: start hidden, with the tray icon only.
pub const TRAY_SWITCH: &str = "--tray";

/// Splits a `Run` command line into the executable and whether the switch is
/// in it: `"C:\path\RMechrevo.exe" --tray`.
fn parse(command: &str) -> (String, bool) {
    let command = command.trim();
    let (path, rest) = if let Some(stripped) = command.strip_prefix('"') {
        match stripped.split_once('"') {
            Some((path, rest)) => (path.to_owned(), rest),
            None => (stripped.to_owned(), ""),
        }
    } else {
        match command.split_once(' ') {
            Some((path, rest)) => (path.to_owned(), rest),
            None => (command.to_owned(), ""),
        }
    };
    let tray = rest.split_whitespace().any(|arg| arg == TRAY_SWITCH);
    (path, tray)
}

/// The value `Run` holds for this app, if any.
fn stored() -> Option<String> {
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(RUN_KEY, KEY_READ)
        .ok()?;
    key.get_value::<String, _>(VALUE).ok()
}

/// Whether the login item is there, pointed at a copy of this app.
pub fn enabled() -> bool {
    let Some(value) = stored() else {
        return false;
    };
    let (path, _) = parse(&value);
    match std::env::current_exe() {
        // Another copy's entry is not this app's: leave it alone and say off.
        Ok(current) => same_file(&path, &current),
        Err(_) => true,
    }
}

fn same_file(a: &str, b: &std::path::Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a.eq_ignore_ascii_case(&b.to_string_lossy()),
    }
}

/// Adds this executable to `Run`, switch included, and reads it back.
pub fn enable() -> Result<()> {
    let exe = std::env::current_exe().map_err(|error| {
        Failure::with_args(
            "Reading this app's path failed: %{0}",
            vec![error.to_string()],
        )
    })?;
    let command = format!("\"{}\" {TRAY_SWITCH}", exe.display());
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(RUN_KEY, KEY_WRITE)
        .map_err(|error| {
            Failure::with_args("Opening the Run key failed: %{0}", vec![error.to_string()])
        })?;
    key.set_value(VALUE, &command).map_err(|error| {
        Failure::with_args("Writing the Run key failed: %{0}", vec![error.to_string()])
    })?;
    if stored().as_deref() == Some(command.as_str()) {
        Ok(())
    } else {
        Err(Failure::new("The Run key did not keep the entry"))
    }
}

/// Takes the entry out again; missing is as good as removed.
pub fn disable() -> Result<()> {
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN_KEY, KEY_WRITE);
    let Ok(key) = key else {
        return Ok(());
    };
    match key.delete_value(VALUE) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(Failure::with_args(
            "Removing the Run entry failed: %{0}",
            vec![error.to_string()],
        )),
    }
}

/// Whether this process came from the login item (it carries the switch).
pub fn started_in_tray() -> bool {
    std::env::args().any(|arg| arg == TRAY_SWITCH)
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn a_run_command_names_the_exe_and_its_switch() {
        let (path, tray) = parse(r#""C:\Program Files\RMechrevo\RMechrevo.exe" --tray"#);
        assert_eq!(path, r"C:\Program Files\RMechrevo\RMechrevo.exe");
        assert!(tray);
        // A bare path, and one without the switch, both parse.
        let (path, tray) = parse(r"C:\RMechrevo.exe");
        assert_eq!(path, r"C:\RMechrevo.exe");
        assert!(!tray);
        let (path, tray) = parse(r#""C:\RMechrevo.exe" --other"#);
        assert_eq!(path, r"C:\RMechrevo.exe");
        assert!(!tray);
    }
}
