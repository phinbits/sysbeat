//! The popup's page of one plugin as a whole: where it is from and what is in it.

use rune::tok::space;
use rune::{El, col, row, spacer, text};
use sysbeat_plugins::Plugin;

use crate::consent_page::{BY_HAND, CHANGED, label, version_row};
use crate::controls::{ROW, button};
use crate::downloads::Job;
use crate::plugins_page::{module_row, note};
use crate::popup::{BODY, Paint, Popup};
use crate::profiles_page::Ending;
use crate::settings_page::{HINT, hint, notes};

/// Of the names of styles, in one line.
const LETTERS: usize = 36;
const LINE: f32 = 20.0;

fn plugin<'a>(popup: &'a Popup, id: &str) -> Option<&'a Plugin> {
    popup.plugins.iter().find(|p| p.id == id)
}

/// The names of its styles, as many in a line as fit.
fn styles(plugin: &Plugin) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for style in &plugin.styles {
        match lines.last_mut() {
            Some(line) if line.chars().count() + style.name.chars().count() + 2 <= LETTERS => {
                line.push_str(", ");
                line.push_str(&style.name);
            }
            _ => lines.push(style.name.clone()),
        }
    }
    lines
}

pub fn height(popup: &Popup, id: &str) -> f32 {
    let Some(plugin) = plugin(popup, id) else {
        return 0.0;
    };
    let modules = popup.modules_of(id).len();
    let styles = styles(plugin).len();
    let heading = |count: usize| if count > 0 { HINT } else { 0.0 };
    let changed = if plugin.changed { HINT } else { 0.0 };
    // From, version, and the buttons.
    let rows = modules + if plugin.added.is_some() { 3 } else { 1 };
    let styles = heading(styles) + LINE * styles as f32;
    changed + ROW * rows as f32 + heading(modules) + styles
}

pub fn view(popup: &Popup, id: &'static str, paint: Paint) -> El {
    let page = col().key("plugin").w_full();
    let Some(plugin) = plugin(popup, id) else {
        return page;
    };
    let settings = popup.edited();
    let modules = popup.modules_of(id);
    let heading = |name, any: bool| any.then(|| hint(name, paint));
    let modules_heading = heading("Modules", !modules.is_empty());
    let modules = modules
        .into_iter()
        .map(|m| module_row(settings.choice(m), paint));
    let styles = styles(plugin).into_iter().map(|line| {
        let line = text(line).font(BODY).color(paint.theme.text);
        row()
            .w_full()
            .h(LINE)
            .center_y()
            .child(line.truncate().shrink())
    });
    let added = plugin.added.as_ref();
    page.children(heading(CHANGED, plugin.changed))
        .child(from_row(plugin, paint))
        .children(added.map(|added| version_row(added, paint)))
        .children(modules_heading)
        .children(modules.collect::<Vec<_>>())
        .children(heading(
            "Styles, to pick under Default style",
            !plugin.styles.is_empty(),
        ))
        .children(styles.collect::<Vec<_>>())
        .children(added.map(|_| buttons(popup, id, paint)))
        .children(notes([&note(popup, Some(id)), &popup.save_error], paint))
}

fn from_row(plugin: &Plugin, paint: Paint) -> El {
    let added = plugin.added.as_ref();
    let from = added.map_or_else(|| BY_HAND.to_owned(), |added| added.link.to_string());
    let from = text(from).font(BODY).color(paint.theme.text);
    row()
        .key("from")
        .w_full()
        .h(ROW)
        .center_y()
        .child(label("From", paint))
        .child(from.truncate().shrink())
}

fn buttons(popup: &Popup, id: &'static str, paint: Paint) -> El {
    let line = row().w_full().h(ROW).center_y();
    if popup.job == Some(Job::Update(id)) {
        let updating = text("Updating…")
            .font(BODY)
            .color(paint.theme.text_secondary);
        return line.child(updating);
    }
    let remove = if popup.confirming == Some(Ending::Remove) {
        "Remove? Press again"
    } else {
        "Remove"
    };
    let update = button("Update", paint, move |popup| popup.update_plugin(id));
    let remove = button(remove, paint, move |popup| popup.remove_plugin(id));
    line.child(update.ml(-space::S2))
        .child(spacer())
        .child(remove.mr(-space::S2))
}
