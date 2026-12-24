//! Charts: an embedded data grid plus type and element options.

use serde::{Deserialize, Serialize};

use crate::style::{ColorRef, Fill, Line};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChartType {
    #[default]
    Column,
    StackedColumn,
    PercentColumn,
    Bar,
    StackedBar,
    PercentBar,
    Line,
    LineMarkers,
    StackedLine,
    Area,
    StackedArea,
    Pie,
    Doughnut,
    Scatter,
    Bubble,
    Radar,
    FilledRadar,
    Stock,
    Surface,
    Histogram,
    Pareto,
    BoxWhisker,
    Waterfall,
    Funnel,
    Treemap,
    Sunburst,
    /// A filled (choropleth) map of regions coloured by value, kept and drawn from its data; it
    /// is not offered in the chart menus (PowerPoint needs an online map service to make one).
    RegionMap,
    Combo,
}

impl ChartType {
    /// The Office 2016 (`chartEx`) types, offered after [`ChartType::MAIN`] in chart menus.
    pub const OFFICE_2016: [ChartType; 7] = [
        ChartType::Waterfall,
        ChartType::Funnel,
        ChartType::Histogram,
        ChartType::Pareto,
        ChartType::BoxWhisker,
        ChartType::Treemap,
        ChartType::Sunburst,
    ];

    /// Whether the type is saved as a `chartEx` part (with a plain chart as the fallback).
    pub fn is_chartex(self) -> bool {
        Self::OFFICE_2016.contains(&self) || self == ChartType::RegionMap
    }

    pub fn label(self) -> &'static str {
        match self {
            ChartType::Column => "Clustered Column",
            ChartType::StackedColumn => "Stacked Column",
            ChartType::PercentColumn => "100% Stacked Column",
            ChartType::Bar => "Clustered Bar",
            ChartType::StackedBar => "Stacked Bar",
            ChartType::PercentBar => "100% Stacked Bar",
            ChartType::Line => "Line",
            ChartType::LineMarkers => "Line with Markers",
            ChartType::StackedLine => "Stacked Line",
            ChartType::Area => "Area",
            ChartType::StackedArea => "Stacked Area",
            ChartType::Pie => "Pie",
            ChartType::Doughnut => "Doughnut",
            ChartType::Scatter => "Scatter",
            ChartType::Bubble => "Bubble",
            ChartType::Radar => "Radar",
            ChartType::FilledRadar => "Filled Radar",
            ChartType::Stock => "Stock",
            ChartType::Surface => "Surface",
            ChartType::Histogram => "Histogram",
            ChartType::Pareto => "Pareto",
            ChartType::BoxWhisker => "Box and Whisker",
            ChartType::Waterfall => "Waterfall",
            ChartType::Funnel => "Funnel",
            ChartType::Treemap => "Treemap",
            ChartType::Sunburst => "Sunburst",
            ChartType::RegionMap => "Map",
            ChartType::Combo => "Combo",
        }
    }
    pub fn horizontal(self) -> bool {
        matches!(self, ChartType::Bar | ChartType::StackedBar | ChartType::PercentBar | ChartType::Funnel)
    }
    pub fn stacked(self) -> bool {
        matches!(
            self,
            ChartType::StackedColumn
                | ChartType::StackedBar
                | ChartType::StackedLine
                | ChartType::StackedArea
                | ChartType::PercentColumn
                | ChartType::PercentBar
        )
    }
    pub fn percent(self) -> bool {
        matches!(self, ChartType::PercentColumn | ChartType::PercentBar)
    }
}

/// `c:trendlineType`: the six trendlines DrawingML charts store.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TrendlineType {
    Exp,
    #[default]
    Linear,
    Log,
    MovingAvg,
    Poly,
    Power,
}

impl TrendlineType {
    pub fn xml(self) -> &'static str {
        match self {
            TrendlineType::Exp => "exp",
            TrendlineType::Linear => "linear",
            TrendlineType::Log => "log",
            TrendlineType::MovingAvg => "movingAvg",
            TrendlineType::Poly => "poly",
            TrendlineType::Power => "power",
        }
    }
    pub fn from_xml(s: &str) -> Option<Self> {
        Some(match s {
            "exp" => TrendlineType::Exp,
            "linear" => TrendlineType::Linear,
            "log" => TrendlineType::Log,
            "movingAvg" => TrendlineType::MovingAvg,
            "poly" => TrendlineType::Poly,
            "power" => TrendlineType::Power,
            _ => return None,
        })
    }
}

/// One `c:trendline` on a series. Polynomials use `order` (2–6); moving averages use `period`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Trendline {
    pub kind: TrendlineType,
    /// `c:name`, when the file sets one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Polynomial order (`c:order`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<u32>,
    /// Moving-average period (`c:period`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub period: Option<u32>,
    /// Forecast forward and backward, in category units (`c:forward`, `c:backward`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forward: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backward: Option<f64>,
    /// Cross the value axis at this value (`c:intercept`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub intercept: Option<f64>,
    /// Show the equation (`c:dispEq`).
    pub disp_eq: bool,
    /// Show R² (`c:dispRSqr`).
    pub disp_r_sqr: bool,
}

impl Default for Trendline {
    fn default() -> Self {
        Trendline {
            kind: TrendlineType::Linear,
            name: None,
            order: None,
            period: None,
            forward: None,
            backward: None,
            intercept: None,
            disp_eq: false,
            disp_r_sqr: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Series {
    pub name: String,
    pub values: Vec<Option<f64>>,
    /// X values for scatter/bubble.
    pub x_values: Vec<Option<f64>>,
    pub sizes: Vec<Option<f64>>,
    pub fill: Option<Fill>,
    pub line: Option<Line>,
    /// Per-point fill overrides (pie slices).
    pub point_fills: Vec<(usize, Fill)>,
    pub data_labels: Option<bool>,
    pub smooth: bool,
    pub marker: Option<String>,
    /// Combo charts: this series' own type.
    pub kind: Option<ChartType>,
    pub secondary_axis: bool,
    /// The number format of the series' data labels (Excel code): the labels' own, else the
    /// source data's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number_format: Option<String>,
    /// Trendlines (`c:trendline`), in file order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub trendlines: Vec<Trendline>,
    /// `c:errBars` on the values (y bars; a bar chart's run along its value axis).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_bars: Option<ErrorBars>,
    /// Where the series' data lives (`c:f` formulas), as the file gave them.
    #[serde(skip_serializing_if = "SeriesRefs::is_empty")]
    pub refs: SeriesRefs,
}

/// The formulas (`c:f`) a series' data comes from, such as `Sheet1!$B$2:$B$5`. A writer uses the
/// ones given and makes up the rest for an embedded workbook laid out one series per column
/// (names in row 1, categories in column A). A caller that changes the data so that a given
/// range no longer covers it clears that formula.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SeriesRefs {
    /// `c:tx`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// `c:cat`, or a scatter or bubble series' `c:xVal`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub categories: Option<String>,
    /// `c:val` or `c:yVal`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub values: Option<String>,
    /// `c:bubbleSize`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sizes: Option<String>,
}

impl SeriesRefs {
    pub fn is_empty(&self) -> bool {
        *self == SeriesRefs::default()
    }
}

/// Error bars (`c:errBars`): how far each point's bar reaches below and above it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ErrorBars {
    /// `both`, `plus` or `minus`.
    pub bar_type: String,
    /// `fixedVal`, `percentage`, `stdDev`, `stdErr` or `cust`.
    pub val_type: String,
    pub value: f64,
    /// `cust`: the per-point plus and minus amounts.
    pub plus: Vec<Option<f64>>,
    pub minus: Vec<Option<f64>>,
    pub end_cap: bool,
}

impl Default for ErrorBars {
    fn default() -> Self {
        ErrorBars { bar_type: "both".into(), val_type: "fixedVal".into(), value: 1.0, plus: vec![], minus: vec![], end_cap: true }
    }
}

/// A chart's data table (`c:dTable`), independent of the chart legend.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ChartDataTable {
    pub show_keys: bool,
    pub horizontal_border: bool,
    pub vertical_border: bool,
    pub outline: bool,
}

impl Default for ChartDataTable {
    fn default() -> Self {
        Self { show_keys: true, horizontal_border: true, vertical_border: true, outline: true }
    }
}

fn is_zero_u16(v: &u16) -> bool {
    *v == 0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Chart {
    pub kind: ChartType,
    pub title: Option<String>,
    pub categories: Vec<String>,
    pub series: Vec<Series>,
    pub legend: Option<String>,
    /// `c:legend/c:overlay`: the legend is drawn over the plot instead of shrinking it.
    pub legend_overlay: bool,
    /// `c:legend/c:legendEntry`: entries whose text has its own size, weight or colour, over
    /// the legend's.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub legend_entries: Vec<LegendEntry>,
    /// Text size in points of the axis labels and legend (from their `c:txPr`, else the chart's);
    /// `None`: the file gives none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_size: Option<f64>,
    /// Title text size in points (its rich text or `c:txPr`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_size: Option<f64>,
    pub data_labels: bool,
    pub gridlines: bool,
    /// `c:minorGridlines` on the value axis: five to a major unit, between the major ones.
    pub minor_gridlines: bool,
    pub axis_titles: (Option<String>, Option<String>),
    /// Chart style number (1–48) and colour palette (`colorful1`, `monochrome3`…).
    pub style: u32,
    pub palette: String,
    pub plot_fill: Option<Fill>,
    pub chart_fill: Option<Fill>,
    pub text_color: Option<ColorRef>,
    pub hole_size: f64,
    pub gap_width: f64,
    pub overlap: f64,
    pub vary_colors: bool,
    pub y_min: Option<f64>,
    pub y_max: Option<f64>,
    /// The value axis' major unit, when the chart fixes it.
    pub y_major: Option<f64>,
    /// `c:scaling/c:logBase`: the value axis is logarithmic in this base (2–1000).
    pub y_log_base: Option<f64>,
    /// The value axis' number format (an Excel format code such as `#,##0` or `0.0%`).
    pub y_format: Option<String>,
    /// The value axis is deleted (`c:delete`): no labels, though gridlines may stay.
    pub y_hidden: bool,
    /// The category axis runs backwards (`c:orientation val="maxMin"`): right to left, or on a
    /// horizontal bar chart top to bottom (the default puts the first category at the bottom).
    pub cat_reversed: bool,
    /// A combo chart's secondary value axis: bounds, major unit and number format.
    pub y2_min: Option<f64>,
    pub y2_max: Option<f64>,
    pub y2_major: Option<f64>,
    pub y2_format: Option<String>,
    pub y2_hidden: bool,
    /// The number format of the category labels when the categories are numbers or dates
    /// (`c:cat/c:numRef`): the category axis' own format (`c:numFmt`), or, when it is linked to the
    /// source, the format of the category cells (`c:formatCode`). `None`: the file gives none or the
    /// categories are text; the labels are the raw `categories`. See [`Chart::category_label`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_format: Option<String>,
    /// Serial dates count from 1 January 1904 (`c:date1904`, a workbook saved with the 1904 date
    /// system) instead of 1900.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub date_1904: bool,
    /// The chart's language (`c:lang`, e.g. `ru-RU`): digit grouping and decimal mark.
    pub lang: Option<String>,
    /// A waterfall's total points (`cx:subtotals`): bars that stand on the axis and restart
    /// the running total, instead of floating.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub subtotals: Vec<usize>,
    /// Outer category levels of a treemap or sunburst, innermost first (the leaves' parents,
    /// then theirs…), each with one label per category. A blank label continues the one above it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub category_levels: Vec<Vec<String>>,
    /// Box and whisker quartiles by the inclusive method (QUARTILE.INC) instead of exclusive.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub inclusive_quartiles: bool,
    /// A stock chart's up/down bars (`c:upDownBars`): open-high-low-close, the box between
    /// the first and last series, hollow when the price rose.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub up_down_bars: bool,
    /// A histogram's bin count (`cx:binCount`); with neither this nor `bin_size` the bins are
    /// automatic (Scott's rule, as Excel does).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bin_count: Option<u32>,
    /// A histogram's bin width (`cx:binSize`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bin_size: Option<f64>,
    /// A chart's data table (`c:dTable`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_table: Option<ChartDataTable>,
    /// Pie/doughnut first slice angle in degrees clockwise from 12 o'clock (0–359).
    #[serde(skip_serializing_if = "is_zero_u16")]
    pub first_slice_angle: u16,
    /// A PivotChart's PivotTable reference (`c:pivotSource/c:name`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pivot_source: Option<String>,
    /// Original chart XML part kept for round-trip of unmodelled options.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
    /// The chart was too large to model: `raw` and `kept` are written back unchanged on save.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub verbatim: bool,
    /// Package parts the original chart still points at (embedded workbook, styles, drawings).
    /// The PPTX writer clears this before comparing modelled state. Native saves keep it too.
    #[serde(skip_serializing_if = "ChartKept::is_empty")]
    pub kept: ChartKept,
}

/// One legend entry's own text (`c:legendEntry/c:txPr`): what it sets wins over the legend's.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LegendEntry {
    /// The entry's place in the legend, from 0 (`c:idx`).
    pub idx: u32,
    /// Text size in points.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<ColorRef>,
}

/// One relationship of a chart part, with the target string as it was written.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartRel {
    pub id: String,
    pub rel_type: String,
    pub target: String,
    /// Absolute name of the part an internal relationship reaches (matches a `ChartPart::name`
    /// up to case); empty for external ones. The writer renames kept parts and uses this to
    /// point the relationship at the new name.
    pub part: String,
    pub external: bool,
}

/// A part reached from a chart (the workbook, a drawing, an image it uses).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartPart {
    /// Absolute part name (`ppt/embeddings/Workbook.xlsx`).
    pub name: String,
    pub content_type: String,
    /// Runtime bytes; older native files stored these inline in the manifest.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bytes: Vec<u8>,
    /// Native ZIP member while encoding/decoding. The native reader consumes this reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_entry: Option<String>,
}

/// Sidecar for an unchanged chart: relationships and the parts they reach.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ChartKept {
    pub rels: Vec<ChartRel>,
    pub parts: Vec<ChartPart>,
}

impl ChartKept {
    fn is_empty(&self) -> bool {
        self.rels.is_empty() && self.parts.is_empty()
    }
}

impl Default for Chart {
    fn default() -> Self {
        Chart {
            kind: ChartType::Column,
            title: Some("Chart Title".into()),
            categories: vec![],
            series: vec![],
            legend: Some("b".into()),
            legend_overlay: false,
            legend_entries: vec![],
            text_size: None,
            title_size: None,
            data_labels: false,
            gridlines: true,
            minor_gridlines: false,
            axis_titles: (None, None),
            style: 2,
            palette: "colorful1".into(),
            plot_fill: None,
            chart_fill: None,
            text_color: None,
            hole_size: 0.5,
            gap_width: 2.19,
            overlap: -0.27,
            vary_colors: false,
            y_min: None,
            y_max: None,
            y_major: None,
            y_log_base: None,
            y_format: None,
            y_hidden: false,
            cat_reversed: false,
            y2_min: None,
            y2_max: None,
            y2_major: None,
            y2_format: None,
            y2_hidden: false,
            category_format: None,
            date_1904: false,
            lang: None,
            subtotals: vec![],
            category_levels: vec![],
            inclusive_quartiles: false,
            up_down_bars: false,
            bin_count: None,
            bin_size: None,
            data_table: None,
            first_slice_angle: 0,
            pivot_source: None,
            raw: None,
            verbatim: false,
            kept: ChartKept::default(),
        }
    }
}

impl Chart {
    fn sample_treemap_sunburst(kind: ChartType) -> Self {
        let mut c = Chart {
            kind,
            categories: ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug"].iter().map(ToString::to_string).collect(),
            category_levels: vec![["Q1", "Q1", "Q1", "Q2", "Q2", "Q2", "Q3", "Q3"].iter().map(ToString::to_string).collect()],
            vary_colors: true,
            ..Default::default()
        };
        let v = [4.2, 2.8, 3.6, 4.7, 2.6, 4.1, 1.9, 3.0];
        c.series.push(Series { name: "Series 1".into(), values: v.iter().map(|x| Some(*x)).collect(), ..Default::default() });
        c
    }

    fn sample_observation_chart(kind: ChartType) -> Self {
        let obs = [12.0, 15.0, 17.0, 18.0, 21.0, 22.0, 22.0, 24.0, 25.0, 27.0, 28.0, 31.0, 33.0, 36.0, 41.0, 48.0];
        let n_series = if kind == ChartType::BoxWhisker { 2 } else { 1 };
        let categories = if kind == ChartType::BoxWhisker {
            (0..obs.len()).map(|i| if i % 2 == 0 { "Group A" } else { "Group B" }.to_string()).collect()
        } else {
            vec![]
        };
        let mut c =
            Chart { kind, categories, gridlines: true, legend: (kind == ChartType::BoxWhisker).then(|| "b".to_string()), ..Default::default() };
        for s in 0..n_series {
            c.series.push(Series {
                name: format!("Series {}", s + 1),
                values: obs.iter().map(|v| Some(v + s as f64 * 6.0)).collect(),
                ..Default::default()
            });
        }
        c
    }

    fn sample_stock() -> Self {
        let mut c = Chart {
            kind: ChartType::Stock,
            categories: ["Mon", "Tue", "Wed", "Thu", "Fri"].iter().map(ToString::to_string).collect(),
            ..Default::default()
        };
        let hlc = [("High", [55.0, 57.0, 57.0, 58.0, 58.0]), ("Low", [11.0, 12.0, 13.0, 11.0, 25.0]), ("Close", [25.0, 38.0, 50.0, 35.0, 43.0])];
        for (name, v) in hlc {
            c.series.push(Series { name: name.into(), values: v.iter().map(|x| Some(*x)).collect(), ..Default::default() });
        }
        c
    }

    /// The sample data a new chart starts with (our own numbers).
    pub fn sample(kind: ChartType) -> Self {
        if matches!(kind, ChartType::Treemap | ChartType::Sunburst) {
            return Self::sample_treemap_sunburst(kind);
        }
        if matches!(kind, ChartType::Histogram | ChartType::Pareto | ChartType::BoxWhisker) {
            return Self::sample_observation_chart(kind);
        }
        if kind == ChartType::Stock {
            return Self::sample_stock();
        }
        let cats = ["Q1", "Q2", "Q3", "Q4"];
        let data = [[4.2, 2.6, 2.1], [2.8, 4.1, 2.4], [3.6, 1.9, 3.3], [4.7, 3.0, 5.1]];
        let mut c = Chart { kind, categories: cats.iter().map(ToString::to_string).collect(), ..Default::default() };
        let n_series =
            if matches!(kind, ChartType::Pie | ChartType::Doughnut | ChartType::Funnel | ChartType::Waterfall | ChartType::Treemap) { 1 } else { 3 };
        for s in 0..n_series {
            c.series.push(Series {
                name: format!("Series {}", s + 1),
                values: data.iter().map(|row| row.get(s).copied()).collect(),
                x_values: if kind == ChartType::Scatter { (1..=4).map(|x| Some(x as f64)).collect() } else { vec![] },
                ..Default::default()
            });
        }
        c.vary_colors = n_series == 1;
        if kind == ChartType::Combo {
            // Columns with the last series as a line, as PowerPoint's combo starts.
            for (i, s) in c.series.iter_mut().enumerate() {
                s.kind = Some(if i + 1 == n_series { ChartType::Line } else { ChartType::Column });
            }
        }
        c
    }

    /// The label of category `i`: its number or date in the category format (`45292` with `mmm-yy`
    /// is "Jan-24"), else the category text as it is. `categories` keeps the cached text in memory.
    /// Rebuilding a mixed number/text cache writes the formatted labels as strings; a reload
    /// preserves those labels but cannot recover the original numeric serials.
    pub fn category_label(&self, i: usize) -> String {
        let raw = self.categories.get(i).map_or("", String::as_str);
        match (&self.category_format, raw.trim().parse::<f64>()) {
            (Some(code), Ok(v)) if v.is_finite() => crate::numfmt::format_dated(code, v, self.lang.as_deref(), self.date_1904),
            _ => raw.to_string(),
        }
    }

    /// Does series `s` show its data labels? The series' own `c:dLbls/c:showVal` wins — an
    /// explicit `false` hides them even when the chart-wide setting is on (#868).
    pub fn series_data_labels(&self, s: &Series) -> bool {
        s.data_labels.unwrap_or(self.data_labels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #868: a series' own label setting wins; an unset series takes the chart-wide one.
    #[test]
    fn series_data_labels_override_the_chart_wide_setting() {
        let mut c = Chart::sample(ChartType::Column);
        c.data_labels = false;
        let mut s = c.series[0].clone();
        assert!(!c.series_data_labels(&s), "unset series follows the chart");
        s.data_labels = Some(true);
        assert!(c.series_data_labels(&s), "a series that asks for labels gets them");
        c.data_labels = true;
        s.data_labels = Some(false);
        assert!(!c.series_data_labels(&s), "an explicit series false hides them anyway");
    }
}

/// Levels of hierarchy a chart may have (a hostile file cannot nest deeper).
pub const MAX_LEVELS: usize = 16;

pub mod chartex;
pub mod read;
pub mod write;
