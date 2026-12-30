//! The entries of `styles`: looks for the default style that a plugin shares. Each is only values that
//! the app already knows, and nothing of it runs. The settings file spells them the same way.

use rune_json::Value;
use sysbeat_core::{
    Backing, BarWidth, Coloring, Corners, Flags, LabelAt, Limits, Order, Part, Style,
    shows_something,
};

use crate::declared::{id, name};
use crate::{colors, colors_json};

/// In characters, to fit its chip.
const NAME: usize = 12;
pub const PARTS: &str = "parts";
pub const LABEL_AT: &str = "label_position";
pub const WIDTH: &str = "bar_width";
pub const BOX: &str = "bar_box";
pub const CORNERS: &str = "bar_corners";
pub const LIMITS: &str = "limits";
pub const COLORS: &str = "colors";

#[derive(Clone, Debug, PartialEq)]
pub struct SharedStyle {
    pub name: String,
    pub values: StyleValues,
}

/// Those that it sets. The rest stays as the user has it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StyleValues {
    /// Those that show, and the order of all.
    parts: Option<(Flags, Order)>,
    label: Option<LabelAt>,
    width: Option<BarWidth>,
    backing: Option<Backing>,
    corners: Option<Corners>,
    limits: Option<Limits>,
    color: Option<Coloring>,
}

impl StyleValues {
    pub fn apply(&self, style: &mut Style) {
        let bars = &mut style.bars;
        if let Some((on, order)) = self.parts {
            (style.parts, bars.order) = (on, order);
        }
        bars.label = self.label.unwrap_or(bars.label);
        bars.width = self.width.unwrap_or(bars.width);
        bars.backing = self.backing.unwrap_or(bars.backing);
        bars.corners = self.corners.unwrap_or(bars.corners);
        bars.limits = self.limits.unwrap_or(bars.limits);
        style.color = self.color.unwrap_or(style.color);
    }

    /// Whether `style` has all of them.
    pub fn are_in(&self, style: &Style) -> bool {
        let mut applied = *style;
        self.apply(&mut applied);
        applied == *style
    }

    /// The key and the value of each.
    pub fn spelled(&self) -> Vec<(&'static str, String)> {
        let parts = self.parts.map(|(on, order)| {
            let shown = order.parts().into_iter().filter(|p| on.has(*p));
            shown.map(Part::key).collect::<Vec<_>>().join(", ")
        });
        let word = |key: Option<&str>| key.map(str::to_owned);
        let color = self
            .color
            .and_then(|c| rune_json::to_string(&colors_json(c)).ok());
        let all = [
            (PARTS, parts),
            (LABEL_AT, word(self.label.map(LabelAt::key))),
            (WIDTH, word(self.width.map(BarWidth::key))),
            (BOX, word(self.backing.map(Backing::key))),
            (CORNERS, word(self.corners.map(Corners::key))),
            (LIMITS, word(self.limits.map(Limits::key))),
            (COLORS, color),
        ];
        let set = all
            .into_iter()
            .filter_map(|(key, value)| Some((key, value?)));
        set.collect()
    }
}

impl SharedStyle {
    /// An entry of `styles`.
    pub fn read(json: &Value) -> Result<Self, String> {
        let id = id(json, "a style")?;
        let read = || {
            let color = json.get(COLORS).map(|value| {
                colors(value).ok_or("colors isn't a color or a list of [percent, color]")
            });
            let values = StyleValues {
                parts: json.get(PARTS).map(parts).transpose()?,
                label: word(json, LABEL_AT, (&LabelAt::ALL, LabelAt::key))?,
                width: word(json, WIDTH, (&BarWidth::ALL, BarWidth::key))?,
                backing: word(json, BOX, (&Backing::ALL, Backing::key))?,
                corners: word(json, CORNERS, (&Corners::ALL, Corners::key))?,
                limits: word(json, LIMITS, (&Limits::ALL, Limits::key))?,
                color: color.transpose()?,
            };
            if values == StyleValues::default() {
                return Err("it sets nothing".to_owned());
            }
            Ok(Self {
                name: name(json, "it", NAME)?,
                values,
            })
        };
        read().map_err(|why| format!("style {id}: {why}"))
    }
}

/// The one of `all` whose key stands under `name`.
fn word<T: Copy>(
    json: &Value,
    name: &str,
    (all, key): (&[T], fn(T) -> &'static str),
) -> Result<Option<T>, String> {
    let Some(value) = json.get(name) else {
        return Ok(None);
    };
    let one = all
        .iter()
        .copied()
        .find(|one| value.as_str() == Some(key(*one)));
    let keys = || {
        all.iter()
            .map(|one| key(*one))
            .collect::<Vec<_>>()
            .join(", ")
    };
    one.ok_or_else(|| format!("{name} isn't one of {}", keys()))
        .map(Some)
}

/// The parts that show, from left to right.
fn parts(json: &Value) -> Result<(Flags, Order), String> {
    let part = |key: &Value| {
        Part::ALL
            .into_iter()
            .find(|p| key.as_str() == Some(p.key()))
    };
    let listed = json.as_array().map(|all| all.iter().map(part).collect());
    let listed: Vec<Part> = listed.flatten().ok_or_else(|| {
        let keys = Part::ALL.map(Part::key).join(", ");
        format!("{PARTS} isn't a list of {keys}")
    })?;
    let on: Flags = listed.iter().copied().collect();
    let twice = (1..listed.len()).any(|i| listed[..i].contains(&listed[i]));
    if twice {
        return Err(format!("{PARTS} has one twice"));
    }
    if !shows_something(on) {
        return Err(format!("{PARTS} needs one besides the label"));
    }
    Ok((on, Order::new(listed.into_iter().map(Part::key))))
}
