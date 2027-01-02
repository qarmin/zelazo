//! The line chart through the harness: series as polyline nodes inside the plot, round ticks, no diagnostics.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::Primitive;
use zelazo_test::{Harness, Selector};
use zelazo_theme::TextScale;
use zelazo_widgets::{Series, line_chart, sparkline};

struct Dashboard {
    series: Vec<Series>,
    width: f32,
}

impl App for Dashboard {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        Element::container("root").child(line_chart(cx, "load", "Load", &self.series, self.width, 260.0).build())
    }
}

fn dashboard(series: Vec<Series>) -> Dashboard {
    Dashboard { series, width: 480.0 }
}

fn sample() -> Vec<Series> {
    let wave = |phase: f64, scale: f64| -> Vec<(f64, f64)> {
        (0..=120)
            .map(|i| (f64::from(i), scale * (f64::from(i) / 12.0 + phase).sin() + scale))
            .collect()
    };
    vec![
        Series::new("cpu", "color.accent", wave(0.0, 40.0)),
        Series::new("io", "#ff2bd6", wave(1.5, 25.0)),
    ]
}

#[test]
fn every_series_is_a_polyline_inside_the_plot_with_round_ticks() {
    let mut h = Harness::new(dashboard(sample())).size(500, 280);
    h.assert_clean();
    let tree = h.tree().unwrap();
    let series = h.runtime().node().find(&"load-series-0".into()).unwrap().clone();
    let Primitive::Polyline(line) = &series.kind else {
        panic!("a series is a polyline")
    };
    assert_eq!(line.points.len(), 121);
    let plot = tree
        .nodes
        .iter()
        .find(|n| n.key.as_str() == "load-series-0")
        .unwrap()
        .rect;
    assert!(
        line.points
            .iter()
            .all(|[x, y]| *x >= 0.0 && *x <= plot.width && *y >= 0.0 && *y <= plot.height)
    );
    let labels: Vec<String> = (0..10)
        .filter_map(|i| h.text(&format!("load-tick-x-{i}-label")))
        .collect();
    assert_eq!(labels.first().map(String::as_str), Some("0"));
    assert_eq!(labels.last().map(String::as_str), Some("120"));
    let y_top = (0..10)
        .filter_map(|i| h.text(&format!("load-tick-y-{i}-label")))
        .next_back();
    assert_eq!(y_top.as_deref(), Some("80"));
}

#[test]
fn an_area_series_fills_down_to_the_bottom_of_the_plot_under_every_line() {
    let mut series = sample();
    series[0] = series[0].clone().area();
    let mut h = Harness::new(dashboard(series)).size(500, 280);
    h.assert_clean();
    let area = h.runtime().node().find(&"load-area-0".into()).unwrap().clone();
    let Primitive::Polyline(outline) = &area.kind else {
        panic!("an area is a polyline with a fill")
    };
    assert_eq!(
        outline.points.len(),
        121 + 2,
        "the line, then down and back along the bottom"
    );
    assert_eq!(outline.width, 0.0);
    let (list, _) = h.display_list().unwrap();
    let ops: Vec<&str> = list
        .commands
        .iter()
        .filter(|c| c.key.as_str().starts_with("load-area") || c.key.as_str().starts_with("load-series"))
        .map(|c| match c.op {
            zelazo_scene::Op::Polygon { .. } => "polygon",
            zelazo_scene::Op::Polyline { .. } => "line",
            _ => "other",
        })
        .collect();
    assert_eq!(
        ops,
        ["polygon", "line", "line"],
        "the area under both lines, and no outline of its own"
    );
}

struct Sales(Vec<zelazo_widgets::Bar>);

fn sales(values: &[f64]) -> Harness<Sales> {
    let days = ["Mon", "Tue", "Wed", "Thu", "Fri"];
    let bars = days
        .into_iter()
        .zip(values)
        .map(|(day, value)| zelazo_widgets::Bar::new(day, *value));
    Harness::new(Sales(bars.collect())).size(440, 260)
}

impl App for Sales {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        Element::container("root").child(zelazo_widgets::bar_chart(
            cx, "sales", "Sales", &self.0, "#3dff9a", 420.0, 240.0,
        ))
    }
}

#[test]
fn bars_rise_from_zero_to_their_values_on_round_ticks() {
    let mut h = sales(&[12.0, 30.0, 18.5, 0.0, 41.0]);
    h.assert_clean();
    let tree = h.tree().unwrap();
    let bar = |index: usize| {
        tree.nodes
            .iter()
            .find(|n| n.key.as_str() == format!("sales-bar-{index}"))
            .unwrap()
    };
    let (tue, fri) = (bar(1), bar(4));
    assert_eq!(fri.state.value, Some(zelazo_ir::Value::Number(41.0)));
    assert_eq!(fri.rect.bottom(), tue.rect.bottom(), "every bar stands on zero");
    assert!((tue.rect.height / fri.rect.height - 30.0 / 41.0).abs() < 0.02);
    assert_eq!(bar(3).rect.height, 0.0);
    let top = (0..10)
        .filter_map(|i| h.text(&format!("sales-tick-y-{i}-label")))
        .next_back();
    assert_eq!(top.as_deref(), Some("50"));
    assert_eq!(h.text("sales-value-2-label").as_deref(), Some("18.5"));
}

#[test]
fn a_bar_below_zero_hangs_from_the_line_the_others_stand_on() {
    let mut h = sales(&[10.0, -10.0, 0.0]);
    h.assert_clean();
    let [up, down] = ["sales-bar-0", "sales-bar-1"].map(|key| h.rect(key).unwrap());
    assert_eq!((down.y, down.height), (up.bottom(), up.height));
    let least = h.text("sales-tick-y-0-label");
    assert_eq!(least.as_deref(), Some("-10"));
    let mut h = sales(&[-3.0, -4.0]);
    h.assert_clean();
    assert!(h.rect("sales-bar-1").unwrap().height > h.rect("sales-bar-0").unwrap().height);
}

#[test]
fn a_line_of_very_small_or_very_large_numbers_is_drawn_and_labelled() {
    for (points, first) in [
        (vec![(0.0, 0.0), (1.0, 0.0004)], ["0", "0.0001"]),
        (vec![(1.7e18, 2.0e9), (1.7e18, 6.0e9)], ["2G", "3G"]),
        (vec![(0.0, f64::MIN), (1.0, f64::MAX)], ["", ""]),
    ] {
        let mut h = Harness::new(Dashboard {
            series: vec![Series::new("s", "color.accent", points)],
            width: 480.0,
        })
        .size(500, 280);
        h.tree().unwrap();
        let node = h.runtime().node().find(&"load-series-0".into()).unwrap().clone();
        let Primitive::Polyline(line) = &node.kind else {
            panic!("a series is a polyline")
        };
        assert_eq!(line.points.len(), 2);
        assert!(
            line.points.iter().flatten().all(|at| (0.0..=480.0).contains(at)),
            "{:?}",
            line.points
        );
        if !first[0].is_empty() {
            let labels = [0, 1].map(|tick| h.text(&format!("load-tick-y-{tick}-label")).unwrap());
            assert_eq!(labels, first);
            h.assert_clean();
        }
    }
}

#[test]
fn the_pointer_over_the_plot_shows_the_values_under_it_and_leaving_hides_them() {
    let mut h = Harness::new(dashboard(sample())).size(500, 280);
    assert!(h.rect("load-readout").is_err(), "nothing before the pointer comes");
    let plot = h.rect("load-series-0").unwrap();
    // x = 60 of 0..=120 is in the middle of the plot.
    h.hover(Selector::Point(plot.x + plot.width / 2.0, plot.y + 20.0))
        .unwrap();
    let text = h.text("load-readout-text").unwrap();
    assert!(text.starts_with("60: cpu "), "{text}");
    assert!(text.contains(", io "), "{text}");
    let line = h.rect("load-readout-line").unwrap();
    assert!((line.x - (plot.x + plot.width / 2.0)).abs() < 1.0);
    h.hover(Selector::Point(plot.x + plot.width / 4.0, plot.y + 20.0))
        .unwrap();
    assert!(
        h.text("load-readout-text").unwrap().starts_with("30: "),
        "moves with the pointer within the plot"
    );
    h.pointer_leave();
    assert!(h.rect("load-readout").is_err(), "gone with the pointer");
    h.assert_clean();
}

#[test]
fn the_values_under_the_pointer_take_more_lines_in_a_narrow_chart() {
    let mut h = Harness::new(Dashboard {
        series: sample(),
        width: 170.0,
    })
    .size(220, 280);
    let plot = h.rect("load-series-0").unwrap().center();
    h.hover(Selector::Point(plot.x, plot.y)).unwrap();
    let (around, text) = (h.rect("load-readout").unwrap(), h.rect("load-readout-text").unwrap());
    assert!(text.height > 20.0, "the text fits on one line: {text:?}");
    assert!(around.y + around.height >= text.y + text.height, "{around:?} {text:?}");
    h.assert_clean();
}

#[test]
fn a_finger_on_the_plot_reads_the_values_under_it_and_a_tap_there_is_no_error() {
    let mut h = Harness::new(dashboard(sample())).size(500, 280).drag_scrolls(true);
    let plot = h.rect("load-series-0").unwrap().center();
    h.hover(Selector::Point(plot.x, plot.y)).unwrap();
    h.press_down(Selector::Point(plot.x, plot.y)).unwrap();
    assert!(h.text("load-readout-text").unwrap().starts_with("60: "));
    h.release((plot.x, plot.y)).unwrap();
    assert_eq!(h.click("load-plot").unwrap(), None);
    assert!(h.tree().unwrap().nodes.iter().all(|node| !node.pressed));
    h.assert_clean();
}

struct Pages {
    chart: bool,
}

impl App for Pages {
    type Msg = bool;

    fn update(&mut self, chart: bool) -> Task<bool> {
        self.chart = chart;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<bool> {
        let page = if self.chart {
            line_chart(cx, "load", "Load", &sample(), 480.0, 260.0).build()
        } else {
            Element::text("other", "no chart here")
        };
        Element::container("root")
            .child(Element::container("switch").on_press(!self.chart))
            .child(page)
    }
}

#[test]
fn only_a_view_that_asks_where_the_pointer_is_follows_it() {
    let mut h = Harness::new(Pages { chart: true }).size(500, 320);
    h.tree().unwrap();
    assert!(h.runtime().view_reads_pointer());
    h.send(false);
    h.tree().unwrap();
    assert!(!h.runtime().view_reads_pointer(), "the page without the chart does not");
}

#[test]
fn the_labels_under_the_x_axis_stand_further_from_it_with_a_larger_text() {
    let mut h = Harness::new(dashboard(sample())).size(500, 280);
    let gap = |h: &mut Harness<Dashboard>| {
        let bottom = h.rect("load-series-0").unwrap().bottom();
        h.rect("load-tick-x-0").unwrap().y - bottom
    };
    let normal = gap(&mut h);
    h.set_text_scale(zelazo_theme::TextScale::new(2.0).unwrap());
    h.frame().unwrap();
    assert_eq!((normal, gap(&mut h)), (2.0, 4.0));
}

struct Drawn<F>(F);

impl<F: Fn(&ViewCx) -> Element<()> + 'static> App for Drawn<F> {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        Element::container("root").child((self.0)(cx))
    }
}

/// A live chart keeps its scale from the first reading on, and says its values in the words of the application.
#[test]
fn an_axis_that_covers_a_range_shows_it_whatever_the_data_and_its_labels_are_the_applications() {
    let mut h = Harness::new(Drawn(|cx: &ViewCx| {
        let series = [Series::new(
            "CPU",
            "color.accent",
            vec![(-2.0, 41.0), (-1.0, 44.0), (0.0, 43.0)],
        )];
        line_chart(cx, "load", "Load", &series, 480.0, 260.0)
            .x_covers(-60.0, 0.0)
            .y_covers(0.0, 100.0)
            .x_text(|seconds| format!("{seconds} s"))
            .y_text(|percent| format!("{percent:.0} per cent used"))
            .build()
    }))
    .size(500, 280);
    h.assert_clean();
    let labels = |h: &mut Harness<_>, axis: &str| -> Vec<String> {
        (0..20)
            .filter_map(|i| h.text(&format!("load-tick-{axis}-{i}-label")))
            .collect()
    };
    let (x, y) = (labels(&mut h, "x"), labels(&mut h, "y"));
    assert_eq!(
        (x.first().map(String::as_str), x.last().map(String::as_str)),
        (Some("-60 s"), Some("0 s"))
    );
    assert_eq!(
        (y.first().map(String::as_str), y.last().map(String::as_str)),
        (Some("0 per cent used"), Some("100 per cent used"))
    );
    let plot = h.rect("load-series-0").unwrap();
    h.hover(Selector::Point(plot.x + 5.0, plot.y + 20.0)).unwrap();
    assert_eq!(
        h.text("load-readout-text").as_deref(),
        Some("-2 s: CPU 41 per cent used")
    );
    h.assert_clean();
}

#[test]
fn bytes_have_round_ticks_in_a_binary_unit() {
    const MIB: f64 = 1024.0 * 1024.0;
    let mut h = Harness::new(Drawn(|cx: &ViewCx| {
        let series = [Series::new("Read", "color.accent", vec![(0.0, 0.0), (1.0, 37.5 * MIB)])];
        line_chart(cx, "load", "Load", &series, 480.0, 260.0)
            .y_in_bytes("/s")
            .build()
    }))
    .size(500, 280);
    let y: Vec<String> = (0..20)
        .filter_map(|i| h.text(&format!("load-tick-y-{i}-label")))
        .collect();
    assert_eq!(y, ["0 MiB/s", "10 MiB/s", "20 MiB/s", "30 MiB/s", "40 MiB/s"]);
    let plot = h.rect("load-series-0").unwrap();
    h.hover(Selector::Point(plot.x + plot.width - 5.0, plot.y + 20.0))
        .unwrap();
    assert_eq!(h.text("load-readout-text").as_deref(), Some("1: Read 37.5 MiB/s"));
    h.assert_clean();
}

#[test]
fn a_sparkline_stays_in_its_box_and_tells_its_last_reading() {
    for values in [vec![], vec![5.0], vec![0.0, 100.0, f64::NAN, 250.0, 30.0]] {
        let last = values.last().copied();
        let mut h = Harness::new(Drawn(move |_: &ViewCx| {
            sparkline("cpu", "CPU", values.clone(), "color.accent", Some((0.0, 100.0)))
                .width(72.0)
                .height(40.0)
        }))
        .size(100, 60);
        h.assert_clean();
        let node = h.runtime().node().find(&"cpu".into()).unwrap().clone();
        assert_eq!(node.state.value, last.map(zelazo_ir::Value::Number));
        let line = h.runtime().node().find(&"cpu-line".into()).unwrap().clone();
        let Primitive::Polyline(line) = &line.kind else {
            panic!("a polyline")
        };
        assert!(
            line.points.iter().flatten().all(|at| (0.0..=1.0).contains(at)),
            "{:?}",
            line.points
        );
    }
}

#[test]
fn a_sparkline_keeps_the_place_of_readings_that_are_missing() {
    let values = vec![f64::NAN, f64::NAN, f64::NAN, 50.0, 100.0];
    let h = Harness::new(Drawn(move |_: &ViewCx| {
        sparkline("cpu", "CPU", values.clone(), "color.accent", Some((0.0, 100.0)))
            .width(72.0)
            .height(40.0)
    }));
    let node = h.runtime().node().find(&"cpu-line".into()).unwrap().clone();
    let Primitive::Polyline(line) = &node.kind else {
        panic!("a polyline")
    };
    assert_eq!(line.points, [[0.75, 0.5], [1.0, 0.0]]);
}

#[test]
fn the_labels_beside_the_axis_fit_for_every_size_of_the_text() {
    let series = vec![Series::new("cpu", "color.accent", vec![(0.0, 0.0), (1.0, 100.0)])];
    for scale in [1.0, 1.25, 1.5, 2.0] {
        for text in ["100%", "MMWM", "W@W@W@W@W@"] {
            let chart = Labelled {
                series: series.clone(),
                text,
            };
            let mut h = Harness::new(chart).size(700, 500);
            h.set_text_scale(TextScale::new(scale).unwrap());
            h.assert_clean();
        }
    }
}

struct Labelled {
    series: Vec<Series>,
    text: &'static str,
}

impl App for Labelled {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let chart = line_chart(cx, "load", "Load", &self.series, 600.0, 400.0).y_text(|_| self.text.to_owned());
        Element::container("root").child(chart.build())
    }
}
