//! Random boxes, shadows, lines, scaled pictures and rounded clips at any fraction of a pixel: a repaint of a region gives the bytes of
//! a full render, and what comes or goes stays inside the regions `diff` reports.

use zelazo_ir::{LineCap, MediaFit, NodeKey, Sampling};
use zelazo_layout::Rect;
use zelazo_raster_cpu::{CpuRenderer, Frame};
use zelazo_scene::{Command, Damage, DisplayList, MemoryAssets, Op, Part, Radii, Rgba8Image, diff, polyline_bounds};
use zelazo_text::SharedText;
use zelazo_theme::{Color, Shadow};

use crate::BACKGROUND;

const WIDTH: u32 = 203;
const HEIGHT: u32 = 157;
const PICTURES: [(&str, u32, u32); 4] = [
    ("small", 7, 5),
    ("icon", 32, 32),
    ("photo", 311, 173),
    ("wide", 1920, 40),
];

struct Random(u64);

impl Random {
    fn below(&mut self, bound: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % bound
    }

    fn one_of<T: Copy>(&mut self, choices: &[T]) -> T {
        let at = self.below(choices.len() as u64) as usize;
        *choices.get(at).expect("an index below the length")
    }

    /// Whole, half, thirds or any fraction, as scale factors give them.
    fn length(&mut self, from: i32, to: i32) -> f32 {
        let whole = from as f32 + self.below((to - from) as u64) as f32;
        whole
            + match self.below(4) {
                0 | 1 => 0.0,
                2 => 0.5,
                _ => self.below(1000) as f32 / 1000.0,
            }
    }

    fn rect(&mut self) -> Rect {
        Rect::new(
            self.length(-20, 200),
            self.length(-20, 150),
            self.length(1, 120),
            self.length(1, 100),
        )
    }

    fn color(&mut self) -> Color {
        let level = |random: &mut Self| random.below(256) as u8;
        let alpha = if self.below(2) == 0 {
            255
        } else {
            20 + self.below(230) as u8
        };
        Color::rgba(level(self), level(self), level(self), alpha)
    }

    fn op(&mut self) -> Op {
        let rect = self.rect();
        let radii = Radii::all(if self.below(3) == 0 { 0.0 } else { self.length(1, 20) });
        let color = self.color();
        match self.below(7) {
            5 | 6 => Op::Image {
                rect,
                source: self.one_of(&PICTURES).0.to_owned(),
                fit: self.one_of(&[MediaFit::Fill, MediaFit::Contain, MediaFit::Cover]),
                tint: if self.below(2) == 0 { Color::white() } else { color },
                sampling: self.one_of(&[Sampling::Linear, Sampling::Nearest]),
            },
            0 | 1 => Op::Fill { rect, radii, color },
            2 => Op::Stroke {
                rect,
                radii,
                width: 1.0 + self.below(4) as f32 * 0.5,
                color,
            },
            3 => Op::Shadow {
                rect,
                radii,
                shadow: Shadow {
                    x: self.length(-4, 4),
                    y: self.length(-4, 12),
                    blur: self.length(0, 30),
                    spread: self.length(-3, 5),
                    color,
                },
            },
            _ => {
                let points: Vec<[f32; 2]> = (0..2 + self.below(4))
                    .map(|_| [self.length(-10, 200), self.length(-10, 150)])
                    .collect();
                let width = 0.5 + self.below(12) as f32 * 0.5;
                Op::Polyline {
                    rect: polyline_bounds(&points, width),
                    points,
                    width,
                    closed: self.below(2) == 0,
                    breaks: vec![],
                    cap: LineCap::Round,
                    dash: None,
                    color,
                    turning: None,
                }
            }
        }
    }

    fn command(&mut self, index: usize) -> Command {
        let clip = (self.below(2) == 0).then(|| self.rect());
        let command = Command::new(NodeKey::new(format!("n{index}")), Part::Fill, clip, self.op());
        if clip.is_some() && self.below(2) == 0 {
            command.rounded_clip(Radii::all(self.length(1, 16)))
        } else {
            command
        }
    }
}

fn pictures() -> MemoryAssets {
    let mut random = Random(0x9A3_17E5);
    let mut assets = MemoryAssets::default();
    for (name, width, height) in PICTURES {
        let opaque = random.below(2) == 0;
        let data = (0..width * height)
            .flat_map(|_| {
                let [r, g, b, a] = (random.below(1 << 32) as u32).to_le_bytes();
                [r, g, b, if opaque { 255 } else { a }]
            })
            .collect();
        assets = assets.with(name, Rgba8Image { width, height, data });
    }
    assets
}

fn first_difference(a: &Frame, b: &Frame) -> Option<(u32, u32, [u8; 4], [u8; 4])> {
    (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
        .find_map(|(x, y)| {
            let (one, other) = (a.pixel(x, y)?, b.pixel(x, y)?);
            (one != other).then_some((x, y, one, other))
        })
}

#[test]
fn a_random_region_repaints_the_bytes_of_a_full_render() {
    let mut random = Random(0x5EED_1234_5678);
    let mut renderer = CpuRenderer::new(SharedText::new());
    let assets = pictures();
    let mut faults = Vec::new();
    for case in 0..1500 {
        let commands: Vec<Command> = (0..=random.below(4)).map(|i| random.command(i as usize)).collect();
        let list = DisplayList::from_iter(commands.clone());
        let full = renderer
            .render(&list, WIDTH, HEIGHT, BACKGROUND, &assets)
            .unwrap()
            .frame;
        let region = random.rect();
        let mut part = full.clone();
        renderer.repaint(&mut part, &list, &[region], BACKGROUND, &assets);
        if let Some(at) = first_difference(&part, &full) {
            faults.push(format!("case {case} region {region:?} at {at:?}: {commands:#?}"));
        }
    }
    assert!(
        faults.is_empty(),
        "{} faults, the shortest: {}",
        faults.len(),
        faults.iter().min_by_key(|f| f.len()).unwrap()
    );
}

#[test]
fn what_comes_or_goes_paints_only_inside_its_damage() {
    let mut random = Random(0xDA3A_6E5E_ED01);
    let mut renderer = CpuRenderer::new(SharedText::new());
    let assets = pictures();
    let mut faults = Vec::new();
    for case in 0..1500 {
        let commands: Vec<Command> = (0..2 + random.below(3)).map(|i| random.command(i as usize)).collect();
        let without = DisplayList::from_iter(commands.iter().skip(1).cloned());
        let with = DisplayList::from_iter(commands.clone());
        for (before, after) in [(&without, &with), (&with, &without)] {
            let Damage::Regions(regions) = diff(before, after).damage else {
                continue;
            };
            let mut frame = renderer
                .render(before, WIDTH, HEIGHT, BACKGROUND, &assets)
                .unwrap()
                .frame;
            let full = renderer
                .render(after, WIDTH, HEIGHT, BACKGROUND, &assets)
                .unwrap()
                .frame;
            renderer.repaint(&mut frame, after, &regions, BACKGROUND, &assets);
            if let Some(at) = first_difference(&frame, &full) {
                faults.push(format!("case {case} regions {regions:?} at {at:?}: {commands:#?}"));
            }
        }
    }
    assert!(
        faults.is_empty(),
        "{} faults, the shortest: {}",
        faults.len(),
        faults.iter().min_by_key(|f| f.len()).unwrap()
    );
}
