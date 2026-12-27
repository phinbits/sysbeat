//! Launch at login. The system calls can block, so they run off the UI thread.

use rune::{AppHandle, LoginItemStatus, Tx, login_item};

use crate::popup::Popup;

/// The switch, and what stands in its way.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Login {
    pub on: bool,
    pub note: Option<String>,
    /// Counts requests, so that a late answer to an earlier one is dropped.
    request: u64,
}

impl Login {
    fn describe(status: LoginItemStatus) -> (bool, Option<&'static str>) {
        match status {
            LoginItemStatus::Enabled => (true, None),
            LoginItemStatus::Disabled | LoginItemStatus::NotFound => (false, None),
            LoginItemStatus::RequiresApproval if cfg!(windows) => (
                false,
                Some("Turned off in Task Manager. Turn it on under Startup apps there."),
            ),
            LoginItemStatus::RequiresApproval => (
                false,
                Some("Allow Sysbeat in System Settings, under Login Items."),
            ),
            LoginItemStatus::Unsupported => (false, Some("Needs macOS 13 or later.")),
        }
    }
}

/// Reads the switch from the system, which the user can change behind the app's back.
pub fn refresh(login: &mut Login, handle: &AppHandle<Popup>) {
    request(login, handle, || Ok(rune::login_item_status()));
}

pub fn set(login: &mut Login, handle: &AppHandle<Popup>, on: bool) {
    let asked = request(login, handle, move || rune::set_login_item(on));
    login.on = if asked { on } else { !on };
}

/// Returns whether the system is being asked.
fn request(
    login: &mut Login,
    handle: &AppHandle<Popup>,
    call: impl FnOnce() -> Result<LoginItemStatus, login_item::LoginItemError> + Send + 'static,
) -> bool {
    login.request += 1;
    let (request, handle) = (login.request, handle.clone());
    let spawned = std::thread::Builder::new()
        .name("login item".into())
        .spawn(move || {
            let answer = call();
            handle.update(move |popup: &mut Popup, _: &mut Tx| {
                if popup.login.request == request {
                    popup.login.land(answer);
                }
            });
        });
    if let Err(error) = spawned {
        login.note = Some(format!("Couldn't ask the system: {error}"));
        return false;
    }
    true
}

impl Login {
    fn land(&mut self, answer: Result<LoginItemStatus, login_item::LoginItemError>) {
        match answer {
            Ok(status) => {
                let (on, note) = Self::describe(status);
                self.on = on;
                self.note = note.map(str::to_owned);
            }
            Err(error) => {
                // Only a change can fail, and then nothing did.
                self.on = !self.on;
                self.note = Some(format!("Couldn't change this: {error}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_turns_the_switch_back_off_and_says_why() {
        let mut login = Login {
            on: true,
            ..Login::default()
        };
        login.land(Ok(LoginItemStatus::RequiresApproval));
        assert!(!login.on && login.note.is_some());
        login.land(Ok(LoginItemStatus::Enabled));
        assert!(login.on && login.note.is_none());
    }
}
