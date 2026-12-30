//! Notifications about a reading past its limit.

use rune::{AppHandle, Tx};
use rune_notify::{Identity, Notification, Permission};
use sysbeat_core::{Gauged, Reading};

use crate::popup::Popup;
use crate::saved::choice::gauge_key;

/// Windows shows no notification of an app it doesn't know.
pub fn register(app_id: &str) {
    if let Err(error) = rune_notify::register(&Identity::new(app_id, "Sysbeat")) {
        eprintln!("sysbeat: notifications: {error}");
    }
}

pub fn post((module, slot): Gauged, reading: &Reading) {
    let Some((title, body)) = message((module, slot), reading) else {
        return;
    };
    // The key makes a later alert of the same gauge replace this one.
    let key = gauge_key(module, slot);
    if !rune_notify::post(&Notification::new(key, title).body(body)) {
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

/// Of the reading as the gauge has it.
fn message((module, slot): Gauged, reading: &Reading) -> Option<(String, String)> {
    let alert = module.alert.as_ref()?;
    let percent = format!("{:.0}%", module.percent(reading)?);
    // One of several limits is named, unless the plugin reported none and this is its overall level.
    let title = match module.bars.get(slot).filter(|_| !reading.bars.is_empty()) {
        Some(_) => format!("{} is high", module.gauge_name(slot)),
        None => alert.title.to_owned(),
    };
    Some((title, alert.text.replace("{}", &percent)))
}

#[cfg(test)]
mod tests {
    use sysbeat_core::{Alert, BarInfo, Info, Module};

    use super::*;

    fn at(percent: f32) -> Reading {
        Reading::percent(Some(percent))
    }

    #[test]
    fn a_message_says_what_is_wrong() {
        let (title, body) = message((Module::CPU, 0), &at(93.4)).unwrap();
        assert_eq!(
            (title.as_str(), body.as_str()),
            ("CPU usage is high", "At 93%.")
        );
        assert_eq!(
            message((Module::BATTERY, 0), &at(9.0)).unwrap().1,
            "9% left."
        );
    }

    #[test]
    fn an_alert_names_the_limit() {
        static PLUGIN: Info = Info {
            name: "Claude",
            bars: &[BarInfo::new("session", "Session")],
            alert: Some(Alert {
                limits: &[80],
                below: false,
                title: "Claude is high",
                text: "At {}.",
            }),
            ..Info::PERCENT
        };
        let title = |bars| {
            let reading = Reading { bars, ..at(85.0) };
            message((Module::new(&PLUGIN), 0), &reading).unwrap().0
        };
        assert_eq!(title(vec![Some(85.0)]), "Claude Session is high");
        assert_eq!(title(Vec::new()), "Claude is high");
    }

    #[test]
    fn only_a_missing_permission_leaves_a_note() {
        assert_eq!(obstacle(Permission::Allowed), None);
        assert!(obstacle(Permission::Denied).is_some());
    }
}
