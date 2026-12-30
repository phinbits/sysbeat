//! Shows the gauges where the user wants them.

use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rune::AppHandle;
use sysbeat_core::Gauge;

use crate::settings::{Place, Settings};
use crate::taskbar::{Bar, Taskbar};
use crate::tray::{Form, Indicator};
use crate::widget::{self, Widget};

/// How long the gauges must be missing from the menu bar or taskbar before the widget stands in.
/// A new item, or a restarted Explorer, takes a moment.
const GRACE: Duration = Duration::from_secs(3);

pub struct Surfaces {
    pub indicator: Arc<Indicator>,
    pub taskbar: Taskbar,
    pub widget: AppHandle<Widget>,
    /// Hears whether the menu bar or taskbar has no room for the gauges, when that changes.
    on_room: Box<dyn Fn(bool) + Send>,
    room: Room,
    no_room: Cell<bool>,
    /// What the widget shows, if it does.
    floating: RefCell<Option<Vec<Gauge>>>,
}

impl Surfaces {
    pub fn new(
        (indicator, taskbar): (Arc<Indicator>, Taskbar),
        widget: AppHandle<Widget>,
        on_room: impl Fn(bool) + Send + 'static,
    ) -> Self {
        Self {
            indicator,
            taskbar,
            widget,
            on_room: Box::new(on_room),
            room: Room::default(),
            no_room: Cell::new(false),
            floating: RefCell::default(),
        }
    }

    /// Returns whether anyone can see the gauges.
    pub fn show(&self, gauges: Vec<Gauge>, settings: &Settings) -> bool {
        let in_bar = settings.place != Place::Floating;
        self.taskbar
            .set(if in_bar { gauges.clone() } else { Vec::new() });
        let shown = in_bar && !gauges.is_empty();
        let bar = if shown { self.taskbar.state() } else { None };
        if !shown {
            self.room.forget();
        }
        let no_room = shown && self.room.is_missing(bar, Instant::now());
        if self.no_room.replace(no_room) != no_room {
            (self.on_room)(no_room);
        }
        let form = form(shown, self.taskbar.has_strip());
        if let Err(error) = self.indicator.set(&gauges, form) {
            eprintln!("sysbeat: tray icon: {error}");
        }
        #[cfg(target_os = "macos")]
        self.follow_appearance(&gauges, form);
        if gauges.is_empty() {
            self.float(None, settings);
            return false;
        }
        let floating = match settings.place {
            Place::Auto => no_room && !self.taskbar.is_covered(),
            Place::Bar => false,
            Place::Floating => !self.taskbar.is_covered(),
        };
        self.float(floating.then_some(gauges), settings);
        floating
            || match settings.place {
                // Without room the widget is about to stand in.
                Place::Auto => bar != Some(Bar::Hidden),
                Place::Bar => bar.is_none_or(|bar| bar == Bar::Shown),
                Place::Floating => false,
            }
    }

    /// Colored gauges aren't tinted by macOS, so look with every reading what the menu bar is
    /// like. The widget's app is what gets to the main thread.
    #[cfg(target_os = "macos")]
    fn follow_appearance(&self, gauges: &[Gauge], form: Form) {
        if form != Form::Gauges || !gauges.iter().any(Gauge::is_colored) {
            return;
        }
        let indicator = self.indicator.clone();
        self.widget.update_if(move |_, _| {
            indicator.follow_appearance();
            false
        });
    }

    /// Shows the widget with these gauges, or hides it.
    fn float(&self, gauges: Option<Vec<Gauge>>, settings: &Settings) {
        if *self.floating.borrow() == gauges {
            return;
        }
        match &gauges {
            Some(gauges) => widget::show(&self.widget, gauges.clone(), settings.widget),
            None => self.widget.hide(),
        }
        self.floating.replace(gauges);
    }
}

/// `shown` is whether the menu bar or taskbar should have gauges. Without them there is still an icon
/// to click. The Windows strip needs none beside it, as it opens the same pages. But the icon only
/// goes once the strip is there.
fn form(shown: bool, has_strip: bool) -> Form {
    match (shown, has_strip) {
        (false, _) => Form::Small,
        (true, true) => Form::Hidden,
        (true, false) => Form::Gauges,
    }
}

/// Remembers since when the menu bar or taskbar has had no room.
#[derive(Default)]
struct Room {
    missing_since: Cell<Option<Instant>>,
}

impl Room {
    /// Without gauges there, or while they float, it starts over.
    fn forget(&self) {
        self.missing_since.set(None);
    }

    /// A bar that is out of sight says nothing, which changes nothing.
    fn is_missing(&self, bar: Option<Bar>, now: Instant) -> bool {
        match bar {
            Some(Bar::Shown) => self.missing_since.set(None),
            Some(Bar::NoRoom) if self.missing_since.get().is_none() => {
                self.missing_since.set(Some(now))
            }
            _ => {}
        }
        let since = self.missing_since.get();
        since.is_some_and(|since| now - since >= GRACE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn something_to_click_is_always_there() {
        assert_eq!(form(true, true), Form::Hidden);
        assert_eq!(form(true, false), Form::Gauges);
        // The strip may take a moment to leave.
        for has_strip in [false, true] {
            assert_eq!(form(false, has_strip), Form::Small);
        }
    }

    #[test]
    fn the_widget_stands_in_only_while_there_is_no_room() {
        let room = Room::default();
        let start = Instant::now();
        let mut now = start;
        let mut missing = |bar| {
            now += GRACE;
            room.is_missing(bar, now)
        };
        assert!(!missing(None));
        assert!(!missing(Some(Bar::Shown)));
        assert!(!missing(Some(Bar::NoRoom)), "not at once");
        assert!(missing(Some(Bar::NoRoom)));
        assert!(missing(Some(Bar::Hidden)), "full screen changes nothing");
        assert!(!missing(Some(Bar::Shown)));
        assert!(!missing(Some(Bar::NoRoom)));
        room.forget();
        assert!(!room.is_missing(Some(Bar::NoRoom), start + 20 * GRACE));
    }
}
