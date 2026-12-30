use std::borrow::Cow;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use rune::tok::{self, Theme, radius};
use rune::{AppHandle, Color, Cx, El, Key, KeyEvent, TextEdit, TextStyle, Tx, col};
use sysbeat_core::{Label, Module};
use sysbeat_plugins::Plugin;

use crate::downloads::{Downloader, Job, Note, downloader};
use crate::facts::{Facts, Watch};
use crate::login::{self, Login};
use crate::monitor::{Data, Monitor, View};
use crate::profiles::{Pick, Profiles, When, Who};
use crate::profiles_page::Ending;
use crate::reorder::Lifted;
use crate::settings::{Place, Settings};
use crate::typed::Field;
use crate::{
    catalog, consent_page, default_style_page, limit_page, options_page, panel, plugin_page,
    plugins_page, profiles_page, settings_page, stats, style_page, top,
};

/// Rounded corners need a transparent window, and off macOS Rune draws those on the GPU only.
pub const ROUNDED: bool = cfg!(target_os = "macos");

pub const WIDTH: f32 = 280.0;
pub const CONTENT_WIDTH: f32 = WIDTH - 2.0 * EDGE;
pub const EDGE: f32 = 10.0;
const TOP_GAP: f32 = 6.0;

pub const BODY: TextStyle = TextStyle::new(12.0, 400.0);

/// Clicking the tray icon while the popup is open first takes its focus, which closes it, and
/// only then reports the click. A click this soon after closing means "close", not "reopen".
const REOPEN_GUARD: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    Overview,
    /// One module, with details.
    Module(Module),
    Settings(Who),
    /// One module's settings.
    Options(Module, Who),
    /// One bar of a plugin, which has a gauge of its own.
    Limit(Module, usize, Who),
    /// How one gauge looks.
    Style(Module, usize, Who),
    /// How all gauges look.
    DefaultStyle(Who),
    /// All plugins.
    Plugins(Who),
    /// All of one plugin, by its folder.
    Plugin(&'static str, Who),
    /// What a module of somebody else's would run, before it is turned on.
    Consent(Module, Who),
    Profiles,
    Profile(u64),
}

impl Page {
    /// The profile it is about.
    fn profile(self) -> Who {
        match self {
            Self::Settings(who)
            | Self::Options(_, who)
            | Self::Limit(_, _, who)
            | Self::Style(_, _, who)
            | Self::DefaultStyle(who)
            | Self::Plugins(who)
            | Self::Plugin(_, who)
            | Self::Consent(_, who) => who,
            Self::Profile(id) => Some(id),
            Self::Overview | Self::Module(_) | Self::Profiles => None,
        }
    }

    /// The module it is about, and the slot of its gauge.
    fn module(self) -> Option<(Module, usize)> {
        match self {
            Self::Module(module) | Self::Options(module, _) | Self::Consent(module, _) => {
                Some((module, 0))
            }
            Self::Limit(module, slot, _) | Self::Style(module, slot, _) => Some((module, slot)),
            _ => None,
        }
    }

    fn with(self, module: Module) -> Self {
        match self {
            Self::Module(_) => Self::Module(module),
            Self::Options(_, who) => Self::Options(module, who),
            Self::Consent(_, who) => Self::Consent(module, who),
            Self::Limit(_, slot, who) => Self::Limit(module, slot, who),
            Self::Style(_, slot, who) => Self::Style(module, slot, who),
            page => page,
        }
    }
}

pub struct Popup {
    /// Those in use.
    pub settings: Settings,
    pub profiles: Profiles,
    /// Whose settings are in use.
    pub active: Who,
    /// The name being typed for a profile.
    pub name: TextEdit,
    /// The label being typed for a module's gauge.
    pub label: TextEdit,
    pub confirming: Option<Ending>,
    /// The small number field that is open, if any, and what is typed into it.
    pub typing: Option<Field>,
    pub typed: TextEdit,
    /// The menu bar or taskbar has no room for the gauges.
    pub no_room: bool,
    pub login: Login,
    pub save_error: Option<String>,
    pub alert_note: Option<String>,
    pub plugin_note: Option<String>,
    /// Those in the user's folder.
    pub plugins: Vec<Plugin>,
    /// Whether the field for a link is open, and what is typed into it.
    pub linking: bool,
    pub link: TextEdit,
    /// The download that is going on.
    pub job: Option<Job>,
    /// What came of the last one.
    pub note: Option<Note>,
    pub downloader: Downloader,
    pub lifted: Option<Lifted>,
    pub handle: AppHandle<Popup>,
    page: Page,
    /// The pages that led to this one.
    trail: Vec<Page>,
    /// Of the modules shown since the popup opened.
    data: HashMap<Module, Data>,
    /// Of any other.
    unknown: Data,
    pub monitor: Monitor,
    /// What the profiles need to know, and what is known of it.
    facts: (Watch, Facts),
    closed_at: Option<Instant>,
    on_reopen: Option<Box<dyn Fn() + Send>>,
    on_quit: Option<Box<dyn Fn() + Send>>,
}

#[derive(Clone, Copy)]
pub struct Paint {
    pub theme: Theme,
    pub accent: Color,
    /// Beside the accent, which is download.
    pub upload: Color,
    pub dark: bool,
}

impl Paint {
    /// A gauge's color as the popup's own.
    pub fn color(self, color: sysbeat_core::Color) -> Color {
        let [r, g, b] = color.rgb(self.dark);
        Color::srgb(u32::from_be_bytes([0, r, g, b]))
    }
}

impl Popup {
    pub fn new(
        monitor: Monitor,
        (profiles, plugins): (Profiles, Vec<Plugin>),
        handle: AppHandle<Popup>,
    ) -> Self {
        let mut popup = Self {
            settings: profiles.normal.clone(),
            profiles,
            active: None,
            name: TextEdit::new(""),
            label: TextEdit::new(""),
            confirming: None,
            typing: None,
            typed: TextEdit::new(""),
            no_room: false,
            login: Login::default(),
            save_error: None,
            alert_note: None,
            plugin_note: None,
            plugins,
            linking: false,
            link: TextEdit::new(""),
            job: None,
            note: None,
            downloader: downloader(handle.clone()),
            lifted: None,
            handle,
            page: Page::Overview,
            trail: Vec::new(),
            data: HashMap::new(),
            unknown: Data::new(0),
            monitor,
            facts: Default::default(),
            closed_at: None,
            on_reopen: None,
            on_quit: None,
        };
        popup.apply();
        popup
    }

    /// What to do when the app is opened while it runs.
    pub fn on_reopen(&mut self, reopen: impl Fn() + Send + 'static) {
        self.on_reopen = Some(Box::new(reopen));
    }

    /// What to do before the app ends.
    pub fn on_quit(&mut self, before: impl Fn() + Send + 'static) {
        self.on_quit = Some(Box::new(before));
    }

    pub fn quit(&mut self) {
        self.before_quit();
        self.handle.quit();
    }

    /// Also when it is the system that ends the app.
    pub fn before_quit(&mut self) {
        if let Some(before) = self.on_quit.take() {
            before();
        }
    }

    /// Returns whether anything is new.
    pub fn refresh(&mut self) -> bool {
        let mut any = false;
        for (module, data) in self.monitor.viewed() {
            if self.data.get(&module) != Some(&data) {
                self.data.insert(module, data);
                any = true;
            }
        }
        any
    }

    pub fn data(&self, module: Module) -> &Data {
        self.data.get(&module).unwrap_or(&self.unknown)
    }

    /// What is known of `module`, as the gauge it goes by has it.
    pub fn shown(&self, module: Module) -> Cow<'_, Data> {
        let (choice, data) = (self.settings.choice(module), self.data(module));
        choice.data(data, choice.lead(&data.reading))
    }

    pub fn page(&self) -> Page {
        self.page
    }

    /// Where a click on `module` leads.
    pub fn page_of(&self, module: Option<Module>) -> Page {
        let module = module.filter(|m| self.settings.choice(*m).panel);
        module.map_or(Page::Overview, Page::Module)
    }

    /// Opens a page from outside the popup, so there is none to go back to.
    pub fn show(&mut self, page: Page) {
        self.trail.clear();
        self.data.clear();
        self.enter(page);
    }

    pub fn go(&mut self, page: Page) {
        self.trail.push(self.page);
        self.enter(page);
    }

    /// Where `back` leads.
    pub fn previous(&self) -> Page {
        self.trail.last().copied().unwrap_or(Page::Overview)
    }

    pub fn back(&mut self) {
        let page = self.previous();
        self.trail.pop();
        self.enter(page);
    }

    fn enter(&mut self, page: Page) {
        // For the page that is left.
        self.take_typed();
        if self.shows_note() {
            self.note = None;
        }
        self.page = page;
        self.lifted = None;
        self.confirming = None;
        self.alert_note = None;
        self.monitor.look(match page {
            Page::Overview => View::Overview,
            Page::Module(module) => View::Panel(module),
            _ => View::Nothing,
        });
        self.refresh();
        match page {
            Page::Settings(_) => {
                login::refresh(&mut self.login, &self.handle);
                self.find_plugins();
            }
            Page::Plugins(_) | Page::Plugin(..) => self.find_plugins(),
            Page::Profile(id) => self.name = TextEdit::new(self.profiles.name(Some(id))),
            Page::Options(module, _) => self.edit_label(module, 0),
            Page::Limit(module, slot, _) => self.edit_label(module, slot),
            _ => {}
        }
    }

    fn edit_label(&mut self, module: Module, slot: usize) {
        let label = self.edited().choice(module).faces[slot].label;
        self.label = TextEdit::new(label.text());
    }

    /// Whether the page is where the note about a download stands.
    fn shows_note(&self) -> bool {
        match (&self.note, self.page) {
            (Some((None, _)), Page::Plugins(_)) => true,
            (Some((Some(about), _)), Page::Plugin(id, _)) => *about == id,
            _ => false,
        }
    }

    /// Plugins may have come, gone or changed since the last look.
    pub fn find_plugins(&mut self) {
        if catalog::plugin_folder(&self.profiles.prefs).is_none() {
            return;
        }
        self.forget_gone();
        let found = catalog::find(&self.profiles.prefs);
        self.plugins = found.plugins;
        self.plugin_note = found.problems.into_iter().next();
        let known = &self.settings.modules;
        let same = |m: &Module| known.iter().any(|c| c.module == *m);
        if found.modules.len() != known.len() || !found.modules.iter().all(same) {
            self.profiles.reload(&found.modules);
            self.apply();
        }
        self.renew_pages();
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
            return self.plugins.iter().any(|p| p.id == id).then_some(page);
        }
        let Some((old, slot)) = page.module() else {
            return Some(page);
        };
        let module = self.module_like(old)?;
        (slot < module.bars.len().max(1)).then(|| page.with(module))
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
    fn note_customize(&mut self, opened: Result<(), String>) {
        if let Err(error) = opened {
            self.plugin_note = Some(format!("Can't customize the plugin: {error}"));
        }
    }

    /// Whose settings the page shows. Those in use, on a page that isn't about settings.
    pub fn who(&self) -> Who {
        match self.page {
            Page::Overview | Page::Module(_) | Page::Profiles | Page::Profile(_) => self.active,
            page => page.profile(),
        }
    }

    /// The settings the page is about.
    pub fn edited(&self) -> Settings {
        self.profiles.settings(self.who())
    }

    pub fn change(&mut self, change: impl FnOnce(&mut Settings)) {
        self.profiles.change(self.who(), change);
        self.save();
    }

    /// Remembers where the floating widget was dragged to.
    pub fn place_widget(&mut self, position: (i32, i32)) {
        self.profiles.normal.widget = Some(position);
        self.save();
    }

    pub fn pick(&mut self, pick: Pick) {
        self.profiles.pick = pick;
        self.save();
    }

    pub fn add_profile(&mut self) {
        let id = self.profiles.add();
        self.save();
        self.go(Page::Profile(id));
    }

    pub fn move_profile(&mut self, from: usize, to: usize) {
        let profile = self.profiles.list.remove(from);
        self.profiles.list.insert(to, profile);
        self.save();
    }

    pub fn set_when(&mut self, who: Who, when: When) {
        self.profiles.set_when(who, when);
        self.name = TextEdit::new(self.profiles.name(who));
        self.save();
    }

    /// Takes the name typed so far.
    pub fn rename(&mut self, who: Who) {
        self.profiles.rename(who, &self.name.text);
        self.save();
    }

    /// Takes the label typed so far.
    pub fn relabel(&mut self, module: Module, slot: usize) {
        let label = Label::new(&self.label.text);
        self.change(|settings| settings.set(module, |c| c.faces[slot].label = label));
    }

    /// The first press only asks for a second. Returns whether this is that.
    pub fn confirmed(&mut self, ending: Ending) -> bool {
        let again = self.confirming == Some(ending);
        self.confirming = (!again).then_some(ending);
        again
    }

    pub fn reset_profile(&mut self, id: u64) {
        if self.confirmed(Ending::Reset) {
            self.profiles.reset(Some(id));
            self.save();
        }
    }

    pub fn delete_profile(&mut self, id: u64) {
        if self.confirmed(Ending::Delete) {
            self.profiles.remove(Some(id));
            self.trail.retain(|page| page.profile() != Some(id));
            self.back();
            self.save();
        }
    }

    /// What the conditions of profiles depend on has changed.
    pub fn learn(&mut self, facts: Facts) {
        self.facts.1 = facts;
        self.apply();
    }

    pub fn save(&mut self) {
        let saved = self.profiles.save();
        self.save_error = saved.err().map(|e| format!("Not saved: {e}"));
        self.apply();
    }

    /// Puts the settings of the active profile to use.
    pub fn apply(&mut self) {
        let watch = self.profiles.watch();
        if watch != self.facts.0 {
            self.facts = (watch, Facts::read(watch));
        }
        self.monitor.watch(self.facts);
        self.active = self.profiles.active(self.facts.1);
        let settings = self.profiles.settings(self.active);
        if settings != self.settings || settings != self.monitor.settings() {
            self.settings = settings;
            self.monitor.apply(self.settings.clone());
        }
        self.refresh();
    }

    /// Why the gauges aren't where they should be, and what helps.
    pub fn room_warning(&self) -> Option<[&'static str; 2]> {
        let why = match self.settings.place {
            Place::Auto if cfg!(windows) => "No room on the taskbar: the gauges float.",
            Place::Auto => "No room in the menu bar: the gauges float.",
            Place::Bar if cfg!(windows) => "No room on the taskbar for the gauges.",
            Place::Bar => "No room in the menu bar for the gauges.",
            Place::Floating => return None,
        };
        let help = "Turn some off or show fewer parts of them.";
        self.no_room.then_some([why, help])
    }

    /// Shows fixed data, for snapshots.
    pub fn fill(&mut self, module: Module, data: Data) {
        self.data.insert(module, data);
    }

    /// Nobody is looking any more.
    pub fn closed(&mut self) {
        self.take_typed();
        self.monitor.look(View::Nothing);
        self.lifted = None;
        self.closed_at = Some(Instant::now());
    }

    pub fn just_closed(&self) -> bool {
        self.closed_at.is_some_and(|at| at.elapsed() < REOPEN_GUARD)
    }

    /// The laid-out height, needed to place the window before it opens.
    pub fn height(&self) -> f32 {
        let page = match self.page {
            Page::Overview => stats::page_height(self),
            Page::Module(module) => panel::height(self, module),
            Page::Settings(_) => settings_page::height(self),
            Page::Options(module, _) => options_page::height(module),
            Page::Limit(module, _, _) => limit_page::height(module),
            Page::Style(module, slot, _) => style_page::height(self, (module, slot)),
            Page::DefaultStyle(_) => default_style_page::height(self),
            Page::Plugins(_) => plugins_page::height(self),
            Page::Plugin(id, _) => plugin_page::height(self, id),
            Page::Consent(module, _) => consent_page::height(self, module),
            Page::Profiles => profiles_page::list_height(self),
            Page::Profile(id) => profiles_page::height(self, id),
        };
        2.0 * EDGE + top::HEIGHT + TOP_GAP + page
    }
}

pub fn on_focus(popup: &mut Popup, focused: bool, tx: &mut Tx) {
    if !focused {
        close(popup, tx);
    }
}

pub fn on_reopen(popup: &mut Popup, _any_visible: bool, _: &mut Tx) -> bool {
    if let Some(reopen) = &popup.on_reopen {
        reopen();
    }
    true
}

pub fn on_key(popup: &mut Popup, event: &KeyEvent, tx: &mut Tx) -> bool {
    let escape = matches!(event.key, Key::Escape);
    if escape {
        close(popup, tx);
    }
    escape
}

fn close(popup: &mut Popup, tx: &mut Tx) {
    popup.closed();
    tx.close_window();
}

pub fn view(popup: &Popup, cx: &mut Cx<Popup>) -> El {
    let dark = cx.system_dark();
    let theme = tok::theme(dark);
    let paint = Paint {
        theme,
        accent: tok::accent(0, dark),
        upload: tok::accent(2, dark),
        dark,
    };
    let page = match popup.page {
        Page::Overview => stats::page(popup, paint),
        Page::Module(module) => panel::view(popup, module, paint),
        Page::Settings(_) => settings_page::view(popup, paint),
        Page::Options(module, _) => options_page::view(popup, module, paint),
        Page::Limit(module, slot, _) => limit_page::view(popup, (module, slot), paint),
        Page::Style(module, slot, _) => style_page::view(popup, (module, slot), paint),
        Page::DefaultStyle(_) => default_style_page::view(popup, paint),
        Page::Plugins(_) => plugins_page::view(popup, paint),
        Page::Plugin(id, _) => plugin_page::view(popup, id, paint),
        Page::Consent(module, _) => consent_page::view(popup, module, paint),
        Page::Profiles => profiles_page::list(popup, paint),
        Page::Profile(id) => profiles_page::one(popup, id, paint),
    };
    col()
        .key("popup")
        .w_full()
        .padding(EDGE)
        .gap(TOP_GAP)
        .radius(if ROUNDED { radius::LG } else { 0.0 })
        .fill(theme.card)
        .border(1.0, theme.card_border)
        .child(top::view(popup, paint))
        .child(col().key("page").w_full().child(page))
}

#[cfg(test)]
mod tests;
