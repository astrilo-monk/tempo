//! Desktop notifications ("toasts"). Nothing extra to install: on Windows a
//! short PowerShell script raises the toast, on Linux `notify-send` does.
//! Failure is silent on purpose, since the sound, the in-app banner and the
//! flashing taskbar button still tell you something finished.

/// PowerShell that shows one toast. The text comes in through environment
/// variables, never spliced into the script, so a task name can't break it.
/// It registers a "Tempo" app name once so the toast says Tempo, not PowerShell.
#[cfg_attr(not(windows), allow(dead_code))]
pub const TOAST_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$id = 'Tempo.Desktop'
$key = "HKCU:\Software\Classes\AppUserModelId\$id"
if (-not (Test-Path $key)) {
    New-Item -Path $key -Force | Out-Null
    New-ItemProperty -Path $key -Name DisplayName -Value 'Tempo' -PropertyType String -Force | Out-Null
}
[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null
[Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null
$title = [System.Security.SecurityElement]::Escape($env:TEMPO_TITLE)
$body = [System.Security.SecurityElement]::Escape($env:TEMPO_BODY)
$xml = New-Object Windows.Data.Xml.Dom.XmlDocument
$xml.LoadXml("<toast><visual><binding template='ToastGeneric'><text>$title</text><text>$body</text></binding></visual></toast>")
$toast = New-Object Windows.UI.Notifications.ToastNotification $xml
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($id).Show($toast)
"#;

/// Arguments for `notify-send`. A leading "--" stops a task name that starts
/// with a dash from being read as an option.
pub fn notify_send_args(title: &str, body: &str) -> Vec<String> {
    vec![
        "--app-name=Tempo".into(),
        "--".into(),
        crate::glance::clip(title, 80),
        crate::glance::clip(body, 300),
    ]
}

/// Shows a notification without blocking the app.
pub fn show(title: &str, body: &str) {
    let (title, body) = (title.to_string(), body.to_string());
    std::thread::spawn(move || send(&title, &body));
}

#[cfg(windows)]
fn send(title: &str, body: &str) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let _ = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", TOAST_SCRIPT])
        .env("TEMPO_TITLE", crate::glance::clip(title, 80))
        .env("TEMPO_BODY", crate::glance::clip(body, 300))
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

#[cfg(not(windows))]
fn send(title: &str, body: &str) {
    let _ = std::process::Command::new("notify-send")
        .args(notify_send_args(title, body))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_never_goes_into_the_script() {
        // The script reads title and body from the environment only.
        assert!(TOAST_SCRIPT.contains("$env:TEMPO_TITLE"));
        assert!(TOAST_SCRIPT.contains("$env:TEMPO_BODY"));
        assert!(TOAST_SCRIPT.contains("SecurityElement]::Escape"));
    }

    #[test]
    fn notify_send_gets_safe_arguments() {
        let a = notify_send_args("Tempo", "--urgency=critical");
        assert_eq!(a[1], "--");
        assert_eq!(a[3], "--urgency=critical");
    }

    #[test]
    fn long_text_is_clipped() {
        let a = notify_send_args(&"t".repeat(500), &"b".repeat(900));
        assert!(a[2].chars().count() <= 80 && a[3].chars().count() <= 300);
    }
}
