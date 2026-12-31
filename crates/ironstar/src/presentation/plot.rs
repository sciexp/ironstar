//! Lines and points from the answer of a query.
//!
//! All have a numeric horizontal axis. Every axis is named by the description of the dataset,
//! with the unit that stands there.

use std::collections::HashMap;

use ironstar_run::{Column, Kind, Layout};
use serde_json::{Value, json};

use super::chart::{say, with_unit};
use super::chart_transformer::{
    ChartConfig, ChartTransformer, ChartType, QueryResult, TransformError,
};

/// For each column the end of its axis, so that figures beside each other have the same scale.
pub type Ends = HashMap<String, f64>;

/// The end of an axis that begins at zero, for each numeric column of these answers.
#[must_use]
pub fn common_ends<'a>(answers: impl IntoIterator<Item = &'a QueryResult>) -> Ends {
    let mut ends = Ends::new();
    for answer in answers {
        for (place, column) in answer.columns.iter().enumerate() {
            let values = answer
                .rows
                .iter()
                .filter_map(|row| row.get(place)?.as_f64());
            if let Some(largest) = values.reduce(f64::max) {
                let end = ends.entry(column.clone()).or_default();
                *end = end.max(round_up(largest));
            }
        }
    }
    ends
}

/// The next number at which an axis can end: 1, 1.5, 2, 2.5, 3, 4, 5, 6 or 8 times a power of ten.
fn round_up(value: f64) -> f64 {
    if value <= 0.0 {
        return 0.0;
    }
    let power = 10_f64.powf(value.log10().floor());
    [1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0]
        .map(|step| step * power)
        .into_iter()
        .find(|end| *end >= value)
        .unwrap_or(value)
}

/// The colors of the lines, in their order, and of points. Each has a contrast of 3 to 1 or more
/// on the light and on the dark surface, and the first two differ also for who confuses red and
/// green. The name of the upright axis says the same without the color.
const LINES: [&str; 3] = ["#2b8c80", "#c8683a", "#8c6bb8"];
const POINTS: &str = "#6f7885";

/// The first two lines differ also in their stroke, where both are in one grid.
const STROKES: [&str; 2] = ["solid", "dashed"];

/// How the lines of a kind are drawn in [`Bundles`], for the style of its name beside the figure.
#[must_use]
pub fn stroke(kind: Option<usize>) -> (&'static str, &'static str) {
    let Some(place) = kind else {
        return (POINTS, "solid");
    };
    let color = LINES.get(place % LINES.len());
    let stroke = STROKES.get(place % STROKES.len());
    (
        color.copied().unwrap_or(POINTS),
        stroke.copied().unwrap_or("solid"),
    )
}

/// One line for each value column, below each other in a grid of its own, because two units are
/// two scales. The horizontal axis is common to all.
pub struct Lines<'a> {
    pub layout: &'a Layout,
    pub ends: &'a Ends,
}

/// One value column against the other, a point for each row that has both.
pub struct Points<'a> {
    pub layout: &'a Layout,
    pub ends: &'a Ends,
}

/// One value column on a logarithmic axis, with a line for each value of the column `each`. The
/// lines of one value of the column `kind` look alike, and gray where there is one kind only.
///
/// A row without a value or with a zero, which has no place on this axis, breaks its line and leaves
/// a short stroke at the foot of the figure. At the pointer the figure says which of the two it is.
pub struct Bundles<'a> {
    pub layout: &'a Layout,
    pub ends: &'a Ends,
    /// The powers of ten between which the upright axis lies.
    pub decades: (i32, i32),
    pub kind: &'a str,
    pub each: &'a str,
    /// A column with a value of the whole kind on each day, drawn as one pale line for each kind.
    pub beside: Option<&'a str>,
    /// What the axes are called, across and upright. Without names they have only their numbers,
    /// for figures that stand beside a named one.
    pub names: Option<[&'a str; 2]>,
    /// How far the numbers on the horizontal axis lie apart.
    pub step: f64,
    pub shaded: Option<&'a Shaded>,
}

/// Days on which something was done to what is drawn, and the words for who does not see the figure.
pub struct Shaded {
    pub from: f64,
    pub to: f64,
    pub words: String,
}

/// The powers of ten that enclose the values of a column above zero.
#[must_use]
pub fn decades(answer: &QueryResult, column: &str) -> Option<(i32, i32)> {
    let place = answer.column_index(column)?;
    let values = || {
        let values = answer
            .rows
            .iter()
            .filter_map(|row| row.get(place)?.as_f64());
        values.filter(|value| *value > 0.0)
    };
    let (least, most) = (values().reduce(f64::min)?, values().reduce(f64::max)?);
    let mut powers = -300..=300;
    let end = powers.clone().find(|power| 10_f64.powi(*power) >= most)?;
    let start = powers.rfind(|power| 10_f64.powi(*power) <= least)?;
    Some((start, end))
}

impl ChartTransformer for Lines<'_> {
    fn transform(
        &self,
        result: &QueryResult,
        config: &ChartConfig,
    ) -> Result<Value, TransformError> {
        let pairs = pairs(result, config, ChartType::Line)?;
        let many = config.value_columns.len();
        let last = many.saturating_sub(1);
        // In percent of the height: what is left between the grids is for the name of an axis.
        let share = 88.0 / f64::from(u32::try_from(many).unwrap_or(u32::MAX));
        let grids = (0_u32..).take(many).map(|place| {
            json!({
                "left": 48, "right": 12,
                "top": format!("{}%", f64::from(place) * share + 9.0),
                "height": format!("{}%", share - 13.0)
            })
        });
        let x_axes = (0..many).map(|place| {
            let mut axis = self.axis(&config.category_column);
            say(&mut axis, "", "gridIndex", place.into());
            say(&mut axis, "", "splitLine", json!({ "show": false }));
            if place != last {
                say(&mut axis, "", "name", Value::Null);
                say(&mut axis, "", "axisLabel", json!({ "show": false }));
            }
            axis
        });
        let y_axes = config
            .value_columns
            .iter()
            .enumerate()
            .map(|(place, name)| {
                let mut axis = upright(self.axis(name));
                say(&mut axis, "", "gridIndex", place.into());
                axis
            });
        let series = config.value_columns.iter().zip(pairs).enumerate();
        let series = series.map(|(place, (name, pairs))| {
            json!({
                "name": name, "type": "line", "data": broken_at_gaps(pairs),
                "xAxisIndex": place, "yAxisIndex": place,
                "color": LINES.get(place % LINES.len()),
                "lineStyle": { "width": 1.5 }, "symbol": "circle", "symbolSize": 2.5,
                "showAllSymbol": true
            })
        });
        Ok(json!({
            "grid": grids.collect::<Vec<_>>(),
            "xAxis": x_axes.collect::<Vec<_>>(),
            "yAxis": y_axes.collect::<Vec<_>>(),
            "series": series.collect::<Vec<_>>(),
            "aria": in_words("Lines", self.layout, config, result),
            "axisPointer": { "link": [{ "xAxisIndex": "all" }] },
            "tooltip": { "trigger": "axis" },
            "animation": false
        }))
    }
}

impl ChartTransformer for Points<'_> {
    fn transform(
        &self,
        result: &QueryResult,
        config: &ChartConfig,
    ) -> Result<Value, TransformError> {
        let pairs = pairs(result, config, ChartType::Scatter)?;
        let ([name], [pairs]) = (config.value_columns.as_slice(), pairs.as_slice()) else {
            return Err(TransformError::TransformFailed(
                "a scatter chart needs exactly one value column".to_owned(),
            ));
        };
        let both: Vec<_> = pairs.iter().filter(|(_, y)| !y.is_null()).collect();
        Ok(json!({
            "grid": { "left": 48, "right": 16, "top": 32, "bottom": 44 },
            "xAxis": self.axis(&config.category_column),
            "yAxis": upright(self.axis(name)),
            "series": [{
                "name": name, "type": "scatter", "data": both,
                "color": POINTS, "symbolSize": 5, "itemStyle": { "opacity": 0.5 }
            }],
            "aria": in_words("Points", self.layout, config, result),
            "tooltip": { "trigger": "item" },
            "animation": false
        }))
    }
}

/// The lines of one figure, in the order in which they come: the kind, what the line is of, its rows.
type Strands<'a> = Vec<(&'a str, String, Vec<Vec<Value>>)>;

impl Bundles<'_> {
    fn strands<'a>(&self, result: &'a QueryResult) -> Result<Strands<'a>, TransformError> {
        let place = |name: &str| {
            let found = result.column_index(name);
            found.ok_or_else(|| TransformError::MissingColumn(name.to_owned()))
        };
        let (kind, each) = (place(self.kind)?, place(self.each)?);
        let mut strands = Strands::new();
        for row in &result.rows {
            let of = row.get(kind).and_then(Value::as_str).unwrap_or_default();
            let one = row.get(each).map(Value::to_string).unwrap_or_default();
            let there = strands
                .iter_mut()
                .find(|(kind, each, _)| *kind == of && *each == one);
            match there {
                Some((.., rows)) => rows.push(row.clone()),
                None => strands.push((of, one, vec![row.clone()])),
            }
        }
        Ok(strands)
    }

    /// The scale, and a second axis over it for the numbers beside it: ECharts writes the labels of
    /// a logarithmic axis in full, and 10000000 takes a third of a small figure.
    fn upright_axes(&self) -> [Value; 2] {
        let (least, most) = self.decades;
        let scale = json!({
            "type": "log", "min": 10_f64.powi(least), "max": 10_f64.powi(most), "show": false
        });
        let labels = (least..=most).map(|power| match power % 2 {
            0 => power_of_ten(power),
            _ => String::new(),
        });
        let mut numbers = json!({
            "type": "category", "position": "left", "boundaryGap": false,
            "data": labels.collect::<Vec<_>>(),
            "axisLabel": { "interval": 0 }, "axisTick": { "show": false },
            "splitLine": { "show": true, "interval": 0, "lineStyle": { "opacity": 0.4 } }
        });
        if let Some([_, name]) = self.names {
            say(&mut numbers, "", "name", name.into());
            numbers = upright(numbers);
        }
        [scale, numbers]
    }
}

/// A number without its fraction, with a comma between thousands.
#[must_use]
pub fn grouped(value: f64) -> String {
    let digits = format!("{value:.0}");
    let mut words = String::new();
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && (digits.len() - place).is_multiple_of(3) {
            words.push(',');
        }
        words.push(digit);
    }
    words
}

/// Each point with the words that stand for it at the pointer. A zero has words and no height.
fn in_a_bundle(points: Vec<Pair>) -> Vec<Value> {
    let measured: Vec<f64> = points.iter().map(|(x, _)| *x).collect();
    let point = |(x, value): Pair| match value.as_f64() {
        Some(count) if count > 0.0 => json!([x, count, grouped(count)]),
        Some(count) => json!([x, null, grouped(count)]),
        None if measured.contains(&x) => json!([x, null, "no count"]),
        None => json!([x, null, null]),
    };
    broken_at_gaps(points).into_iter().map(point).collect()
}

/// Tells ECharts which of the three in a point is which.
fn say_what_is_what(series: &mut Value) {
    say(
        series,
        "",
        "encode",
        json!({ "x": 0, "y": 1, "tooltip": 2 }),
    );
    let words = json!({ "name": "words", "type": "ordinal" });
    say(series, "", "dimensions", json!(["x", "y", words]));
}

fn power_of_ten(power: i32) -> String {
    let digits = power.to_string();
    let raised = digits.chars().map(|digit| match digit {
        '-' => '⁻',
        '1' => '¹',
        '2' => '²',
        '3' => '³',
        digit => digit
            .to_digit(10)
            .and_then(|digit| char::from_u32(0x2070 + digit))
            .unwrap_or(digit),
    });
    format!("10{}", raised.collect::<String>())
}

impl ChartTransformer for Bundles<'_> {
    fn transform(
        &self,
        result: &QueryResult,
        config: &ChartConfig,
    ) -> Result<Value, TransformError> {
        if config.value_columns.len() != 1 {
            return Err(TransformError::TransformFailed(
                "a chart of grouped lines needs exactly one value column".to_owned(),
            ));
        }
        // Asked first, because it says what is wrong with the answer as a whole.
        pairs(result, config, ChartType::Line)?;
        let strands = self.strands(result)?;
        let mut kinds: Vec<&str> = strands.iter().map(|(kind, ..)| *kind).collect();
        kinds.dedup();
        let foot = 10_f64.powi(self.decades.0);
        let has_none = |(_, value): &Pair| value.as_f64().is_none_or(|value| value <= 0.0);
        let mut without: Vec<(f64, &str)> = Vec::new();
        for (kind, _, rows) in &strands {
            let rows = QueryResult::new(result.columns.clone(), rows.clone());
            let points = pairs(&rows, config, ChartType::Line)?.swap_remove(0);
            for (x, _) in points.into_iter().filter(has_none) {
                if !without.contains(&(x, *kind)) {
                    without.push((x, *kind));
                }
            }
        }
        // Where several kinds have none on one day, their strokes stand beside each other.
        let aside = |x: f64, kind: &str| {
            let mut there = without.iter().filter(|(day, _)| *day == x);
            let many = there.clone().map(|_| 1.0).sum::<f64>();
            let before = there.by_ref().take_while(|(_, other)| *other != kind);
            let before = before.map(|_| 1.0).sum::<f64>();
            3.0 * (before - (many - 1.0) / 2.0)
        };
        let series = strands.iter().map(|(kind, each, rows)| {
            let place = kinds.iter().position(|known| known == kind);
            let (color, stroke) = stroke(place.filter(|_| kinds.len() > 1));
            let rows = QueryResult::new(result.columns.clone(), rows.clone());
            let points = pairs(&rows, config, ChartType::Line)?.swap_remove(0);
            let missing = points.iter().filter(|point| has_none(point));
            let missing: Vec<_> = missing
                .map(|(x, _)| json!({ "coord": [x, foot], "symbolOffset": [aside(*x, kind), -4] }))
                .collect();
            let mut series = json!({
                "name": format!("{kind}, {} {each}", self.each), "type": "line",
                "data": in_a_bundle(points), "color": color,
                "lineStyle": { "width": 1, "type": stroke },
                "symbol": "circle", "symbolSize": 2.5, "showAllSymbol": true
            });
            say_what_is_what(&mut series);
            if !missing.is_empty() {
                let marks = json!({
                    "data": missing, "symbol": "rect", "symbolSize": [2, 8],
                    "silent": true, "label": { "show": false }
                });
                say(&mut series, "", "markPoint", marks);
            }
            Ok(series)
        });
        let mut series = series.collect::<Result<Vec<_>, TransformError>>()?;
        let mut what = format!("{}, {} lines", kinds.join(" and "), series.len());
        if let Some(column) = self.beside {
            what = format!("{what} and {} pale ones ({column})", kinds.len());
            let config = ChartConfig {
                value_columns: vec![column.to_owned()],
                ..config.clone()
            };
            // Every line of a kind has the same values here, so the first is enough.
            for (place, one) in kinds.iter().enumerate() {
                let rows = strands.iter().find(|(kind, ..)| kind == one);
                let rows = rows.map(|(.., rows)| rows.clone()).unwrap_or_default();
                let rows = QueryResult::new(result.columns.clone(), rows);
                let points = pairs(&rows, &config, ChartType::Line)?.swap_remove(0);
                let (color, stroke) = stroke(Some(place));
                let mut line = json!({
                    "name": format!("{one}, {column}"), "type": "line", "z": 1,
                    "data": in_a_bundle(points), "color": color, "symbol": "none",
                    "lineStyle": { "width": 1, "type": stroke, "opacity": 0.7 }
                });
                say_what_is_what(&mut line);
                series.push(line);
            }
        }
        let mut x_axis = axis(self.layout, self.ends, &config.category_column);
        say(&mut x_axis, "", "splitLine", json!({ "show": false }));
        let x_column = &config.category_column;
        let mut pointer = json!({ "formatter": format!("{x_column} {{value}}") });
        let mut known = self.layout.columns.iter();
        if known.any(|known| known.name == *x_column && known.kind == Kind::WholeNumber) {
            say(&mut pointer, "", "precision", 0.into());
        }
        say(&mut x_axis, "", "axisPointer", json!({ "label": pointer }));
        say(&mut x_axis, "", "interval", self.step.into());
        let grid = if let Some([name, _]) = self.names {
            say(&mut x_axis, "", "name", name.into());
            json!({ "left": 48, "right": 12, "top": 32, "bottom": 44 })
        } else {
            say(&mut x_axis, "", "name", Value::Null);
            json!({ "left": 28, "right": 10, "top": 6, "bottom": 22 })
        };
        let mut words = in_words(&what, self.layout, config, result);
        if let (Some(shaded), Some(first)) = (self.shaded, series.first_mut()) {
            let Shaded {
                from,
                to,
                words: why,
            } = shaded;
            // Half a day on either side, so that a single day has a width.
            let area = json!({
                "silent": true, "itemStyle": { "color": POINTS, "opacity": 0.2 },
                "data": [[{ "xAxis": from - 0.5 }, { "xAxis": to + 0.5 }]]
            });
            say(first, "", "markArea", area);
            if let Some(Value::String(said)) = words.pointer_mut("/label/description") {
                said.push_str(&format!(" Shaded from {from} to {to}: {why}."));
            }
        }
        Ok(json!({
            "grid": grid,
            "xAxis": x_axis,
            "yAxis": self.upright_axes(),
            "series": series,
            "aria": words,
            "tooltip": { "trigger": "axis" },
            "animation": false
        }))
    }
}

impl Lines<'_> {
    fn axis(&self, column: &str) -> Value {
        axis(self.layout, self.ends, column)
    }
}

impl Points<'_> {
    fn axis(&self, column: &str) -> Value {
        axis(self.layout, self.ends, column)
    }
}

fn axis(layout: &Layout, ends: &Ends, column: &str) -> Value {
    json!({
        "type": "value", "min": 0, "max": ends.get(column),
        "name": named(layout, column), "nameLocation": "middle", "nameGap": 26,
        "interval": ends.get(column).map(|end| end / 4.0),
        "splitLine": { "lineStyle": { "opacity": 0.4 } }
    })
}

/// The name of an upright axis stands above it, where it is read without turning the head.
fn upright(mut axis: Value) -> Value {
    say(&mut axis, "", "nameLocation", "end".into());
    say(&mut axis, "", "nameGap", 10.into());
    say(
        &mut axis,
        "",
        "nameTextStyle",
        json!({ "align": "left", "padding": [0, 0, 0, -40] }),
    );
    if let Some(half) = axis.get("max").and_then(Value::as_f64).map(|end| end / 2.0) {
        say(&mut axis, "", "interval", half.into());
    }
    axis
}

fn named(layout: &Layout, column: &str) -> String {
    let known = layout.columns.iter().find(|known| known.name == column);
    known.map_or_else(|| column.to_owned(), |column: &Column| with_unit(column))
}

type Pair = (f64, Value);

/// For each value column its values with that of the horizontal axis. A row without the latter has
/// no place in the figure.
fn pairs(
    result: &QueryResult,
    config: &ChartConfig,
    kind: ChartType,
) -> Result<Vec<Vec<Pair>>, TransformError> {
    if config.chart_type != kind {
        return Err(TransformError::TransformFailed(format!(
            "this draws {kind:?} and not {:?}",
            config.chart_type
        )));
    }
    if result.is_empty() {
        return Err(TransformError::EmptyResult);
    }
    let place = |name: &String| {
        let found = result.column_index(name);
        found.ok_or_else(|| TransformError::MissingColumn(name.clone()))
    };
    let x = place(&config.category_column)?;
    let columns = config.value_columns.iter().map(|name| {
        let y = place(name)?;
        let pair = |row: &Vec<Value>| Some((row.get(x)?.as_f64()?, row.get(y)?.clone()));
        Ok(result.rows.iter().filter_map(pair).collect())
    });
    columns.collect()
}

/// A line joins neighbors, so where the step is more than three times the usual one it gets a
/// missing value between them.
fn broken_at_gaps(pairs: Vec<Pair>) -> Vec<Pair> {
    let mut steps: Vec<f64> = pairs.windows(2).filter_map(step).collect();
    steps.sort_by(f64::total_cmp);
    let usual = steps.get(steps.len() / 2).copied().unwrap_or(f64::INFINITY);
    let mut broken = Vec::with_capacity(pairs.len());
    for (place, pair) in pairs.iter().enumerate() {
        broken.push(pair.clone());
        if let Some(gap) = pairs.get(place..place + 2).and_then(step)
            && gap > 3.0 * usual
        {
            broken.push((pair.0 + gap / 2.0, Value::Null));
        }
    }
    broken
}

fn step(two: &[Pair]) -> Option<f64> {
    match two {
        [(one, _), (next, _)] => Some(next - one),
        _ => None,
    }
}

/// The figure for who does not see it: what is drawn, of how many rows, and from where to where.
fn in_words(what: &str, layout: &Layout, config: &ChartConfig, result: &QueryResult) -> Value {
    let range = |column: &String| {
        let place = result.column_index(column);
        let values = || {
            let rows = result.rows.iter();
            rows.filter_map(|row| row.get(place?)?.as_f64())
        };
        match (values().reduce(f64::min), values().reduce(f64::max)) {
            (Some(least), Some(most)) => {
                format!(" {} from {least} to {most}.", named(layout, column))
            }
            _ => format!(" {} has no value.", named(layout, column)),
        }
    };
    let columns = std::iter::once(&config.category_column).chain(&config.value_columns);
    let ranges: String = columns.map(range).collect();
    let words = format!(
        "{what} of {} by {}, {} rows.{ranges}",
        config.value_columns.join(" and "),
        config.category_column,
        result.row_count()
    );
    json!({ "enabled": true, "label": { "description": words } })
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "tests")]
mod tests {
    use super::*;
    use ironstar_run::InUnit;

    fn layout() -> Layout {
        let column = |name: &str, unit: &str| Column {
            name: name.to_owned(),
            kind: Kind::Decimal,
            unit: Some(InUnit::Unit(unit.to_owned())),
            meaning: "made up".to_owned(),
        };
        Layout {
            version: 1,
            columns: vec![column("day", "days"), column("a", "g"), column("b", "m")],
            key: vec!["day".to_owned()],
        }
    }

    fn answer() -> QueryResult {
        let rows = [
            (json!(0.0), json!(1.0), json!(7.0)),
            (json!(1.0), Value::Null, json!(8.0)),
            (json!(2.0), json!(3.0), json!(9.0)),
            (json!(9.0), json!(4.0), json!(12.0)),
        ];
        let rows = rows.map(|(day, a, b)| vec![day, a, b]);
        QueryResult::new(["day", "a", "b"].map(str::to_owned).into(), rows.into())
    }

    fn config(chart_type: ChartType, x: &str, ys: &[&str]) -> ChartConfig {
        ChartConfig {
            chart_type,
            title: None,
            category_column: x.to_owned(),
            value_columns: ys.iter().map(|y| (*y).to_owned()).collect(),
        }
    }

    #[test]
    fn a_line_breaks_at_a_missing_value_and_at_a_gap() {
        let (layout, answer) = (layout(), answer());
        let ends = common_ends([&answer]);
        let lines = Lines {
            layout: &layout,
            ends: &ends,
        };
        let config = config(ChartType::Line, "day", &["a", "b"]);
        let option = lines.transform(&answer, &config).expect("lines");
        let a = json!([[0.0, 1.0], [1.0, null], [2.0, 3.0], [5.5, null], [9.0, 4.0]]);
        assert_eq!(option["series"][0]["data"], a);
        assert_eq!(option["yAxis"][0]["name"], "a (g)");
        assert_eq!(option["yAxis"][1]["name"], "b (m)");
        assert_eq!(option["xAxis"][0]["name"], Value::Null);
        assert_eq!(option["xAxis"][1]["name"], "day (days)");
        assert_eq!(
            option["aria"]["label"]["description"],
            "Lines of a and b by day, 4 rows. day (days) from 0 to 9. a (g) from 1 to 4. b (m) from 7 to 12."
        );
    }

    #[test]
    fn a_bundle_has_a_line_for_each_bottle_and_a_mark_where_a_value_is_missing() {
        let layout = layout();
        let rows = [
            ("Ada", 1, 0.0, json!(20.0)),
            ("Ada", 1, 2.0, Value::Null),
            ("Ada", 2, 0.0, json!(3000.0)),
            ("Ada", 2, 2.0, json!(0.0)),
            ("Bob", 1, 0.0, json!(100_001.0)),
        ];
        let rows = rows.map(|(who, bottle, day, a)| {
            let b = if who == "Ada" { 50.0 } else { 60.0 };
            vec![json!(who), json!(bottle), json!(day), a, json!(b)]
        });
        let columns = ["who", "bottle", "day", "a", "b"].map(str::to_owned);
        let answer = QueryResult::new(columns.into(), rows.into());
        assert_eq!(decades(&answer, "a"), Some((1, 6)));
        let bundles = Bundles {
            layout: &layout,
            ends: &common_ends([&answer]),
            decades: (1, 6),
            kind: "who",
            each: "bottle",
            beside: Some("b"),
            names: Some(["Day", "Grams"]),
            step: 1.0,
            shaded: Some(&Shaded {
                from: 1.0,
                to: 2.0,
                words: "fed".to_owned(),
            }),
        };
        let config = config(ChartType::Line, "day", &["a"]);
        let option = bundles.transform(&answer, &config).expect("bundles");
        let series = option["series"].as_array().expect("series");
        let names: Vec<_> = series.iter().map(|one| &one["name"]).collect();
        assert_eq!(
            names,
            [
                "Ada, bottle 1",
                "Ada, bottle 2",
                "Bob, bottle 1",
                "Ada, b",
                "Bob, b"
            ]
        );
        assert_eq!(
            series[3]["data"],
            json!([[0.0, 50.0, "50"], [2.0, 50.0, "50"]])
        );
        assert_eq!(series[3]["color"], series[0]["color"]);
        assert_eq!(series[4]["lineStyle"]["type"], "dashed");
        assert_eq!(series[4]["symbol"], "none");
        assert_eq!(
            series[0]["data"],
            json!([[0.0, 20.0, "20"], [2.0, null, "no count"]])
        );
        // A mark at the foot of the axis, on the day without a value.
        assert_eq!(
            series[0]["markPoint"]["data"],
            json!([{ "coord": [2.0, 10.0], "symbolOffset": [0.0, -4] }])
        );
        // A zero has no place on the axis either, and is not a missing value.
        assert_eq!(
            series[1]["data"],
            json!([[0.0, 3000.0, "3,000"], [2.0, null, "0"]])
        );
        assert_eq!(
            series[1]["markPoint"]["data"],
            json!([{ "coord": [2.0, 10.0], "symbolOffset": [0.0, -4] }])
        );
        assert_eq!(series[2]["markPoint"], Value::Null);
        assert_eq!(series[0]["color"], series[1]["color"]);
        assert_ne!(series[0]["color"], series[2]["color"]);
        assert_eq!(series[2]["lineStyle"]["type"], "dashed");
        assert_eq!(option["yAxis"][0]["type"], "log");
        assert_eq!(option["yAxis"][0]["max"], 1_000_000.0);
        assert_eq!(
            option["yAxis"][1]["data"],
            json!(["", "10²", "", "10⁴", "", "10⁶"])
        );
        assert_eq!(option["yAxis"][1]["name"], "Grams");
        assert_eq!(option["xAxis"]["name"], "Day");
        assert_eq!(
            option["aria"]["label"]["description"],
            "Ada and Bob, 3 lines and 2 pale ones (b) of a by day, 5 rows. day (days) from 0 to 2. a (g) from 0 to 100001. Shaded from 1 to 2: fed."
        );
        let area = &series[0]["markArea"]["data"];
        assert_eq!(area, &json!([[{ "xAxis": 0.5 }, { "xAxis": 2.5 }]]));
    }

    #[test]
    fn strokes_of_two_kinds_on_one_day_do_not_cover_each_other() {
        let layout = layout();
        let rows = [("Ada", 1), ("Ada", 2), ("Bob", 1)]
            .map(|(who, bottle)| vec![json!(who), json!(bottle), json!(1.0), Value::Null]);
        let columns = ["who", "bottle", "day", "a"].map(str::to_owned);
        let answer = QueryResult::new(columns.into(), rows.into());
        let bundles = Bundles {
            layout: &layout,
            ends: &Ends::new(),
            decades: (1, 6),
            kind: "who",
            each: "bottle",
            beside: None,
            names: None,
            step: 1.0,
            shaded: None,
        };
        let config = config(ChartType::Line, "day", &["a"]);
        let option = bundles.transform(&answer, &config).expect("bundles");
        let aside = [0, 1, 2]
            .map(|line| option["series"][line]["markPoint"]["data"][0]["symbolOffset"][0].clone());
        assert_eq!(aside, [json!(-1.5), json!(-1.5), json!(1.5)]);
    }

    #[test]
    fn a_point_needs_both_values() {
        let (layout, answer) = (layout(), answer());
        let ends = common_ends([&answer]);
        let points = Points {
            layout: &layout,
            ends: &ends,
        };
        let config = config(ChartType::Scatter, "b", &["a"]);
        let option = points.transform(&answer, &config).expect("points");
        let data = json!([[7.0, 1.0], [9.0, 3.0], [12.0, 4.0]]);
        assert_eq!(option["series"][0]["data"], data);
        assert_eq!(option["xAxis"]["max"], 15.0);
    }

    #[test]
    fn figures_beside_each_other_end_at_the_same_value() {
        let one = QueryResult::new(vec!["a".to_owned()], vec![vec![json!(1.91)]]);
        let other = QueryResult::new(vec!["a".to_owned()], vec![vec![json!(225.55)]]);
        assert_eq!(common_ends([&one, &other])["a"], 250.0);
        assert_eq!(round_up(0.0), 0.0);
        assert_eq!(round_up(1.0), 1.0);
        assert_eq!(round_up(0.021), 0.025);
        assert_eq!(round_up(99.0), 100.0);
    }

    #[test]
    fn what_is_not_there_is_said() {
        let (layout, answer) = (layout(), answer());
        let ends = Ends::new();
        let lines = Lines {
            layout: &layout,
            ends: &ends,
        };
        let none = lines.transform(&answer, &config(ChartType::Line, "day", &["c"]));
        assert_eq!(
            none.expect_err("no c").to_string(),
            "missing required column: c"
        );
        let empty = QueryResult::new(answer.columns, Vec::new());
        let none = lines.transform(&empty, &config(ChartType::Line, "day", &["a"]));
        assert_eq!(none.expect_err("no rows").to_string(), "empty result set");
    }
}
