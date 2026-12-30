//! Colors for gauges. Without one, a gauge is drawn in the ink of the bar it is on.

/// The named colors. The keys name them in the settings file and in `sysbeat.json`, so they must
/// not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Swatch {
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Purple,
    Pink,
}

impl Swatch {
    pub const ALL: [Self; 8] = [
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Teal,
        Self::Blue,
        Self::Purple,
        Self::Pink,
    ];

    pub fn key(self) -> &'static str {
        self.values().0
    }

    pub fn name(self) -> &'static str {
        self.values().1
    }

    /// Its key, its name, and it on a light bar and on a dark one.
    fn values(self) -> (&'static str, &'static str, [u32; 2]) {
        match self {
            Self::Red => ("red", "Red", [0xd70015, 0xff6961]),
            Self::Orange => ("orange", "Orange", [0xb85400, 0xff9f0a]),
            Self::Yellow => ("yellow", "Yellow", [0x8a6a00, 0xffd60a]),
            Self::Green => ("green", "Green", [0x1f7a35, 0x30d158]),
            Self::Teal => ("teal", "Teal", [0x007585, 0x64d2ff]),
            Self::Blue => ("blue", "Blue", [0x0040dd, 0x409cff]),
            Self::Purple => ("purple", "Purple", [0x8944ab, 0xda8fff]),
            Self::Pink => ("pink", "Pink", [0xc41e8c, 0xff79c6]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    Named(Swatch),
    /// The same on a light bar as on a dark one.
    Rgb([u8; 3]),
}

impl Color {
    /// A swatch's key, or "#rrggbb".
    pub fn parse(text: &str) -> Option<Self> {
        let Some(hex) = text.strip_prefix('#') else {
            let mut swatches = Swatch::ALL.into_iter();
            return swatches.find(|s| s.key() == text).map(Self::Named);
        };
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let [_, r, g, b] = u32::from_str_radix(hex, 16).ok()?.to_be_bytes();
        Some(Self::Rgb([r, g, b]))
    }

    /// What `parse` reads.
    pub fn spelled(self) -> String {
        match self {
            Self::Named(swatch) => swatch.key().to_owned(),
            Self::Rgb([r, g, b]) => format!("#{r:02x}{g:02x}{b:02x}"),
        }
    }

    /// As it shows on a light or a dark bar.
    pub fn rgb(self, dark: bool) -> [u8; 3] {
        match self {
            Self::Named(swatch) => {
                let [_, r, g, b] = swatch.values().2[usize::from(dark)].to_be_bytes();
                [r, g, b]
            }
            Self::Rgb(rgb) => rgb,
        }
    }
}

const MOST: usize = 8;

/// A color from each of some percentages on: upwards, or downwards for a level that matters when
/// it falls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Levels {
    /// The first `len`, lowest first.
    steps: [(u8, Color); MOST],
    len: u8,
}

impl Levels {
    /// From 1 to 8 steps at different percentages.
    pub fn new(steps: &[(u8, Color)]) -> Option<Self> {
        if steps.is_empty() || steps.len() > MOST || steps.iter().any(|s| s.0 > 100) {
            return None;
        }
        let mut all = [(0, Color::Rgb([0; 3])); MOST];
        let used = &mut all[..steps.len()];
        used.copy_from_slice(steps);
        used.sort_by_key(|step| step.0);
        if used.windows(2).any(|pair| pair[0].0 == pair[1].0) {
            return None;
        }
        Some(Self {
            steps: all,
            len: steps.len() as u8,
        })
    }

    /// Orange when it gets serious, then red.
    pub fn preset(below: bool) -> Self {
        let [orange, red] = [Swatch::Orange, Swatch::Red].map(Color::Named);
        let rising = Self::new(&[(80, orange), (90, red)]).expect("two steps apart");
        if below { rising.mirrored() } else { rising }
    }

    /// The same for a level that goes the other way: from 80 up becomes from 20 down.
    fn mirrored(mut self) -> Self {
        let used = &mut self.steps[..usize::from(self.len)];
        used.reverse();
        used.iter_mut().for_each(|step| step.0 = 100 - step.0);
        self
    }

    pub fn steps(&self) -> &[(u8, Color)] {
        &self.steps[..usize::from(self.len)]
    }

    /// Of the number as shown, so that the color changes with it.
    fn at(&self, percent: f32, below: bool) -> Option<Color> {
        let percent = percent.round();
        let mut steps = self.steps().iter();
        let step = if below {
            steps.find(|s| percent <= f32::from(s.0))
        } else {
            steps.rfind(|s| percent >= f32::from(s.0))
        };
        step.map(|s| s.1)
    }
}

/// What a module's gauge is colored by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Coloring {
    #[default]
    Plain,
    One(Color),
    Levels(Levels),
}

impl Coloring {
    /// `None` is the bar's own ink. Without a percentage there are no levels to go by.
    pub fn color(self, percent: Option<f32>, below: bool) -> Option<Color> {
        match self {
            Self::Plain => None,
            Self::One(color) => Some(color),
            Self::Levels(levels) => levels.at(percent?, below),
        }
    }

    /// As `Levels::mirrored`. A single color stays.
    pub fn mirrored(self) -> Self {
        match self {
            Self::Levels(levels) => Self::Levels(levels.mirrored()),
            color => color,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORANGE: Color = Color::Named(Swatch::Orange);
    const RED: Color = Color::Named(Swatch::Red);

    #[test]
    fn levels_go_up_or_down() {
        let rising = Coloring::Levels(Levels::preset(false));
        let at = |percent| rising.color(Some(percent), false);
        assert_eq!([at(0.0), at(79.4)], [None, None]);
        assert_eq!([at(79.6), at(89.0)], [Some(ORANGE); 2]);
        assert_eq!([at(90.0), at(100.0)], [Some(RED); 2]);
        let falling = Coloring::Levels(Levels::preset(true));
        let at = |percent| falling.color(Some(percent), true);
        assert_eq!([at(100.0), at(21.0)], [None, None]);
        assert_eq!([at(20.0), at(11.0)], [Some(ORANGE); 2]);
        assert_eq!([at(10.0), at(0.0)], [Some(RED); 2]);
    }

    #[test]
    fn only_one_color_does_without_a_percentage() {
        assert_eq!(Coloring::One(RED).color(None, false), Some(RED));
        assert_eq!(
            Coloring::Levels(Levels::preset(false)).color(None, false),
            None
        );
        assert_eq!(Coloring::Plain.color(Some(99.0), false), None);
    }

    #[test]
    fn colors_are_named_or_spelled_in_hex() {
        for swatch in Swatch::ALL {
            let color = Color::Named(swatch);
            assert_eq!(Color::parse(&color.spelled()), Some(color));
            assert_ne!(color.rgb(false), color.rgb(true));
        }
        let own = Color::parse("#12AbfF").unwrap();
        assert_eq!(
            (own.rgb(true), own.spelled()),
            ([0x12, 0xab, 0xff], "#12abff".into())
        );
        for bad in ["Red", "#fff", "#+12345", "#1234567", "#ééé", ""] {
            assert_eq!(Color::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn mirrored_levels_say_the_same_of_what_falls() {
        let steps = [(0, ORANGE), (70, RED), (95, ORANGE)];
        let rising = Coloring::Levels(Levels::new(&steps).unwrap());
        let falling = rising.mirrored();
        let Coloring::Levels(levels) = falling else {
            panic!("{falling:?}");
        };
        assert_eq!(levels.steps(), [(5, ORANGE), (30, RED), (100, ORANGE)]);
        assert_eq!(falling.mirrored(), rising);
        for percent in 0..=100u8 {
            let up = rising.color(Some(percent.into()), false);
            let down = falling.color(Some((100 - percent).into()), true);
            assert_eq!(up, down, "{percent}");
        }
        assert_eq!(Coloring::One(RED).mirrored(), Coloring::One(RED));
    }

    #[test]
    fn steps_need_their_own_percentages() {
        assert_eq!(Levels::new(&[]), None);
        assert_eq!(Levels::new(&[(101, RED)]), None);
        assert_eq!(Levels::new(&[(5, RED), (5, ORANGE)]), None);
        assert_eq!(Levels::new(&[(5, RED); 9]), None);
        let sorted = Levels::new(&[(90, RED), (0, ORANGE)]).unwrap();
        assert_eq!(sorted.steps(), [(0, ORANGE), (90, RED)]);
    }
}
