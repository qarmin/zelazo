use zelazo_ir::{Dimension, LayoutStyle, Node, Size};
use zelazo_layout::{EstimateMeasure, layout_window};
use zelazo_scene::{Op, build_scene};
use zelazo_theme::{Color, Theme};

fn sized(node: Node) -> Node {
    node.layout(LayoutStyle {
        size: Size {
            width: Dimension::Px(40.0),
            height: Dimension::Px(30.0),
        },
        ..LayoutStyle::default()
    })
}

fn alphas(op: &Op) -> Vec<u8> {
    match op {
        Op::Image { tint, .. } | Op::Video { tint, .. } | Op::Canvas { tint, .. } => vec![tint.a],
        Op::Gradient { stops, .. } => stops.iter().map(|stop| stop.a).collect(),
        other => panic!("not media or a gradient: {other:?}"),
    }
}

#[test]
fn an_opacity_above_fades_images_video_canvases_and_gradients() {
    let mut faded = Node::container("faded").with_children([
        sized(Node::image("logo", "logo.png")),
        sized(Node::video("camera", "camera-1")),
        sized(Node::canvas("plot", "plot")),
        sized(Node::gradient("sky", "color.accent", "color.surface", true)),
    ]);
    faded.style.effects.opacity = Some(50);
    let size = Size {
        width: 400.0,
        height: 300.0,
    };
    let layout = layout_window(&faded, size, &EstimateMeasure::default());
    let built = build_scene(&faded, &layout, &Theme::dark());
    let found: Vec<Vec<u8>> = built.list.commands.iter().map(|command| alphas(&command.op)).collect();
    assert_eq!(found, [vec![128], vec![128], vec![128], vec![128, 128]]);
    let reread: zelazo_scene::DisplayList = serde_json::from_str(&serde_json::to_string(&built.list).unwrap()).unwrap();
    assert_eq!(reread.commands, built.list.commands, "the tint survives the JSON form");
    let plain = Node::video("camera", "camera-1");
    let built = build_scene(
        &plain,
        &layout_window(&plain, size, &EstimateMeasure::default()),
        &Theme::dark(),
    );
    let Op::Video { tint, .. } = &built.list.commands[0].op else {
        panic!("not a video")
    };
    assert_eq!(*tint, Color::white());
}

#[test]
fn a_pixelated_video_node_asks_for_nearest_sampling() {
    let size = Size {
        width: 100.0,
        height: 100.0,
    };
    let sampling = |node: Node| {
        let built = build_scene(
            &node,
            &layout_window(&node, size, &EstimateMeasure::default()),
            &Theme::dark(),
        );
        let Op::Video { sampling, .. } = &built.list.commands[0].op else {
            panic!("not a video")
        };
        *sampling
    };
    let mut pixelated = sized(Node::video("camera", "camera-1"));
    pixelated.style = pixelated.style.pixelated();
    assert_eq!(sampling(pixelated), zelazo_ir::Sampling::Nearest);
    assert_eq!(
        sampling(sized(Node::video("camera", "camera-1"))),
        zelazo_ir::Sampling::Linear
    );
}

#[test]
fn an_image_node_takes_its_fit_from_the_style() {
    let size = Size {
        width: 100.0,
        height: 100.0,
    };
    let fit = |node: Node| {
        let built = build_scene(
            &node,
            &layout_window(&node, size, &EstimateMeasure::default()),
            &Theme::dark(),
        );
        let Op::Image { fit, .. } = &built.list.commands[0].op else {
            panic!("not an image")
        };
        *fit
    };
    let mut cropped = sized(Node::image("photo", "photo.png"));
    cropped.style = cropped.style.fit(zelazo_ir::MediaFit::Cover);
    assert_eq!(fit(cropped), zelazo_ir::MediaFit::Cover);
    assert_eq!(fit(sized(Node::image("photo", "photo.png"))), zelazo_ir::MediaFit::Fill);
}
