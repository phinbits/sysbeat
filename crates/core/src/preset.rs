//! Ready-made default styles. One sets which parts are on, the label's place and the box, and
//! leaves the order, color, width and corners as they are.

use crate::{Backing, LabelAt, Part, Style};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Standard,
    Compact,
    Bars,
    Pies,
}

impl Preset {
    pub const ALL: [Self; 4] = [Self::Standard, Self::Compact, Self::Bars, Self::Pies];

    pub fn name(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Compact => "Compact",
            Self::Bars => "Bars",
            Self::Pies => "Pies",
        }
    }

    fn values(self) -> (&'static [Part], LabelAt, Backing) {
        use Part::{Bar, Label, Pie, Value};
        match self {
            Self::Standard => (&[Label, Value, Bar], LabelAt::Above, Backing::Each),
            Self::Compact => (&[Label, Bar], LabelAt::Beside, Backing::Each),
            Self::Bars => (&[Bar], LabelAt::Above, Backing::Shared),
            Self::Pies => (&[Label, Pie], LabelAt::Beside, Backing::Each),
        }
    }

    pub fn apply(self, style: &mut Style) {
        let (parts, label, backing) = self.values();
        style.parts = parts.iter().copied().collect();
        (style.bars.label, style.bars.backing) = (label, backing);
    }

    /// The one that `style` is, if any.
    pub fn of(style: &Style) -> Option<Self> {
        Self::ALL.into_iter().find(|preset| {
            let mut applied = *style;
            preset.apply(&mut applied);
            applied == *style
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BarWidth, Color, Coloring, Corners, Swatch};

    #[test]
    fn a_fresh_style_is_the_standard_one_and_a_preset_keeps_the_rest() {
        let mut style = Style::default();
        assert_eq!(Preset::of(&style), Some(Preset::Standard));
        style.color = Coloring::One(Color::Named(Swatch::Blue));
        (style.bars.width, style.bars.corners) = (BarWidth::Wide, Corners::Square);
        for preset in Preset::ALL {
            preset.apply(&mut style);
            assert_eq!(Preset::of(&style), Some(preset));
        }
        assert_eq!(style.bars.width, BarWidth::Wide);
        assert_eq!(style.color, Coloring::One(Color::Named(Swatch::Blue)));
        style.parts.set(Part::Chart, true);
        assert_eq!(Preset::of(&style), None);
    }
}
