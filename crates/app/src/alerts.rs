//! Notifications about a reading past its limit.

use rune::{AppHandle, Tx};
use rune_notify::{Identity, Notification, Permission};
use sysbeat_core::Module;

use crate::popup::Popup;

/// Windows shows no notification of an app it doesn't know.
pub fn register(app_id: &str) {
    if let Err(error) = rune_notify::register(&Identity::new(app_id, "Sysbeat")) {
        eprintln!("sysbeat: notifications: {error}");
    }
}

pub fn post(module: Module, percent: f32) {
    let Some((title, body)) = message(module, percent) else {
        return;
    };
    // The key makes a later alert of the same module replace this one.
    if !rune_notify::post(&Notification::new(module.key, title).body(body)) {
        eprintln!("sysbeat: the system refused a notification");
    }
}

/// Asks for permission when an alert is turned on, and says so in the popup if there is none.
pub fn ask(handle: &AppHandle<Popup>) {
    let handle = handle.clone();
    rune_notify::request_permission(move |permission| {
        handle.update(move |popup: &mut Popup, _: &mut Tx| {
            popup.alert_note = obstacle(permission).map(str::to_owned);
        });
    });
}

fn obstacle(permission: Permission) -> Option<&'static str> {
    match permission {
        Permission::Denied if cfg!(windows) => {
            Some("Turn on notifications for Sysbeat in Windows Settings.")
        }
        Permission::Denied => Some("Allow notifications for Sysbeat in System Settings."),
        Permission::Unavailable if cfg!(target_os = "macos") => {
            Some("Alerts only work when Sysbeat runs from its app bundle.")
        }
        Permission::Unavailable => Some("This system can't show notifications."),
        _ => None,
    }
}

fn message(module: Module, percent: f32) -> Option<(String, String)> {
    let alert = module.alert.as_ref()?;
    let percent = format!("{percent:.0}%");
    Some((alert.title.to_owned(), alert.text.replace("{}", &percent)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_says_what_is_wrong() {
        let (title, body) = message(Module::CPU, 93.4).unwrap();
        assert_eq!(
            (title.as_str(), body.as_str()),
            ("CPU usage is high", "At 93%.")
        );
        assert_eq!(message(Module::BATTERY, 9.0).unwrap().1, "9% left.");
    }

    #[test]
    fn only_a_missing_permission_leaves_a_note() {
        assert_eq!(obstacle(Permission::Allowed), None);
        assert!(obstacle(Permission::Denied).is_some());
    }
}
