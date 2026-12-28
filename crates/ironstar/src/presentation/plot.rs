//! Lines and points from the answer of a query.
//!
//! Both have a numeric horizontal axis. Every axis is named by the description of the dataset,
//! with the unit that stands there.

use std::collections::HashMap;

use ironstar_run::{Column, Layout};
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
                "points need one column against another".to_owned(),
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
    use ironstar_run::{InUnit, Kind};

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
