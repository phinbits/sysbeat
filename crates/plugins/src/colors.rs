//! `"colors"` in `sysbeat.json`, which the settings file spells the same way.

use rune_json::Value;
use sysbeat_core::{Color, Coloring, Levels};

/// "none", a color, or a list of `[percent, color]`. `None` for anything else.
pub fn colors(json: &Value) -> Option<Coloring> {
    if let Some(text) = json.as_str() {
        let one = || Color::parse(text).map(Coloring::One);
        return (text == "none").then_some(Coloring::Plain).or_else(one);
    }
    let steps = json.as_array()?.iter().map(step);
    let steps: Vec<_> = steps.collect::<Option<_>>()?;
    Levels::new(&steps).map(Coloring::Levels)
}

/// What `colors` reads.
pub fn colors_json(coloring: Coloring) -> Value {
    match coloring {
        Coloring::Plain => "none".into(),
        Coloring::One(color) => color.spelled().into(),
        Coloring::Levels(levels) => {
            let step = |(from, color): &(u8, Color)| {
                Value::Array(vec![u64::from(*from).into(), color.spelled().into()])
            };
            Value::Array(levels.steps().iter().map(step).collect())
        }
    }
}

/// What a manifest suggests. Levels are percentages, so they need one.
pub(crate) fn suggested(json: &Value, percent: bool) -> Result<Coloring, String> {
    let Some(value) = json.get("colors") else {
        return Ok(Coloring::Plain);
    };
    let coloring = colors(value).ok_or("colors isn't a color or a list of [percent, color]")?;
    if !percent && matches!(coloring, Coloring::Levels(_)) {
        return Err("colors by level need percent".into());
    }
    Ok(coloring)
}

fn step(json: &Value) -> Option<(u8, Color)> {
    let [from, color] = json.as_array()? else {
        return None;
    };
    let from = u8::try_from(from.as_u64()?).ok()?;
    Some((from, Color::parse(color.as_str()?)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(json: &str) -> Option<Coloring> {
        colors(&rune_json::parse_owned(json).unwrap())
    }

    #[test]
    fn what_is_written_reads_back() {
        for json in [
            r#""none""#,
            r#""blue""#,
            r##""#0a0b0c""##,
            r##"[[0,"green"],[80,"#ff0000"]]"##,
        ] {
            let coloring = parse(json).unwrap();
            assert_eq!(colors(&colors_json(coloring)), Some(coloring), "{json}");
        }
    }

    #[test]
    fn unusable_values_are_refused() {
        let bad = [
            "1",
            "true",
            r#""mauve""#,
            "[]",
            r#"["red"]"#,
            r#"[[80]]"#,
            r#"[[300,"red"]]"#,
            r#"[[-1,"red"]]"#,
            r#"[[80,"red",1]]"#,
            r#"[[80,"red"],[80,"blue"]]"#,
        ];
        for json in bad {
            assert_eq!(parse(json), None, "{json}");
        }
    }

    #[test]
    fn levels_need_a_percentage() {
        let suggested =
            |json: &str, percent| suggested(&rune_json::parse_owned(json).unwrap(), percent);
        assert_eq!(suggested("{}", false), Ok(Coloring::Plain));
        assert!(suggested(r#"{"colors":"red"}"#, false).is_ok());
        assert!(suggested(r#"{"colors":[[80,"red"]]}"#, false).is_err());
        assert!(suggested(r#"{"colors":[[80,"red"]]}"#, true).is_ok());
        assert!(suggested(r#"{"colors":7}"#, true).is_err());
    }
}
