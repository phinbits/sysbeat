use std::time::Duration;

use sysbeat_core::{Flags, MOST_BARS, Module, Picked, Style};

use crate::faces::Face;

/// How much history the popup charts.
pub const HISTORY_WINDOW: Duration = Duration::from_secs(120);

/// Seconds between samples to choose from.
pub const INTERVALS: [u64; 5] = [1, 2, 3, 5, 10];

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
    /// The default style of all gauges.
    pub style: Style,
    /// The top left of the floating widget in desktop pixels, once dragged somewhere.
    pub widget: Option<(i32, i32)>,
}

/// What the user chose for one module.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choice {
    pub module: Module,
    /// Off, it is nowhere to be seen but in the settings, and never read.
    pub enabled: bool,
    pub overview: bool,
    /// Whether it has a panel of its own.
    pub panel: bool,
    /// Whether it is read while nothing shows it, so that its chart is full when opened.
    pub always: bool,
    pub toggles: Flags,
    /// What is chosen for the module's own options.
    pub options: Picked,
    /// How often a plugin's command runs, if not as often as the plugin says.
    pub every: Option<Duration>,
    /// One for each of the module's `Info::bars`, or the first alone without any.
    pub faces: [Face; MOST_BARS],
    /// The order of the bars' gauges.
    pub order: [u8; MOST_BARS],
}

impl Choice {
    pub fn new(module: Module) -> Self {
        let toggles = module.toggles.iter().enumerate();
        let mut options = Picked::default();
        for (picked, option) in options.iter_mut().zip(module.options) {
            *picked = option.default;
        }
        let face = |slot: usize| Face::new(module.bars.get(slot).is_none_or(|bar| bar.on));
        Self {
            module,
            enabled: module.enabled,
            overview: true,
            panel: true,
            always: false,
            toggles: toggles.filter(|(_, t)| t.on).map(|(i, _)| i).collect(),
            options,
            every: None,
            faces: std::array::from_fn(face),
            order: std::array::from_fn(|slot| slot as u8),
        }
    }
}

impl Settings {
    pub fn new(modules: &[Module]) -> Self {
        Self {
            modules: modules.iter().copied().map(Choice::new).collect(),
            interval: Duration::from_secs(2),
            place: Place::Auto,
            style: Style::default(),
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
