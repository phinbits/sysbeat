//! Plugins with icons of their own, for the scenes. The drawings go through the filter as a
//! plugin's file does.

use std::sync::LazyLock;

use sysbeat_core::{Info, Module, Reading};

use super::shared::{LINKED, add_shared};
use super::{LENGTH, page};
use crate::monitor::Data;
use crate::popup::{Page, Popup};

/// A filled shape that names no colour.
const NO_COLOUR: &str = r#"<svg viewBox="0 0 24 24"><path d="M12 2 22 12 12 22 2 12Z"/></svg>"#;

static PLUGINS: LazyLock<Vec<Module>> = LazyLock::new(|| {
    let all = [
        (
            "plugin.claude",
            "Claude",
            include_str!("../../../../plugins/claude/icon.svg"),
        ),
        (
            "plugin.agy",
            "Antigravity",
            include_str!("../../../../plugins/agy/icon.svg"),
        ),
        (
            "plugin.codex",
            "Codex",
            include_str!("../../../../plugins/codex/icon.svg"),
        ),
        (
            "plugin.opencode-go",
            "OpenCode Go",
            include_str!("../../../../plugins/opencode-go/icon.svg"),
        ),
        ("plugin.diamond", "No colour", NO_COLOUR),
    ];
    all.into_iter().map(plugin).collect()
});

fn plugin((key, name, svg): (&'static str, &'static str, &str)) -> Module {
    let drawing = sysbeat_plugins::drawing(svg).unwrap_or_default();
    Module::new(Box::leak(Box::new(Info {
        key,
        name,
        icon: String::leak(drawing),
        command: Some("./usage.sh"),
        enabled: false,
        ..Info::PERCENT
    })))
}

/// All of them, on, and a plugin with a page that has one too.
fn add(popup: &mut Popup) {
    for &module in PLUGINS.iter() {
        popup.change(|settings| {
            settings.modules.push(settings.choice(module));
            settings.set(module, |c| c.enabled = true);
        });
    }
    add_shared(popup, &[&LINKED]);
    popup.plugins[0].icon = sysbeat_plugins::drawing(NO_COLOUR)
        .ok()
        .map(|drawing| &*drawing.leak());
}

pub fn overview(popup: &mut Popup) {
    add(popup);
    // Only one built-in stays, so that all of the plugins' rows are in the picture.
    popup.change(|settings| {
        let kept = |m: Module| m == Module::CPU || m.command.is_some();
        settings.modules.retain(|c| kept(c.module));
    });
    page(popup, Page::Overview);
    for &module in PLUGINS.iter() {
        let mut data = Data::new(LENGTH);
        data.reading = Reading::percent(Some(46.0));
        data.history.push(&data.reading);
        popup.fill(module, data);
    }
}

pub fn settings(popup: &mut Popup) {
    add(popup);
    popup.show(Page::Settings(None));
}

pub fn plugins(popup: &mut Popup) {
    settings(popup);
    popup.go(Page::Plugins(None));
}
