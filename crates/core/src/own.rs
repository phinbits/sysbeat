//! What a gauge changes about the default style, and what it then looks like. A gauge follows the
//! default in everything the user didn't change for it.

use crate::{BarWidth, Coloring, Corners, Flags, LabelAt, Module, Order, Part, Style, Unit};

/// Which parts are on, and their order: one setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parts {
    pub on: Flags,
    pub order: Order,
}

/// The settings one gauge has of its own. `None` follows the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Own {
    pub parts: Option<Parts>,
    pub label: Option<LabelAt>,
    pub color: Option<Coloring>,
    pub width: Option<BarWidth>,
    pub corners: Option<Corners>,
}

/// Before the key of a part that is off, in the settings file.
const OFF: char = '-';

impl Parts {
    /// Keys in their order, those that are off marked. `None` without anything to show besides a
    /// label among those `module` has.
    pub fn parse<'a>(
        module: Module,
        keys: impl IntoIterator<Item = &'a str> + Clone,
    ) -> Option<Self> {
        let listed = |part: &&Part| keys.clone().into_iter().any(|key| key == part.key());
        let on: Flags = module.parts.iter().filter(listed).copied().collect();
        let order = Order::new(keys.into_iter().map(|key| key.trim_start_matches(OFF)));
        shows_something(on).then_some(Self { on, order })
    }

    /// What `parse` reads. Every part is listed, as where those `module` lacks stand is part of the
    /// order. They count as off.
    pub fn spelled(self, module: Module) -> Vec<String> {
        let spell = |part: Part| {
            if self.on.has(part) && module.parts.contains(&part) {
                part.key().to_owned()
            } else {
                format!("{OFF}{}", part.key())
            }
        };
        self.order.parts().into_iter().map(spell).collect()
    }

    /// Whether the two look the same on `module`.
    pub fn same(self, other: Self, module: Module) -> bool {
        let own = |parts: Self| {
            let order = parts.order.parts().into_iter();
            let order = order.filter(|p| module.parts.contains(p));
            order.map(move |p| (p, parts.on.has(p)))
        };
        own(self).eq(own(other))
    }
}

/// A label alone is no gauge.
pub fn shows_something(parts: Flags) -> bool {
    Part::ALL
        .into_iter()
        .any(|part| part != Part::Label && parts.has(part))
}

/// The parts without the label and the value, or with the value alone if there is nothing else.
pub fn without_text(mut parts: Flags) -> Flags {
    parts.set(Part::Label, false);
    parts.set(Part::Value, false);
    if !shows_something(parts) {
        parts.set(Part::Value, true);
    }
    parts
}

impl Module {
    /// What shows of a color: rates have no levels.
    pub fn seen(self, color: Coloring) -> Coloring {
        match color {
            Coloring::Levels(_) if self.unit == Unit::Rate => Coloring::Plain,
            color => color,
        }
    }
}

impl Own {
    pub fn any(&self) -> bool {
        *self != Self::default()
    }

    /// The style of a gauge that follows `inherited` in the rest.
    pub fn over(self, inherited: Style) -> Style {
        let mut style = inherited;
        if let Some(parts) = self.parts {
            (style.parts, style.bars.order) = (parts.on, parts.order);
        }
        style.color = self.color.unwrap_or(style.color);
        style.bars.label = self.label.unwrap_or(style.bars.label);
        style.bars.width = self.width.unwrap_or(style.bars.width);
        style.bars.corners = self.corners.unwrap_or(style.bars.corners);
        style
    }
}

impl Style {
    /// What the gauge of `module`, or of its bar `slot`, looks like without settings of its own.
    pub fn inherited(self, module: Module, slot: usize) -> Self {
        let mut parts: Flags = module
            .parts
            .iter()
            .copied()
            .filter(|p| self.parts.has(*p))
            .collect();
        if !shows_something(parts) {
            parts = module.default_parts.iter().copied().collect();
        }
        if module.bars.get(slot).is_some_and(|bar| !bar.text) {
            parts = without_text(parts);
        }
        Self {
            parts,
            color: self.color_of(module),
            ..self
        }
    }

    /// A plugin's suggestion as it is, or else the default. The levels of the default are for what
    /// rises, so for what falls they are turned round.
    fn color_of(self, module: Module) -> Coloring {
        if module.colors != Coloring::Plain {
            return module.colors;
        }
        let color = module.seen(self.color);
        if module.falls() {
            color.mirrored()
        } else {
            color
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Alert, BarInfo, Color, Info, Levels, Swatch};

    const RED: Coloring = Coloring::One(Color::Named(Swatch::Red));

    fn parts(of: &[Part]) -> Flags {
        of.iter().copied().collect()
    }

    #[test]
    fn a_gauge_follows_the_default_but_for_what_it_changed() {
        let mut style = Style::default();
        let own = Own {
            width: Some(BarWidth::Wide),
            color: Some(Coloring::Plain),
            ..Own::default()
        };
        style.color = RED;
        style.bars.label = LabelAt::Beside;
        let look = own.over(style.inherited(Module::CPU, 0));
        assert_eq!(
            (look.bars.width, look.color),
            (BarWidth::Wide, Coloring::Plain)
        );
        assert_eq!(
            (look.bars.label, look.parts),
            (LabelAt::Beside, style.parts)
        );
        assert_eq!(style.inherited(Module::CPU, 0).color, RED);
    }

    #[test]
    fn what_a_module_can_t_have_falls_back_to_its_own() {
        let mut style = Style {
            parts: parts(&[Part::Label, Part::Bar]),
            ..Style::default()
        };
        let network = style.inherited(Module::NETWORK, 0);
        assert_eq!(network.parts, parts(&[Part::Value]));
        style.parts = parts(&[Part::Pie]);
        assert_eq!(style.inherited(Module::CPU, 0).parts, parts(&[Part::Pie]));
    }

    #[test]
    fn by_level_goes_down_for_a_battery_and_not_at_all_for_rates() {
        let style = Style {
            color: Coloring::Levels(Levels::preset(false)),
            ..Style::default()
        };
        let color = |module| style.inherited(module, 0).color;
        assert_eq!(
            color(Module::BATTERY),
            Coloring::Levels(Levels::preset(true))
        );
        assert_eq!(color(Module::NETWORK), Coloring::Plain);
    }

    #[test]
    fn any_levels_of_the_default_are_turned_round_for_a_battery() {
        let [green, red] = [Swatch::Green, Swatch::Red].map(Color::Named);
        let levels = |steps: &[_]| Coloring::Levels(Levels::new(steps).unwrap());
        let style = Style {
            color: levels(&[(0, green), (70, red)]),
            ..Style::default()
        };
        let battery = style.inherited(Module::BATTERY, 0);
        assert_eq!(battery.color, levels(&[(30, red), (100, green)]));
        assert_eq!(style.inherited(Module::CPU, 0).color, style.color);
        let own = Own {
            color: Some(style.color),
            ..Own::default()
        };
        assert_eq!(own.over(battery).color, style.color, "its own as written");
        let suggests: &Info = Box::leak(Box::new(Info {
            colors: Coloring::Levels(Levels::preset(false)),
            alert: Some(Alert {
                limits: &[20],
                below: true,
                title: "",
                text: "",
            }),
            ..Info::PERCENT
        }));
        let suggested = style.inherited(Module::new(suggests), 0).color;
        assert_eq!(suggested, suggests.colors, "a plugin's as written");
    }

    static LIMITS: Info = Info {
        colors: RED,
        bars: &[
            BarInfo {
                text: true,
                ..BarInfo::new("session", "Session")
            },
            BarInfo {
                text: false,
                ..BarInfo::new("week", "Week")
            },
        ],
        ..Info::PERCENT
    };

    #[test]
    fn a_limit_may_suggest_no_text_and_a_plugin_a_color() {
        let module = Module::new(&LIMITS);
        let style = Style::default();
        assert_eq!(style.inherited(module, 0).parts, style.parts);
        assert_eq!(style.inherited(module, 1).parts, parts(&[Part::Bar]));
        assert_eq!(style.inherited(module, 1).color, RED);
        let text = Style {
            parts: parts(&[Part::Label, Part::Value]),
            ..style
        };
        assert_eq!(text.inherited(module, 1).parts, parts(&[Part::Value]));
    }

    #[test]
    fn saved_parts_keep_their_order_and_what_is_off() {
        let keys = ["bar", "-label", "value", "-pie", "-chart"];
        let saved = Parts::parse(Module::CPU, keys).unwrap();
        assert_eq!(saved.on, parts(&[Part::Value, Part::Bar]));
        assert_eq!(saved.spelled(Module::CPU), keys);
        assert_eq!(Parts::parse(Module::CPU, ["label", "-bar"]), None);
        assert_eq!(Parts::parse(Module::NETWORK, ["bar"]), None);
    }

    #[test]
    fn saved_parts_keep_where_those_the_module_lacks_stand() {
        let network = |order: [&str; 3]| Parts {
            on: parts(&[Part::Value, Part::Chart]),
            order: Order::new(order),
        };
        let chosen = network(["chart", "label", "value"]);
        let spelled = chosen.spelled(Module::NETWORK);
        let saved = Parts::parse(Module::NETWORK, spelled.iter().map(String::as_str));
        assert_eq!(saved, Some(chosen));
        // Only the module's own parts tell two looks apart.
        let other = network(["label", "chart", "value"]);
        assert!(chosen.same(other, Module::NETWORK));
        assert!(!chosen.same(other, Module::CPU));
    }
}
