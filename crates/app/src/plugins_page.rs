//! The popup's page of all plugins. The settings page lists only those that are on.

use rune::tok::space;
use rune::{El, col, row};

use crate::controls::{ROW, button};
use crate::popup::{Paint, Popup};
use crate::settings::{Choice, Settings};
use crate::settings_page::{HINT, enabled_switch, hint, name_button, notes};

impl Settings {
    /// Those the settings page lists: the app's own modules, and the plugins that are on.
    pub fn listed(&self) -> Vec<Choice> {
        let choices = self.modules.iter().copied();
        let listed = choices.filter(|c| c.module.command.is_none() || c.enabled);
        listed.collect()
    }

    fn plugins(&self) -> impl Iterator<Item = Choice> {
        let choices = self.modules.iter().copied();
        choices.filter(|c| c.module.command.is_some())
    }
}

/// The page in a few words.
pub fn summary(settings: &Settings) -> String {
    match settings.plugins().filter(|c| c.enabled).count() {
        0 if settings.plugins().next().is_none() => "None".to_owned(),
        0 => "None on".to_owned(),
        on => format!("{on} on"),
    }
}

pub fn height(popup: &Popup) -> f32 {
    match popup.edited().plugins().count() {
        0 => HINT + ROW,
        count => ROW * (count + 1) as f32,
    }
}

pub fn view(popup: &Popup, paint: Paint) -> El {
    let settings = popup.edited();
    let rows: Vec<El> = settings
        .plugins()
        .map(|choice| plugin_row(choice, paint))
        .collect();
    let empty = rows
        .is_empty()
        .then(|| hint("No plugins yet. Add one to the folder.", paint));
    let open = button("Open folder", paint, Popup::open_plugins).ml(-space::S2);
    col()
        .key("plugins")
        .w_full()
        .children(empty)
        .children(rows)
        .child(row().h(ROW).center_y().child(open))
        .children(notes([&popup.plugin_note, &popup.save_error], paint))
}

fn plugin_row(choice: Choice, paint: Paint) -> El {
    row()
        .key(format!("row-{}", choice.module.key))
        .w_full()
        .h(ROW)
        .center_y()
        .child(name_button(choice.module, paint))
        .child(enabled_switch(choice, paint))
}
