//! The popup's page that asks before a command of somebody else's may run. It is the only way to turn
//! one on for the first time, and shows all of the command above the button.

use rune::tok::{radius, space, type_};
use rune::{El, TextStyle, Tx, col, el, row, spacer, text};
use sysbeat_core::Module;
use sysbeat_plugins::{Added, Plugin};

use crate::catalog;
use crate::controls::{ROW, button};
use crate::popup::{BODY, Page, Paint, Popup};
use crate::settings_page::{HINT, hint, notes};

impl Popup {
    /// Turns a module on or off, after asking if somebody else's command would run that the user
    /// hasn't allowed as it is now.
    pub fn flip(&mut self, module: Module) {
        let on = self.edited().choice(module).enabled;
        let outside = catalog::is_outside(module);
        if !on && outside {
            // Its files may have changed since the last look.
            self.find_plugins();
            let Some(module) = self.module_like(module) else {
                return;
            };
            if !catalog::is_allowed(&self.profiles.prefs, module) {
                return self.go(Page::Consent(module, self.who()));
            }
            return self.set_enabled(module, true);
        }
        if on && outside {
            self.allow(module);
        }
        self.set_enabled(module, !on);
    }

    /// The user read what `module` runs, and wants it.
    pub fn turn_on(&mut self, module: Module) {
        self.find_plugins();
        // If it changed since it was shown, the page now shows the new one.
        if !matches!(self.page(), Page::Consent(now, _) if now == module) {
            return;
        }
        self.allow(module);
        self.set_enabled(module, true);
        self.back();
    }

    fn set_enabled(&mut self, module: Module, on: bool) {
        self.change(|settings| settings.set(module, |c| c.enabled = on));
    }

    /// If it can't be saved, the save that follows says so.
    fn allow(&mut self, module: Module) {
        if let Err(error) = catalog::allow(&mut self.profiles.prefs, module) {
            eprintln!("sysbeat: allowed plugins: {error}");
        }
    }
}

const LINE: f32 = 16.0;
/// Of what stands beside the labels, all of the same width.
const CODE: TextStyle = TextStyle::new(11.0, 400.0);
const LABEL: f32 = 60.0;
/// How many of these letters fit beside a label.
const LETTERS: usize = 28;
/// Around the lines beside one label.
const GAP: f32 = 6.0;

const WARNING: [&str; 3] = [
    if cfg!(windows) {
        "It can do anything you can on this PC, like"
    } else {
        "It can do anything you can on this Mac, like"
    },
    "reading your files and using your logins.",
    "Turn it on only if you trust its author.",
];

pub const BY_HAND: &str = "Your plugins folder";
pub const CHANGED: &str = "Its files changed since the download.";

fn plugin(popup: &Popup, module: Module) -> Option<&Plugin> {
    popup.plugins.iter().find(|p| p.has(module))
}

/// In lines that fit. It has only ASCII characters, each as wide as any other.
fn lines(text: &str) -> Vec<String> {
    let letters: Vec<char> = text.chars().collect();
    letters
        .chunks(LETTERS)
        .map(|line| line.iter().collect())
        .collect()
}

fn from(added: Option<&Added>) -> Vec<String> {
    added.map_or_else(Vec::new, |added| lines(&added.link.to_string()))
}

fn block(count: usize) -> f32 {
    LINE * count as f32 + 2.0 * GAP
}

pub fn height(popup: &Popup, module: Module) -> f32 {
    let plugin = plugin(popup, module);
    let added = plugin.and_then(|p| p.added.as_ref());
    let changed = if plugin.is_some_and(|p| p.changed) {
        HINT
    } else {
        0.0
    };
    let version = if added.is_some() { ROW } else { 0.0 };
    let command = lines(module.command.unwrap_or_default()).len();
    let from = from(added).len().max(1);
    changed + block(from) + version + block(command) + block(WARNING.len()) + ROW
}

pub fn view(popup: &Popup, module: Module, paint: Paint) -> El {
    let plugin = plugin(popup, module);
    let added = plugin.and_then(|p| p.added.as_ref());
    let changed = plugin
        .is_some_and(|p| p.changed)
        .then(|| hint(CHANGED, paint));
    let theme = paint.theme;
    let plain = |line: &str| text(line.to_owned()).font(BODY).color(theme.text);
    let code = |line: String| text(line).font(CODE.mono()).color(theme.text);
    let from = match added {
        Some(_) => from(added).into_iter().map(code).collect(),
        None => vec![plain(BY_HAND)],
    };
    let command = lines(module.command.unwrap_or_default());
    let command = command.into_iter().map(code).collect();
    let warning = WARNING.map(|line| row().h(LINE).center_y().child(plain(line)));
    let turn_on = button("Turn on", paint, move |popup| popup.turn_on(module));
    let cancel = button("Cancel", paint, Popup::back);
    let filled = |button: El| button.fill(theme.control_track).px(space::S3);
    col()
        .key("consent")
        .w_full()
        .children(changed)
        .child(labelled("From", from, paint))
        .children(added.map(|added| version_row(added, paint)))
        .child(labelled("It runs", command, paint).key("command"))
        .child(col().w_full().py(GAP).children(warning))
        .child(
            row()
                .w_full()
                .h(ROW)
                .center_y()
                .child(filled(cancel))
                .child(spacer())
                .child(filled(turn_on)),
        )
        .children(notes([&popup.save_error], paint))
}

pub fn label(label: &'static str, paint: Paint) -> El {
    let label = text(label).font(BODY).color(paint.theme.text_secondary);
    row().w(LABEL).h(LINE).center_y().child(label)
}

/// A label, and lines beside it.
fn labelled(name: &'static str, lines: Vec<El>, paint: Paint) -> El {
    let lines = lines
        .into_iter()
        .map(|line| row().h(LINE).center_y().child(line));
    row()
        .w_full()
        .py(GAP)
        .child(label(name, paint))
        .child(col().children(lines))
}

/// The version of a plugin that was added by link, and the way to its code.
pub fn version_row(added: &Added, paint: Paint) -> El {
    let version = added.version();
    // Only the first word gives way, so that a long name never hides the hash after it.
    let (first, rest) = version.split_once(" (").unwrap_or((&version, ""));
    let plain = |s: String| text(s).font(BODY).color(paint.theme.text);
    row()
        .key("version")
        .w_full()
        .h(ROW)
        .center_y()
        .child(label("Version", paint))
        .child(plain(first.to_owned()).truncate().shrink())
        .child(plain(format!("({rest}")).ml(space::S1))
        .child(spacer())
        .child(code_button(added.code(), paint))
}

/// Opens the page with exactly the files that were downloaded.
fn code_button(address: String, paint: Paint) -> El {
    let theme = paint.theme;
    el().key("View code")
        .role("button")
        .label("View code")
        .focusable(true)
        .h(24.0)
        .px(space::S2)
        .mr(-space::S2)
        .center()
        .radius(radius::SM)
        .hover(theme.hover)
        .press(theme.press)
        .on_press(move |popup: &mut Popup, tx: &mut Tx| {
            if let Err(error) = tx.open_url(&address) {
                popup.save_error = Some(format!("Can't open the page: {error}"));
            }
        })
        .child(
            text("View code ›")
                .font(type_::LABEL)
                .color(theme.text)
                .a11y_hidden(),
        )
}
