//! What stands round the plot of a line chart when there is little room for it: labels and names never lie over each
//! other.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{Series, line_chart};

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

fn overlapping(h: &mut Harness<impl App>, keys: impl Iterator<Item = String>) -> Vec<(String, String)> {
    let shown: Vec<_> = keys
        .filter_map(|key| h.rect(&key).ok().map(|rect| (key, rect)))
        .collect();
    let mut found = Vec::new();
    for (index, (key, rect)) in shown.iter().enumerate() {
        for (other, beside) in shown.iter().skip(index + 1) {
            let apart = rect.right() <= beside.x
                || beside.right() <= rect.x
                || rect.bottom() <= beside.y
                || beside.bottom() <= rect.y;
            if !apart {
                found.push((key.clone(), other.clone()));
            }
        }
    }
    found
}

#[test]
fn a_narrow_chart_leaves_out_labels_of_the_x_axis_instead_of_drawing_them_over_each_other() {
    for width in [130.0, 180.0, 260.0, 480.0] {
        let mut h = Harness::new(Drawn(move |cx: &ViewCx| {
            let series = [Series::new("CPU", "color.accent", vec![(-60.0, 41.0), (0.0, 43.0)])];
            line_chart(cx, "load", "Load", &series, width, 260.0)
                .x_text(|seconds| format!("{seconds} s"))
                .build()
        }))
        .size(500, 280);
        let labels = || (0..12).map(|tick| format!("load-tick-x-{tick}-label"));
        assert_eq!(overlapping(&mut h, labels()), [], "{width}");
        let shown: Vec<String> = labels().filter_map(|key| h.text(&key)).collect();
        assert!(shown.contains(&"0 s".to_owned()), "{width}: {shown:?}");
        assert_eq!(shown.len() == 7, width > 400.0, "{width}: {shown:?}");
        h.assert_clean();
    }
}

#[test]
fn a_legend_with_more_names_than_fit_beside_each_other_takes_more_lines_above_the_plot() {
    for width in [200.0, 320.0, 480.0] {
        let names = [
            "Package id 0",
            "Core 0",
            "Core 1",
            "Composite of the solid state drive",
            "Ambient",
            "SODIMM",
        ];
        let mut h = Harness::new(Drawn(move |cx: &ViewCx| {
            let series = names.map(|name| Series::new(name, "color.accent", vec![(0.0, 41.0), (1.0, 43.0)]));
            line_chart(cx, "load", "Load", &series, width, 260.0).build()
        }))
        .size(500, 280);
        let keys = || (0..names.len()).map(|index| format!("load-legend-{index}-name"));
        assert_eq!(overlapping(&mut h, keys()), [], "{width}");
        let plot = h.rect("load-series-0").unwrap();
        for key in keys() {
            let name = h.rect(&key).unwrap();
            assert!(
                name.bottom() <= plot.y && name.right() <= width,
                "{width}: {key} {name:?} {plot:?}"
            );
        }
        h.assert_clean();
    }
}
