//! "Launch Tempo when I sign in". Opt-in and easy to undo. The truth lives in
//! the operating system (Windows' per-user Run key, or an autostart file on
//! Linux), so the checkbox always shows what is really set, even if you
//! changed it elsewhere, such as Task Manager's Startup tab.

use std::path::Path;

/// Name of the Run-key value and of the Linux autostart file.
#[cfg_attr(not(windows), allow(dead_code))]
const NAME: &str = "Tempo";

/// The command that starts Tempo at sign-in.
pub fn command_line(exe: &Path, hidden: bool) -> String {
    let mut s = format!("\"{}\"", exe.display());
    if hidden {
        s.push_str(" --background");
    }
    s
}

/// A Linux autostart entry.
pub fn desktop_entry(exe: &Path, hidden: bool) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Tempo\nComment=Clock, timer, Pomodoro and stopwatch\nExec={}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        command_line(exe, hidden)
    )
}

/// Pulls the value out of `reg query` output, which looks like
/// `    Tempo    REG_SZ    "C:\\x\\tempo.exe" --background`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn parse_reg_query(out: &str) -> Option<String> {
    out.lines().find_map(|line| {
        let line = line.trim();
        let rest = line.strip_prefix(NAME)?.trim_start();
        let rest = rest.strip_prefix("REG_SZ")?;
        Some(rest.trim().to_string())
    })
}

/// Whether the saved command starts with the hidden flag.
pub fn is_hidden_entry(cmd: &str) -> bool {
    cmd.trim_end().ends_with("--background")
}

pub struct State {
    pub enabled: bool,
    pub hidden: bool,
    /// The saved command points at a different copy of Tempo than the one running.
    pub stale: bool,
}

#[cfg(windows)]
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

#[cfg(windows)]
fn reg(args: &[&str]) -> Option<std::process::Output> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("reg.exe")
        .args(args)
        .creation_flags(0x0800_0000) // no console window
        .output()
        .ok()
}

#[cfg(windows)]
pub fn state() -> State {
    let exe = std::env::current_exe().unwrap_or_default();
    let cmd = reg(&["query", RUN_KEY, "/v", NAME])
        .filter(|o| o.status.success())
        .and_then(|o| parse_reg_query(&String::from_utf8_lossy(&o.stdout)));
    match cmd {
        Some(c) => State {
            enabled: true,
            hidden: is_hidden_entry(&c),
            stale: !c.contains(&*exe.to_string_lossy()),
        },
        None => State { enabled: false, hidden: true, stale: false },
    }
}

#[cfg(windows)]
pub fn set(enabled: bool, hidden: bool) -> Result<(), String> {
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let cmd = command_line(&exe, hidden);
        let out = reg(&["add", RUN_KEY, "/v", NAME, "/t", "REG_SZ", "/d", &cmd, "/f"])
            .ok_or("Couldn't run reg.exe.")?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
    } else if state().enabled {
        let out = reg(&["delete", RUN_KEY, "/v", NAME, "/f"]).ok_or("Couldn't run reg.exe.")?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn entry_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("autostart").join("tempo.desktop"))
}

#[cfg(not(windows))]
pub fn state() -> State {
    let exe = std::env::current_exe().unwrap_or_default();
    match entry_path().and_then(|p| std::fs::read_to_string(p).ok()) {
        Some(text) => {
            let exec = text.lines().find_map(|l| l.strip_prefix("Exec=")).unwrap_or("");
            State {
                enabled: true,
                hidden: is_hidden_entry(exec),
                stale: !exec.contains(&*exe.to_string_lossy()),
            }
        }
        None => State { enabled: false, hidden: true, stale: false },
    }
}

#[cfg(not(windows))]
pub fn set(enabled: bool, hidden: bool) -> Result<(), String> {
    let path = entry_path().ok_or("Couldn't find your config folder.")?;
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, desktop_entry(&exe, hidden)).map_err(|e| e.to_string())
    } else {
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line_quotes_paths_with_spaces() {
        let p = Path::new(r"C:\Users\me\OneDrive\Desktop\choding works\tempo.exe");
        assert_eq!(
            command_line(p, true),
            "\"C:\\Users\\me\\OneDrive\\Desktop\\choding works\\tempo.exe\" --background"
        );
        assert!(!command_line(p, false).contains("--background"));
    }

    #[test]
    fn reads_the_value_back_from_reg_query() {
        let out = "\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run\r\n    Tempo    REG_SZ    \"C:\\a b\\tempo.exe\" --background\r\n\r\n";
        let v = parse_reg_query(out).unwrap();
        assert_eq!(v, "\"C:\\a b\\tempo.exe\" --background");
        assert!(is_hidden_entry(&v));
        assert_eq!(parse_reg_query("    Other    REG_SZ    x"), None);
    }

    #[test]
    fn desktop_entry_has_the_exec_line() {
        let e = desktop_entry(Path::new("/opt/tempo"), true);
        assert!(e.contains("Exec=\"/opt/tempo\" --background"));
        assert!(e.starts_with("[Desktop Entry]"));
    }
}
