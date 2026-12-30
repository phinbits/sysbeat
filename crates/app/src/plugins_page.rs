//! The popup's page of all plugins. The settings page lists only those that are on.

use rune::tok::{radius, space};
use rune::{El, Key, KeyEvent, Tx, col, row, spacer, text, text_input};
use sysbeat_core::{Info, Module};
use sysbeat_plugins::Plugin;

use crate::controls::{ROW, button, linked_row};
use crate::downloads::Job;
use crate::icons;
use crate::popup::{BODY, Page, Paint, Popup};
use crate::settings::{Choice, Settings};
use crate::settings_page::{HINT, enabled_switch, hint, name_button, notes};

/// Longer than any link that is accepted.
const LINK: usize = 400;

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
pub fn summary(popup: &Popup) -> String {
    let settings = popup.edited();
    match settings.plugins().filter(|c| c.enabled).count() {
        0 if rows(popup, &settings).is_empty() => "None".to_owned(),
        0 => "None on".to_owned(),
        on => format!("{on} on"),
    }
}

/// A module that is a plugin of its own, or a plugin that has a page.
enum Row<'a> {
    Module(Module),
    Plugin(&'a Plugin),
}

/// Whether it has more to say than its one module.
fn has_page(plugin: &Plugin) -> bool {
    plugin.list || plugin.added.is_some()
}

/// A plugin with a page stands where the first of its modules does, or at the end without any.
fn rows<'a>(popup: &'a Popup, settings: &Settings) -> Vec<Row<'a>> {
    let mut listed: Vec<&'static str> = Vec::new();
    let mut rows = Vec::new();
    let with_page = || popup.plugins.iter().filter(|p| has_page(p));
    for choice in settings.plugins() {
        match with_page().find(|p| p.has(choice.module)) {
            None => rows.push(Row::Module(choice.module)),
            Some(plugin) if !listed.contains(&plugin.id) => {
                listed.push(plugin.id);
                rows.push(Row::Plugin(plugin));
            }
            Some(_) => {}
        }
    }
    let rest = with_page().filter(|p| !listed.contains(&p.id));
    rows.extend(rest.map(Row::Plugin));
    rows
}

fn asks_for_link(popup: &Popup) -> bool {
    popup.linking && popup.job != Some(Job::Add)
}

pub fn height(popup: &Popup) -> f32 {
    let field = usize::from(asks_for_link(popup));
    let (rows, hint) = match rows(popup, &popup.edited()).len() {
        0 => (0, HINT),
        count => (count, 0.0),
    };
    hint + ROW * (rows + field + 1) as f32
}

pub fn view(popup: &Popup, paint: Paint) -> El {
    let settings = popup.edited();
    let rows: Vec<El> = rows(popup, &settings)
        .into_iter()
        .map(|row| match row {
            Row::Module(module) => module_row(settings.choice(module), paint),
            Row::Plugin(plugin) => plugin_row((plugin, &settings), paint),
        })
        .collect();
    let empty = rows
        .is_empty()
        .then(|| hint("No plugins yet. Add one by its GitHub link.", paint));
    col()
        .key("plugins")
        .w_full()
        .children(empty)
        .children(rows)
        .children(asks_for_link(popup).then(|| link_field(popup, paint)))
        .child(buttons(popup, paint))
        .children(notes(
            [&note(popup, None), &popup.plugin_note, &popup.save_error],
            paint,
        ))
}

/// What to say about the plugin in a folder, or about adding one.
pub fn note(popup: &Popup, about: Option<&str>) -> Option<String> {
    let (of, note) = popup.note.as_ref()?;
    (*of == about).then(|| note.clone())
}

pub fn module_row(choice: Choice, paint: Paint) -> El {
    row()
        .key(format!("row-{}", choice.module.key))
        .w_full()
        .h(ROW)
        .center_y()
        .child(name_button(choice.module, paint))
        .child(enabled_switch(choice, paint))
}

/// The name of a plugin that has a page, and how many of its modules are on.
fn plugin_row((plugin, settings): (&Plugin, &Settings), paint: Paint) -> El {
    // The plug that all outside plugins share.
    const ANY: Module = Module::new(&Info::PERCENT);
    let theme = paint.theme;
    let modules = settings.modules.iter().filter(|c| plugin.has(c.module));
    let (count, on) = (
        modules.clone().count(),
        modules.filter(|c| c.enabled).count(),
    );
    let state = match (count, on) {
        (0, _) if plugin.styles.is_empty() => "Can't be read".to_owned(),
        (0, _) => "Styles".to_owned(),
        (1, 0) => "Off".to_owned(),
        (1, _) => "On".to_owned(),
        (count, on) => format!("{on} of {count} on"),
    };
    let id = plugin.id;
    let label = |s: String| text(s).font(BODY);
    linked_row(id, format!("{}: {state}", plugin.name), paint)
        .on_press(move |popup: &mut Popup| popup.go(Page::Plugin(id, popup.who())))
        .child(icons::of(ANY, paint))
        .child(
            label(plugin.name.clone())
                .color(theme.text)
                .truncate()
                .shrink(),
        )
        .child(spacer())
        .child(label(state).color(theme.text_secondary))
        .child(label("›".to_owned()).color(theme.text_secondary))
}

fn buttons(popup: &Popup, paint: Paint) -> El {
    let line = row().w_full().h(ROW).center_y();
    if popup.job == Some(Job::Add) {
        let adding = text("Adding…").font(BODY).color(paint.theme.text_secondary);
        return line.child(adding);
    }
    let (first, second) = if popup.linking {
        let cancel = button("Cancel", paint, |popup| popup.linking = false);
        (button("Add", paint, Popup::add_link), cancel)
    } else {
        let open = button("Open folder", paint, Popup::open_plugins);
        (button("Add", paint, Popup::ask_for_link), open)
    };
    line.child(first.ml(-space::S2)).child(second)
}

/// Only "Add" and Enter take the link: nothing is asked of GitHub by leaving the field.
fn link_field(popup: &Popup, paint: Paint) -> El {
    let theme = paint.theme;
    let input = text_input(&popup.link, BODY)
        .key("link")
        .label("Link to a plugin on GitHub")
        .single_line()
        .max_len(LINK)
        .placeholder("github.com/owner/repo", theme.text_secondary)
        .w_full()
        .color(theme.text)
        .on_edit(|popup: &mut Popup| &mut popup.link)
        .on_submit(|popup: &mut Popup, _| popup.add_link());
    let field = row()
        .key("link-box")
        .w_full()
        .h(22.0)
        .px(space::S2)
        .center_y()
        .radius(radius::SM)
        .fill(theme.control_track)
        .border(1.0, paint.accent)
        // Before the field, so that Escape closes it and not the popup.
        .on_key_preview(|popup: &mut Popup, event: &KeyEvent, _: &mut Tx| {
            let escape = matches!(event.key, Key::Escape);
            if escape {
                popup.linking = false;
            }
            escape
        })
        .child(input);
    row().w_full().h(ROW).center_y().child(field)
}
