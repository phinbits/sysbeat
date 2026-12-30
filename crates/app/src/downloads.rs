//! Adding, updating and removing plugins from GitHub. A download runs on a thread of its own and
//! touches nothing here: what it brought is put into place on this one, where nothing else can look at
//! a plugin that is half replaced.

use std::io::ErrorKind;
use std::path::PathBuf;

use rune::{AppHandle, TextEdit};
use sysbeat_core::Module;
use sysbeat_plugins::{Answer, Curl, Link, Ready, Request};

use crate::catalog::{self, is_of};
use crate::popup::Popup;
use crate::profiles_page::Ending;

/// What is being downloaded, one at a time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Job {
    Add,
    /// The plugin in this folder.
    Update(&'static str),
}

/// Something to say about the plugin in a folder, or about adding one.
pub type Note = (Option<&'static str>, String);

/// Starts a download into the plugins folder, which ends in [`Popup::downloaded`].
pub type Downloader = Box<dyn Fn(Job, Request, PathBuf) + Send>;

pub fn downloader(popup: AppHandle<Popup>) -> Downloader {
    Box::new(move |job, request, plugins| {
        let popup = popup.clone();
        std::thread::spawn(move || {
            let answer = sysbeat_plugins::download(&Curl, &plugins, &request);
            popup.update(move |popup, _| popup.downloaded(job, answer));
        });
    })
}

const BUSY: &str = "Wait until the other download is done";

impl Popup {
    /// Opens the field for a link.
    pub fn ask_for_link(&mut self) {
        self.link = TextEdit::new("");
        self.link.focused = true;
        self.linking = true;
        self.note = None;
    }

    pub fn add_link(&mut self) {
        if let Err(why) = self.start_adding() {
            self.note = Some((None, why));
        }
    }

    fn start_adding(&mut self) -> Result<(), String> {
        let link = Link::parse(&self.link.text)?;
        let plugins = catalog::plugin_folder(&self.profiles.prefs).ok_or("No plugins folder")?;
        // With the folder deleted as a whole, nothing else says that its plugins are gone.
        std::fs::create_dir_all(&plugins).map_err(|e| format!("Plugins folder: {e}"))?;
        self.forget_gone();
        let records = catalog::records(&self.profiles.prefs);
        if let Some((folder, _)) = records.iter().find(|(_, a)| a.link.is_same(&link)) {
            let name = self.plugin(folder).map_or(folder, |plugin| &plugin.name);
            return Err(format!("That plugin is here already: {name}"));
        }
        let name = sysbeat_plugins::folder_name(&plugins, &link, &records)?;
        let request = Request {
            link,
            name,
            known: None,
        };
        self.start(Job::Add, request, plugins)
    }

    pub fn update_plugin(&mut self, id: &'static str) {
        // What is removed after it isn't what was asked about.
        self.confirming = None;
        if let Err(why) = self.start_update(id) {
            self.note = Some((Some(id), why));
        }
    }

    fn start_update(&mut self, id: &'static str) -> Result<(), String> {
        let plugins = catalog::plugin_folder(&self.profiles.prefs).ok_or("No plugins folder")?;
        let records = catalog::records(&self.profiles.prefs);
        let added = records.get(id).ok_or(GONE)?;
        let request = Request {
            link: added.link.clone(),
            name: id.to_owned(),
            known: Some(added.clone()),
        };
        self.start(Job::Update(id), request, plugins)
    }

    fn start(&mut self, job: Job, request: Request, plugins: PathBuf) -> Result<(), String> {
        if self.job.is_some() {
            return Err(BUSY.into());
        }
        self.job = Some(job);
        self.note = None;
        (self.downloader)(job, request, plugins);
        Ok(())
    }

    /// A download is done, whatever page is open or none.
    pub fn downloaded(&mut self, job: Job, answer: Result<Answer, String>) {
        self.job = None;
        let done = answer.and_then(|answer| match (answer, job) {
            (Answer::Ready(ready), Job::Add) => self.place_new(*ready),
            (Answer::Ready(ready), Job::Update(id)) => self.place_update(*ready, id),
            (Answer::UpToDate, _) => Ok(self.up_to_date(job)),
        });
        let about = match job {
            Job::Add => None,
            Job::Update(id) => Some(id),
        };
        self.note = Some((about, done.unwrap_or_else(|why| why)));
    }

    /// Nothing was changed, also not what the user may have changed on purpose.
    fn up_to_date(&mut self, job: Job) -> String {
        self.find_plugins();
        if matches!(job, Job::Update(id) if self.plugin(id).is_some_and(|p| p.changed)) {
            return "Up to date, but its files changed. Remove and add it to get them back.".into();
        }
        "Up to date".into()
    }

    fn place_new(&mut self, ready: Ready) -> Result<String, String> {
        let plugins = catalog::plugin_folder(&self.profiles.prefs).ok_or("No plugins folder")?;
        let id = ready.name().to_owned();
        let before = catalog::records(&self.profiles.prefs);
        let mut records = before.clone();
        records.insert(id.clone(), ready.added().clone());
        // First, so that no folder is ever there without where it is from.
        let kept = catalog::keep_records(&mut self.profiles.prefs, &records);
        let kept = kept.map_err(|error| format!("Not saved: {error}"));
        if let Err(why) = kept.and_then(|()| ready.add_to(&plugins)) {
            if let Err(error) = catalog::keep_records(&mut self.profiles.prefs, &before) {
                eprintln!("sysbeat: added plugins: {error}");
            }
            return Err(why);
        }
        self.linking = false;
        let problems = self.find_plugins();
        let name = self.plugin(&id);
        let name = name.map_or(id.clone(), |plugin| plugin.name.clone());
        if let Some(why) = self.left_out(&id, &problems) {
            return Ok(format!("Added {name}, but it can't be used: {why}"));
        }
        Ok(if self.modules_of(&id).is_empty() {
            format!("Added {name}. Its styles are under Default style.")
        } else {
            format!("Added {name}. It is off until you turn it on.")
        })
    }

    fn place_update(&mut self, ready: Ready, id: &'static str) -> Result<String, String> {
        let plugins = catalog::plugin_folder(&self.profiles.prefs).ok_or("No plugins folder")?;
        let mut records = catalog::records(&self.profiles.prefs);
        let old = records.get(id).ok_or(GONE)?.clone();
        self.stop_plugin(id)?;
        if let Err(why) = ready.replace(&plugins, &old) {
            self.go_on();
            return Err(why);
        }
        self.profiles.forbid(|module| is_of(module.key, id));
        let version = ready.added().version();
        records.insert(id.to_owned(), ready.added().clone());
        if let Err(error) = catalog::keep_records(&mut self.profiles.prefs, &records) {
            eprintln!("sysbeat: added plugins: {error}");
        }
        self.save();
        let problems = self.find_plugins();
        if let Some(why) = self.left_out(id, &problems) {
            return Ok(format!("Updated to {version}, but it can't be used: {why}"));
        }
        Ok(if self.modules_of(id).is_empty() {
            format!("Updated to {version}")
        } else {
            format!("Updated to {version}. It is off until you turn it on again.")
        })
    }

    /// Why nothing of the plugin in this folder can be used, if that is so.
    fn left_out(&self, id: &str, problems: &[String]) -> Option<String> {
        let styles = self.plugin(id).is_some_and(|p| !p.styles.is_empty());
        if styles || !self.modules_of(id).is_empty() {
            return None;
        }
        // "Plugin folder: why", or "Plugin folder.id: why" for one of its modules.
        let mut about = problems
            .iter()
            .filter_map(|p| p.strip_prefix("Plugin ")?.split_once(": "));
        let own = about.find(|(of, _)| of.split('.').next() == Some(id));
        own.map(|(_, why)| why.to_owned())
    }

    /// The old version goes on, as far as its files are still what was allowed.
    fn go_on(&mut self) {
        self.find_plugins();
        self.apply();
    }

    /// Nothing of it runs once this returned well.
    fn stop_plugin(&mut self, id: &str) -> Result<(), String> {
        if !self.monitor.take_away(|m| is_of(m.key, id)) {
            self.go_on();
            return Err("It is still running. Try again.".into());
        }
        Ok(())
    }

    /// The first press only asks for a second.
    pub fn remove_plugin(&mut self, id: &'static str) {
        if !self.confirmed(Ending::Remove) {
            return;
        }
        if let Err(why) = self.try_to_remove(id) {
            self.note = Some((Some(id), why));
        }
    }

    fn try_to_remove(&mut self, id: &'static str) -> Result<(), String> {
        if self.job.is_some() {
            return Err(BUSY.into());
        }
        let plugins = catalog::plugin_folder(&self.profiles.prefs).ok_or("No plugins folder")?;
        self.stop_plugin(id)?;
        if let Err(why) = sysbeat_plugins::remove(&plugins, id) {
            self.go_on();
            return Err(why);
        }
        self.profiles.forbid(|module| is_of(module.key, id));
        if let Err(error) = catalog::forget(&mut self.profiles.prefs, id) {
            eprintln!("sysbeat: added plugins: {error}");
        }
        self.save();
        // Which also leaves its page.
        self.find_plugins();
        Ok(())
    }

    pub fn modules_of(&self, id: &str) -> Vec<Module> {
        let all = self.settings.modules.iter().map(|c| c.module);
        all.filter(|m| is_of(m.key, id)).collect()
    }

    /// Forgets those whose folder the user deleted: another one put there later isn't from the same
    /// place. A folder that only can't be looked at isn't deleted.
    pub fn forget_gone(&mut self) {
        let Some(plugins) = catalog::plugin_folder(&self.profiles.prefs) else {
            return;
        };
        let mut records = catalog::records(&self.profiles.prefs);
        let count = records.len();
        let is_deleted = |id: &str| {
            let about = plugins.join(id).symlink_metadata();
            about.is_err_and(|error| error.kind() == ErrorKind::NotFound)
        };
        // Without the plugins folder, none of them is known to be.
        records.retain(|id, _| !plugins.is_dir() || !is_deleted(id));
        if records.len() == count {
            return;
        }
        if let Err(error) = catalog::keep_records(&mut self.profiles.prefs, &records) {
            eprintln!("sysbeat: added plugins: {error}");
        }
    }
}

const GONE: &str = "The plugin is gone";
