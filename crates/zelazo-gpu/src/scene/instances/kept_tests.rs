//! Quads kept from frame to frame must be the quads built from the whole list, and what is told to have changed
//! must be all a buffer that holds the last frame's quads needs.

use std::sync::Arc;

use zelazo_ir::NodeKey;
use zelazo_scene::{DisplayList, Part};
use zelazo_theme::Theme;

use super::{
    kept::{Changed, KeptQuads},
    tests::{Fake, WINDOW},
    *,
};

struct Random(u64);

impl Random {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % bound as u64) as usize
    }
}

fn random_command(random: &mut Random) -> Arc<Command> {
    let rect = Rect::new(
        random.below(260) as f32 - 40.0,
        random.below(140) as f32 - 30.0,
        10.0 + random.below(60) as f32,
        10.0 + random.below(30) as f32,
    );
    let color = Color::rgb(random.below(255) as u8, 80, 160);
    let op = match random.below(8) {
        0 | 1 => Op::Fill {
            rect,
            radii: zelazo_scene::Radii::all(3.0),
            color,
        },
        2 | 3 => Op::Text {
            ink: None,
            wrap: None,
            raster: zelazo_theme::TextRaster::PLAIN,
            placement: zelazo_ir::TextPlacement::default(),
            rect,
            text: ["a", "ab cd", "hello world", ""][random.below(4)].to_owned(),
            typography: Theme::dark().typography(&"type.body".into()).unwrap(),
            color,
            spans: Vec::new(),
            decoration: zelazo_ir::TextDecoration::NONE,
        },
        4 => Op::Image {
            rect,
            source: ["a", "b", "nope"][random.below(3)].to_owned(),
            fit: zelazo_ir::MediaFit::Fill,
            tint: Color::white(),
            sampling: zelazo_ir::Sampling::Linear,
        },
        5 => Op::Gradient {
            rect,
            radii: zelazo_scene::Radii::ZERO,
            stops: vec![color; 2 + random.below(3)],
            angle: 0.0,
            shape: zelazo_ir::GradientShape::Linear,
        },
        6 => Op::Polygon {
            points: vec![[rect.x, rect.y], [rect.right(), rect.y], [rect.x, rect.bottom()]],
            color,
            rect,
        },
        _ => Op::Stroke {
            rect,
            radii: zelazo_scene::Radii::all(2.0),
            width: 1.0,
            color,
        },
    };
    let clip = (random.below(4) == 0).then(|| Rect::new(0.0, 0.0, 120.0, 60.0));
    Arc::new(Command::new(NodeKey::new("node"), Part::Fill, clip, op))
}

#[test]
fn kept_quads_are_the_quads_of_the_whole_list_and_the_changed_ones_bring_a_buffer_up_to_them() {
    let text = SharedText::new();
    let (mut kept_some, mut all) = (0, 0);
    for seed in 1..=20_u64 {
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut commands: Vec<Arc<Command>> = (0..random.below(30)).map(|_| random_command(&mut random)).collect();
        let (mut kept, mut quads) = (KeptQuads::default(), Quads::default());
        // What a buffer on the GPU holds: written only where the update says something changed.
        let mut buffer: Vec<Instance> = Vec::new();
        let mut window = WINDOW;
        for step in 0..120 {
            for _ in 0..random.below(4) {
                let at = random.below(commands.len() + 1);
                match random.below(4) {
                    0 => commands.insert(at, random_command(&mut random)),
                    1 if at < commands.len() => drop(commands.remove(at)),
                    _ if at < commands.len() => commands[at] = random_command(&mut random),
                    _ => {}
                }
            }
            if random.below(40) == 0 {
                window.width = 150.0 + random.below(100) as f32;
            }
            if random.below(40) == 0 {
                kept.forget();
            }
            let list = DisplayList {
                commands: commands.clone(),
            };
            let mut fresh = Quads::default();
            let expected = build(&list, window, &text, &mut Fake { full: false }, &mut fresh).unwrap();
            let (stats, changed) = kept
                .update(&list, window, &text, &mut Fake { full: false }, &mut quads)
                .unwrap();
            let note = format!("seed {seed} step {step}");
            assert_eq!(quads.instances, fresh.instances, "{note}");
            assert_eq!(quads.textured, fresh.textured, "{note}");
            assert_eq!(stats, expected, "{note}");
            buffer.resize(quads.instances.len(), bytemuck::Zeroable::zeroed());
            match changed {
                Changed::All => {
                    buffer.clone_from(&quads.instances);
                    all += 1;
                }
                Changed::Ranges(ranges) => {
                    let mut last_end = 0;
                    for range in ranges {
                        assert!(range.start >= last_end && range.start <= range.end, "{note}: {range:?}");
                        last_end = range.end;
                        let (start, end) = (range.start as usize, range.end as usize);
                        buffer[start..end].copy_from_slice(&quads.instances[start..end]);
                    }
                    kept_some += 1;
                }
            }
            assert_eq!(
                buffer, fresh.instances,
                "{note}: the buffer after the changed quads were written"
            );
        }
    }
    assert!(
        kept_some > 20 * 100 && all < 20 * 20,
        "{kept_some} frames kept quads, {all} did not"
    );
}

#[test]
fn a_full_atlas_stops_the_update_and_the_next_one_builds_everything() {
    let text = SharedText::new();
    let mut random = Random(77);
    let typography = Theme::dark().typography(&"type.body".into()).unwrap();
    let label = Arc::new(Command::new(
        NodeKey::new("label"),
        Part::Fill,
        None,
        Op::Text {
            ink: None,
            wrap: None,
            raster: zelazo_theme::TextRaster::PLAIN,
            placement: zelazo_ir::TextPlacement::default(),
            rect: Rect::new(10.0, 10.0, 100.0, 20.0),
            text: "text".to_owned(),
            typography,
            color: Color::rgb(1, 2, 3),
            spans: Vec::new(),
            decoration: zelazo_ir::TextDecoration::NONE,
        },
    ));
    let list = DisplayList {
        commands: vec![random_command(&mut random), label, random_command(&mut random)],
    };
    let (mut kept, mut quads) = (KeptQuads::default(), Quads::default());
    kept.update(&list, WINDOW, &text, &mut Fake { full: false }, &mut quads)
        .unwrap();
    let mut longer = list.commands.clone();
    longer.insert(0, Arc::clone(&longer[1]));
    let longer = DisplayList { commands: longer };
    let failed = kept.update(&longer, WINDOW, &text, &mut Fake { full: true }, &mut quads);
    assert_eq!(failed.err(), Some(AtlasFull));
    kept.forget();
    let (_, changed) = kept
        .update(&longer, WINDOW, &text, &mut Fake { full: false }, &mut quads)
        .unwrap();
    assert_eq!(changed, Changed::All);
    let mut fresh = Quads::default();
    build(&longer, WINDOW, &text, &mut Fake { full: false }, &mut fresh).unwrap();
    assert_eq!(quads.instances, fresh.instances);
}
