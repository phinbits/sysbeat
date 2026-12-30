//! What a module's gauges have beyond their style: their label, the bars a plugin reports, of
//! which each is a gauge, and a plugin's own options.

use std::borrow::Cow;

use crate::{Module, Reading};

/// The most characters of a label of the user's own.
pub const LABEL_CHARS: usize = 6;
/// The most bars a module declares.
pub const MOST_BARS: usize = 6;
/// The most options of its own.
pub const MOST_OPTIONS: usize = 6;

/// A gauge's label of the user's own. Empty stands for the module's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Label([char; LABEL_CHARS]);

impl Label {
    /// Trimmed, without control characters, and cut to fit.
    pub fn new(text: &str) -> Self {
        let plain: String = text.chars().filter(|c| !c.is_control()).collect();
        let cut: String = plain.trim().chars().take(LABEL_CHARS).collect();
        let mut chars = ['\0'; LABEL_CHARS];
        for (slot, c) in chars.iter_mut().zip(cut.trim_end().chars()) {
            *slot = c;
        }
        Self(chars)
    }

    pub fn text(self) -> String {
        self.0.into_iter().take_while(|c| *c != '\0').collect()
    }

    /// This one, or `usual` when it is empty.
    pub fn or(self, usual: &str) -> String {
        let own = self.text();
        if own.is_empty() {
            usual.to_owned()
        } else {
            own
        }
    }
}

/// A bar a plugin can report, such as one of several limits. Each is a gauge of its own.
#[derive(Clone, Copy, Debug)]
pub struct BarInfo {
    /// Names it in the settings file.
    pub id: &'static str,
    pub name: &'static str,
    /// Whether its gauge shows until the user decides.
    pub on: bool,
    /// What its gauge is labelled.
    pub label: &'static str,
    /// Whether its gauge has a label and a value where the default style has them.
    pub text: bool,
}

impl BarInfo {
    pub const fn new(id: &'static str, name: &'static str) -> Self {
        Self {
            id,
            name,
            on: true,
            label: "",
            text: true,
        }
    }
}

/// An option of a plugin's own.
#[derive(Clone, Copy, Debug)]
pub struct OptionInfo {
    /// Names it in the settings file and in the command's environment.
    pub id: &'static str,
    pub name: &'static str,
    /// The id and name of each choice. A switch has none.
    pub choices: &'static [(&'static str, &'static str)],
    /// The index of the choice, or 1 for a switch that is on.
    pub default: u8,
}

/// What is chosen for each of a module's options, spelled as `OptionInfo::default`.
pub type Picked = [u8; MOST_OPTIONS];

impl Module {
    /// What the gauge of the bar `slot` is labelled, or the module's own without bars.
    pub fn usual_label(self, slot: usize) -> &'static str {
        let bar = self.bars.get(slot).map(|bar| bar.label);
        bar.filter(|label| !label.is_empty()).unwrap_or(self.label)
    }

    /// The name of the gauge of `slot`: the module's, with the bar's for one of several.
    pub fn gauge_name(self, slot: usize) -> String {
        match self.bars.get(slot) {
            Some(bar) => format!("{} {}", self.name, bar.name),
            None => self.name.to_owned(),
        }
    }

    /// The reading of the bar `slot`. While no bar is known, the `first` one shown stands for the
    /// plugin, and the others are unknown. Unchanged for a module without bars.
    pub fn limit(self, reading: &Reading, (slot, first): (usize, bool)) -> Cow<'_, Reading> {
        let Some(bar) = self.bars.get(slot) else {
            return Cow::Borrowed(reading);
        };
        if reading.bars.is_empty() && first {
            return Cow::Borrowed(reading);
        }
        let percent = reading.bars.get(slot).copied().flatten();
        let known = !reading.bars.is_empty();
        Cow::Owned(Reading {
            levels: [percent, None],
            text: None,
            detail: known.then(|| bar.name.to_owned()),
            ..reading.clone()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Info;

    #[test]
    fn a_label_is_trimmed_cut_and_plain() {
        let label = |text| Label::new(text).text();
        assert_eq!(label("  CC  "), "CC");
        assert_eq!(label("Claude Code"), "Claude");
        assert_eq!(label("ABCDE F"), "ABCDE");
        assert_eq!(label("a\n\u{7}b"), "ab");
        assert_eq!(label("   "), "");
        assert_eq!(Label::default().or("CPU"), "CPU");
        assert_eq!(Label::new("Chip").or("CPU"), "Chip");
    }

    static INFO: Info = Info {
        label: "CLD",
        bars: &[
            BarInfo::new("session", "Session"),
            BarInfo {
                label: "WK",
                ..BarInfo::new("week", "Week")
            },
        ],
        ..Info::PERCENT
    };

    #[test]
    fn each_bar_has_its_own_reading() {
        let module = Module::new(&INFO);
        let reading = Reading {
            text: Some("90!".into()),
            detail: Some("Week".into()),
            bars: vec![Some(20.0), None],
            ..Reading::percent(Some(90.0))
        };
        let session = module.limit(&reading, (0, true));
        assert_eq!(module.text(&session), "20%");
        assert_eq!(session.detail.as_deref(), Some("Session"));
        let week = module.limit(&reading, (1, false));
        assert_eq!(
            (week.levels[0], week.detail.as_deref()),
            (None, Some("Week"))
        );
        assert_eq!(
            [module.usual_label(0), module.usual_label(1)],
            ["CLD", "WK"]
        );
    }

    #[test]
    fn without_any_bar_the_first_one_shown_stands_for_the_plugin() {
        let module = Module::new(&INFO);
        let reading = Reading {
            detail: Some("Sign in".into()),
            ..Reading::percent(Some(7.0))
        };
        assert_eq!(*module.limit(&reading, (1, true)), reading);
        let other = module.limit(&reading, (0, false));
        assert_eq!((other.levels[0], &other.detail), (None, &None));
    }
}
