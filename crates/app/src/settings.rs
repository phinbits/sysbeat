use std::time::Duration;

use sysbeat_core::{Bars, Flags, Module, Part};

/// How much history the popup charts.
pub const HISTORY_WINDOW: Duration = Duration::from_secs(120);

/// Seconds between samples to choose from.
pub const INTERVALS: [u64; 4] = [1, 2, 3, 5];

/// Where the gauges are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// The menu bar or taskbar, and a floating widget while there is no room for them.
    Auto,
    Bar,
    Floating,
}

impl Place {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Bar, Self::Floating];

    /// Names the place in the settings file, so it must not change.
    pub fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Bar => "bar",
            Self::Floating => "floating",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Bar if cfg!(windows) => "Taskbar",
            Self::Bar => "Menu bar",
            Self::Floating => "Floating",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Every module once, in the order the gauges and the popup have them.
    pub modules: Vec<Choice>,
    pub interval: Duration,
    pub place: Place,
    pub bars: Bars,
    /// The top left of the floating widget in desktop pixels, once dragged somewhere.
    pub widget: Option<(i32, i32)>,
}

/// What the user chose for one module.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choice {
    pub module: Module,
    /// Off, it is nowhere to be seen but in the settings, and never read.
    pub enabled: bool,
    pub gauge: bool,
    pub overview: bool,
    /// Whether it has a panel of its own.
    pub panel: bool,
    /// Whether it is read while nothing shows it, so that its chart is full when opened.
    pub always: bool,
    /// What its gauge consists of.
    pub parts: Flags,
    pub toggles: Flags,
    /// The percentage to alert at.
    pub limit: Option<u8>,
}

impl Choice {
    pub fn new(module: Module) -> Self {
        let toggles = module.toggles.iter().enumerate();
        Self {
            module,
            enabled: module.enabled,
            gauge: true,
            overview: true,
            panel: true,
            always: false,
            parts: module.default_parts.iter().copied().collect(),
            toggles: toggles.filter(|(_, t)| t.on).map(|(i, _)| i).collect(),
            limit: None,
        }
    }

    pub fn has_gauge(&self) -> bool {
        self.enabled && self.gauge
    }

    pub fn can_have_bar(&self) -> bool {
        self.module.parts.contains(&Part::Bar)
    }

    /// A gauge needs something to show, and a label alone isn't.
    pub fn can_change(&self, part: Part) -> bool {
        let mut parts = self.parts;
        parts.set(part, !parts.has(part));
        [Part::Value, Part::Bar, Part::Chart]
            .into_iter()
            .any(|part| parts.has(part))
    }
}

impl Settings {
    pub fn new(modules: &[Module]) -> Self {
        Self {
            modules: modules.iter().copied().map(Choice::new).collect(),
            interval: Duration::from_secs(2),
            place: Place::Auto,
            bars: Bars::default(),
            widget: None,
        }
    }

    pub fn choice(&self, module: Module) -> Choice {
        let mut choices = self.modules.iter().copied();
        choices
            .find(|c| c.module == module)
            .unwrap_or_else(|| Choice::new(module))
    }

    pub fn set(&mut self, module: Module, change: impl FnOnce(&mut Choice)) {
        if let Some(choice) = self.modules.iter_mut().find(|c| c.module == module) {
            change(choice);
        }
    }

    /// Puts `module` where `target` is. The ones between move up to fill the gap.
    pub fn move_to(&mut self, module: Module, target: Module) {
        let position = |m| self.modules.iter().position(|c| c.module == m);
        if let (Some(from), Some(to)) = (position(module), position(target)) {
            let choice = self.modules.remove(from);
            self.modules.insert(to, choice);
        }
    }

    pub fn history_len(&self) -> usize {
        (HISTORY_WINDOW.as_secs_f64() / self.interval.as_secs_f64()).ceil() as usize + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gauge_keeps_something_to_show() {
        let mut choice = Choice::new(Module::CPU);
        assert!(choice.can_change(Part::Bar) && choice.can_change(Part::Label));
        choice.parts = [Part::Label, Part::Bar].into_iter().collect();
        assert!(!choice.can_change(Part::Bar) && choice.can_change(Part::Label));
    }

    #[test]
    fn a_moved_module_takes_the_place_of_its_target() {
        let order = |from, to| {
            let mut settings = Settings::new(&Module::BUILT_IN);
            settings.move_to(from, to);
            let modules = settings.modules.into_iter().take(3);
            modules.map(|c| c.module).collect::<Vec<_>>()
        };
        let [cpu, gpu, memory] = [Module::CPU, Module::GPU, Module::MEMORY];
        assert_eq!(order(cpu, memory), [gpu, memory, cpu]);
        assert_eq!(order(memory, cpu), [memory, cpu, gpu]);
        assert_eq!(order(gpu, gpu), [cpu, gpu, memory]);
    }
}
