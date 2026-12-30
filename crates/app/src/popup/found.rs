//! Looking at the plugins folder again, and keeping the popup's pages about what is there now.

use sysbeat_core::Module;
use sysbeat_plugins::{Plugin, Problem};

use super::{Page, Popup};
use crate::catalog;

impl Popup {
    /// Plugins may have come, gone or changed since the last look. Returns why any can't be used.
    pub fn find_plugins(&mut self) -> Vec<Problem> {
        if catalog::plugin_folder(&self.profiles.prefs).is_none() {
            return Vec::new();
        }
        self.forget_gone();
        let found = catalog::find(&self.profiles.prefs);
        self.plugins = found.plugins;
        self.plugin_note = found.problems.first().map(ToString::to_string);
        let known = &self.settings.modules;
        let same = |m: &Module| known.iter().any(|c| c.module == *m);
        if found.modules.len() != known.len() || !found.modules.iter().all(same) {
            self.profiles.reload(&found.modules);
            self.apply();
        }
        self.renew_pages();
        found.problems
    }

    /// The plugin in the folder of this name.
    pub fn plugin(&self, id: &str) -> Option<&Plugin> {
        self.plugins.iter().find(|p| p.id == id)
    }

    /// The module of the same name as there is now.
    pub fn module_like(&self, module: Module) -> Option<Module> {
        let mut modules = self.settings.modules.iter().map(|c| c.module);
        modules.find(|m| m.key == module.key)
    }

    /// Has the pages be about the modules and plugins that there are now, without those that are
    /// about one that is gone.
    fn renew_pages(&mut self) {
        let trail = std::mem::take(&mut self.trail);
        self.trail = trail.into_iter().filter_map(|p| self.renewed(p)).collect();
        match self.renewed(self.page) {
            Some(page) if page == self.page => {}
            Some(page @ Page::Module(_)) => self.enter(page),
            Some(page) => {
                self.typing = None;
                self.page = page;
            }
            None => self.back(),
        }
    }

    fn renewed(&self, page: Page) -> Option<Page> {
        if let Page::Plugin(id, _) = page {
            return self.plugin(id).is_some().then_some(page);
        }
        let Some((old, slot)) = page.module() else {
            return Some(page);
        };
        let module = self.module_like(old)?;
        let slot = match page {
            Page::Limit(..) | Page::Style(..) => same_limit((old, slot), module)?,
            _ => 0,
        };
        Some(page.with(module, slot))
    }

    pub fn open_plugins(&mut self) {
        let Some(folder) = catalog::plugin_folder(&self.profiles.prefs) else {
            return;
        };
        let made = std::fs::create_dir_all(&folder).map_err(|e| e.to_string());
        let opened = made.and_then(|()| rune::open_path(&folder).map_err(|e| e.to_string()));
        self.plugin_note = opened.err().map(|e| format!("Can't open the folder: {e}"));
    }

    /// Makes a plugin based on a bundled one in the user's folder, to be changed there.
    pub fn customize(&mut self, name: &str) {
        let Some(folder) = catalog::plugin_folder(&self.profiles.prefs) else {
            return;
        };
        let made = sysbeat_plugins::customize(&folder, name).map_err(|e| e.to_string());
        let opened = made.and_then(|own| rune::open_path(&own).map_err(|e| e.to_string()));
        // The module is now the user's own, which only the settings lead to anew.
        let who = self.who();
        self.show(Page::Settings(who));
        self.go(Page::Plugins(who));
        self.note_customize(opened);
    }

    /// Without an error, what `find_plugins` just noted stays.
    pub(super) fn note_customize(&mut self, opened: Result<(), String>) {
        if let Err(error) = opened {
            self.plugin_note = Some(format!("Can't customize the plugin: {error}"));
        }
    }
}

/// Where the limit in `slot` of `old` is in `new`: a plugin can list them in another order.
fn same_limit((old, slot): (Module, usize), new: Module) -> Option<usize> {
    match old.bars.get(slot) {
        Some(bar) => new.bars.iter().position(|b| b.id == bar.id),
        // It has no limits, only the one gauge.
        None => Some(0),
    }
}
