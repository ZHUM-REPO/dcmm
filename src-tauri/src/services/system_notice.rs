//! Notifications of the system: those of Windows, or of a Linux desktop. What
//! is worth one is the window's part (`src/lib/telling.ts`).

use crate::services::links::focus_main_window;
use dcmm_core::AppPaths;
use std::path::PathBuf;
use tauri::AppHandle;

const ICON: &[u8] = include_bytes!("../../icons/128x128.png");
/// The name above the notification.
const NAME: &str = "DCMM";

/// The program's picture as a file, which is what the system wants.
fn icon(paths: &AppPaths) -> Option<PathBuf> {
    let file = paths.store_dir().join("notification.png");
    let there = std::fs::metadata(&file).is_ok_and(|m| m.len() == ICON.len() as u64);
    if !there {
        std::fs::write(&file, ICON).inspect_err(|e| log::warn!("notifications: {} could not be written: {e}", file.display())).ok()?;
    }
    Some(file)
}

/// Shows a notification; a click on it brings DCMM to the front. `true`: with
/// "Do not disturb" on, Windows only lists it in its notification center. An
/// error says why the player will not see it. Blocks for a moment.
pub fn show(app: &AppHandle, paths: &AppPaths, title: &str, body: &str) -> Result<bool, String> {
    let icon = icon(paths);
    let clicked = {
        let app = app.clone();
        move || {
            log::info!("notifications: one was clicked");
            focus_main_window(&app);
        }
    };
    system::show(&app.config().identifier, icon.as_deref(), title, body, clicked)
}

/// Takes what the system knows about DCMM's notifications away.
pub fn forget(app: &AppHandle) {
    system::forget(&app.config().identifier);
}

#[cfg(windows)]
mod system {
    use super::NAME;
    use std::path::Path;
    use std::sync::Mutex;
    use windows::core::HSTRING;
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::Foundation::TypedEventHandler;
    use windows::UI::Notifications::{NotificationSetting, ToastDismissalReason, ToastDismissedEventArgs, ToastFailedEventArgs, ToastNotification, ToastNotificationManager, ToastNotificationMode};
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};

    /// A click is only told while the notification is held on to.
    static SHOWN: Mutex<Vec<ToastNotification>> = Mutex::new(Vec::new());
    const HELD: usize = 8;

    fn key(id: &str) -> String {
        format!("Software\\Classes\\AppUserModelId\\{id}")
    }

    /// Windows shows notifications of a program it knows by an id: with this
    /// name and picture.
    fn introduce(id: &str, icon: Option<&Path>) -> std::io::Result<()> {
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(key(id))?;
        key.set_value("DisplayName", &NAME)?;
        if let Some(icon) = icon {
            key.set_value("IconUri", &icon.as_os_str())?;
        }
        Ok(())
    }

    pub fn show(id: &str, icon: Option<&Path>, title: &str, body: &str, clicked: impl Fn() + Send + 'static) -> Result<bool, String> {
        introduce(id, icon).map_err(|e| format!("Windows could not be told about DCMM ({e})"))?;
        raise(id, title, body, clicked).unwrap_or_else(|e| Err(format!("Windows did not take the notification ({})", e.message())))
    }

    /// "Do not disturb" of Windows 11, which also comes on by itself during a
    /// game. Windows 10 does not tell.
    fn is_quiet() -> bool {
        ToastNotificationManager::GetDefault().and_then(|all| all.NotificationMode()).is_ok_and(|mode| mode != ToastNotificationMode::Unrestricted)
    }

    fn raise(id: &str, title: &str, body: &str, clicked: impl Fn() + Send + 'static) -> windows::core::Result<Result<bool, String>> {
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(id))?;
        // Before the first one Windows has nothing to say about the program.
        match notifier.Setting() {
            Ok(NotificationSetting::DisabledForApplication) => return Ok(Err("Windows has notifications of DCMM switched off (Windows Settings > System > Notifications)".into())),
            Ok(NotificationSetting::DisabledForUser) => return Ok(Err("Windows has all notifications switched off (Windows Settings > System > Notifications)".into())),
            Ok(NotificationSetting::DisabledByGroupPolicy) => return Ok(Err("A rule of this PC's administrator has notifications switched off".into())),
            _ => {}
        }
        let document = XmlDocument::new()?;
        document.LoadXml(&HSTRING::from(super::toast_xml(title, body)))?;
        let toast = ToastNotification::CreateToastNotification(&document)?;
        toast.Activated(&TypedEventHandler::new(move |_, _| {
            clicked();
            Ok(())
        }))?;
        // Windows shows it or not without a word; what it did is in the log.
        toast.Dismissed(&TypedEventHandler::<ToastNotification, ToastDismissedEventArgs>::new(|_, args| {
            let how = match args.as_ref().map(|args| args.Reason()) {
                Some(Ok(ToastDismissalReason::TimedOut)) => "was seen for its time",
                Some(Ok(ToastDismissalReason::UserCanceled)) => "was closed by the player",
                Some(Ok(ToastDismissalReason::ApplicationHidden)) => "was taken back",
                _ => "is gone",
            };
            log::info!("notifications: one {how}");
            Ok(())
        }))?;
        toast.Failed(&TypedEventHandler::<ToastNotification, ToastFailedEventArgs>::new(|_, args| {
            log::warn!("notifications: Windows did not show one: {:?}", args.as_ref().map(|args| args.ErrorCode()));
            Ok(())
        }))?;
        let quiet = is_quiet();
        notifier.Show(&toast)?;
        log::info!("notifications: Windows has it{}", if quiet { ", but \"Do not disturb\" is on: it only goes to the notification center" } else { "" });
        if let Ok(mut shown) = SHOWN.lock() {
            shown.push(toast);
            let over = shown.len().saturating_sub(HELD);
            shown.drain(..over);
        }
        Ok(Ok(quiet))
    }

    pub fn forget(id: &str) {
        match RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(key(id)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => log::warn!("notifications: Windows could not be told to forget DCMM: {e}"),
            _ => {}
        }
    }
}

#[cfg(target_os = "linux")]
mod system {
    use super::NAME;
    use std::collections::HashMap;
    use std::path::Path;
    use zbus::{blocking::Connection, zvariant::Value};

    /// The desktop's notifications (`org.freedesktop.Notifications`). A click
    /// is not followed: not every desktop tells of one.
    pub fn show(id: &str, icon: Option<&Path>, title: &str, body: &str, _clicked: impl Fn() + Send + 'static) -> Result<bool, String> {
        let (place, path) = ("org.freedesktop.Notifications", "/org/freedesktop/Notifications");
        let icon = icon.map(|i| i.display().to_string()).unwrap_or_default();
        let hints = HashMap::from([("desktop-entry", Value::from(id))]);
        // Its body may have simple markup.
        let body = super::escaped(body);
        Connection::session()
            .and_then(|bus| bus.call_method(Some(place), path, Some(place), "Notify", &(NAME, 0u32, icon.as_str(), title, body.as_str(), Vec::<&str>::new(), hints, -1i32)))
            .map(|_| false)
            .map_err(|e| format!("this desktop did not take the notification ({e})"))
    }

    pub fn forget(_id: &str) {}
}

#[cfg(not(any(windows, target_os = "linux")))]
mod system {
    use std::path::Path;

    pub fn show(_id: &str, _icon: Option<&Path>, _title: &str, _body: &str, _clicked: impl Fn() + Send + 'static) -> Result<bool, String> {
        Err("notifications are not there on this system".into())
    }

    pub fn forget(_id: &str) {}
}

/// Text for a document of tags.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\n' => out.push('\n'),
            // Others are not allowed there at all.
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// A notification as Windows wants it.
#[cfg(any(windows, test))]
fn toast_xml(title: &str, body: &str) -> String {
    let line = |text: &str| if text.is_empty() { String::new() } else { format!("<text>{}</text>", escaped(text)) };
    format!("<toast><visual><binding template=\"ToastGeneric\">{}{}</binding></visual></toast>", line(title), line(body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_mod_is_called_cannot_break_the_notification() {
        let xml = toast_xml("Installed \"<b>Skins & 'more'</b>\"", "one\ntwo\u{7}");
        assert_eq!(
            xml,
            "<toast><visual><binding template=\"ToastGeneric\"><text>Installed &quot;&lt;b&gt;Skins &amp; &apos;more&apos;&lt;/b&gt;&quot;</text><text>one\ntwo </text></binding></visual></toast>"
        );
        assert!(!toast_xml("Only this", "").contains("<text></text>"));
    }
}
