use std::sync::Arc;

use zelazo_layout::Rect;

use crate::{
    list::DisplayList,
    op::{Command, Op},
    transform::Similarity,
};

impl Op {
    /// The same drawing `factor` times larger, around the window's origin.
    #[must_use]
    pub fn scaled(&self, factor: f32) -> Self {
        self.transformed(Similarity::scaling(factor))
    }

    /// Box edges on whole pixels and a border a whole number of pixels wide; other drawings as they are.
    fn snapped(mut self) -> Self {
        match &mut self {
            Self::Stroke { rect, width, .. } => {
                *rect = snapped(*rect);
                *width = if *width > 0.0 { width.floor().max(1.0) } else { 0.0 };
            }
            Self::Fill { rect, .. }
            | Self::Gradient { rect, .. }
            | Self::Image { rect, .. }
            | Self::Video { rect, .. }
            | Self::Canvas { rect, .. }
            | Self::Backdrop { rect, .. } => *rect = snapped(*rect),
            Self::Shadow { .. }
            | Self::Text { .. }
            | Self::Polygon { .. }
            | Self::Polyline { .. }
            | Self::Turned { .. } => {}
        }
        self
    }
}

impl DisplayList {
    /// Gives every image the source `rename` returns for it, if any: a picture drawn at another size has another name.
    pub fn rename_images(&mut self, rename: impl Fn(&str) -> Option<String>) {
        for command in &mut self.commands {
            let Op::Image { source, .. } = &command.op else {
                continue;
            };
            let Some(renamed) = rename(source) else {
                continue;
            };
            let command = Arc::make_mut(command);
            if let Op::Image { source, .. } = &mut command.op {
                *source = renamed;
            }
            command.rehash();
        }
    }
}

/// Each edge rounded to the nearest pixel, so boxes that meet still meet; a box that had a size keeps a pixel of it.
fn snapped(rect: Rect) -> Rect {
    let edges = |start: f32, length: f32| {
        let (low, high) = (start.round(), (start + length).round());
        (low, if length > 0.0 { high.max(low + 1.0) } else { high })
    };
    let (left, right) = edges(rect.x, rect.width);
    let (top, bottom) = edges(rect.y, rect.height);
    Rect::new(left, top, right - left, bottom - top)
}

impl DisplayList {
    /// The list for a display with `factor` physical pixels per unit of layout. Text is shaped again at the
    /// larger size by whoever draws it, so glyphs are sharp and not stretched bitmaps. Edges of boxes, media and
    /// clips land on whole pixels and border widths are whole pixels (at least one), so a 1 px border at 1.5 is one
    /// sharp pixel, not one and a half soft ones; text, lines, polygons and shadows keep their fractions.
    #[must_use]
    pub fn scaled(&self, factor: f32) -> Self {
        if factor.to_bits() == 1.0_f32.to_bits() {
            return self.clone();
        }
        Self {
            commands: scaled_commands(&self.commands, factor),
        }
    }
}

impl DisplayList {
    /// The same drawing `x` pixels further right and `y` further down; by whole pixels it paints the same pixels.
    #[must_use]
    pub fn moved(&self, x: f32, y: f32) -> Self {
        Self {
            commands: moved_commands(&self.commands, Similarity { scale: 1.0, x, y }),
        }
    }
}

fn moved_commands(commands: &[Arc<Command>], by: Similarity) -> Vec<Arc<Command>> {
    let moved = commands.iter().map(|command| {
        let op = match &command.op {
            Op::Turned {
                angle,
                center,
                commands,
                ..
            } => {
                let (commands, center) = (moved_commands(commands, by), by.point(*center));
                Op::Turned {
                    rect: crate::turn::turned_rect(&commands, *angle, center),
                    angle: *angle,
                    center,
                    commands,
                }
            }
            op => op.transformed(by),
        };
        let clip = command.clip.map(|clip| by.rect(clip));
        Arc::new(Command::new(command.key.clone(), command.part, clip, op).rounded_clip(command.clip_radii))
    });
    moved.collect()
}

fn scaled_commands(commands: &[Arc<Command>], factor: f32) -> Vec<Arc<Command>> {
    commands.iter().map(|command| scaled_command(command, factor)).collect()
}

/// One command of `DisplayList::scaled`.
pub fn scaled_command(command: &Command, factor: f32) -> Arc<Command> {
    let op = match &command.op {
        Op::Turned {
            angle,
            center,
            commands,
            ..
        } => {
            let (commands, center) = (scaled_commands(commands, factor), center.map(|at| at * factor));
            Op::Turned {
                rect: crate::turn::turned_rect(&commands, *angle, center),
                angle: *angle,
                center,
                commands,
            }
        }
        op => op.scaled(factor).snapped(),
    };
    let clip = command.clip.map(|clip| snapped(Similarity::scaling(factor).rect(clip)));
    let mut scaled = Command::new(command.key.clone(), command.part, clip, op)
        .rounded_clip(command.clip_radii.map(|radius| radius * factor));
    scaled.moved = command.moved.as_ref().map(|moved| Arc::new(moved.scaled(factor)));
    Arc::new(scaled)
}

#[cfg(test)]
mod tests {
    use zelazo_ir::NodeKey;
    use zelazo_layout::Rect;
    use zelazo_theme::{Color, Shadow, Theme};

    use super::*;
    use crate::op::Part;

    #[test]
    fn scaling_multiplies_every_length_and_keeps_keys_parts_and_paint() {
        let typography = Theme::dark().typography(&"type.body".into()).unwrap();
        let shadow = Shadow {
            x: 1.0,
            y: 2.0,
            blur: 8.0,
            spread: 1.0,
            color: Color::rgba(0, 0, 0, 90),
        };
        let at = Rect::new(10.0, 20.0, 30.0, 40.0);
        let ops = [
            Op::Shadow {
                rect: at,
                radii: crate::Radii::all(4.0),
                shadow,
            },
            Op::Stroke {
                rect: at,
                radii: crate::Radii::all(4.0),
                width: 1.0,
                color: Color::rgb(1, 2, 3),
            },
            Op::Text {
                ink: None,
                wrap: None,
                raster: zelazo_theme::TextRaster::PLAIN,
                placement: zelazo_ir::TextPlacement::default(),
                rect: at,
                text: "two".to_owned(),
                typography: typography.clone(),
                color: Color::rgb(1, 2, 3),
                spans: Vec::new(),
                decoration: zelazo_ir::TextDecoration::NONE,
            },
            Op::Image {
                rect: at,
                source: "logo".to_owned(),
                fit: zelazo_ir::MediaFit::Fill,
                tint: Color::white(),
                sampling: zelazo_ir::Sampling::Linear,
            },
        ];
        let list: DisplayList = ops
            .into_iter()
            .map(|op| {
                Command::new(
                    NodeKey::new("n"),
                    Part::Content,
                    Some(Rect::new(0.0, 0.0, 50.0, 50.0)),
                    op,
                )
            })
            .collect();
        let doubled = list.scaled(2.0);
        let big = Rect::new(20.0, 40.0, 60.0, 80.0);
        for (before, after) in list.commands.iter().zip(&doubled.commands) {
            assert_eq!((&after.key, after.part), (&before.key, before.part));
            assert_eq!(after.clip, Some(Rect::new(0.0, 0.0, 100.0, 100.0)));
            assert_eq!(after.op.rect(), big);
            assert_ne!(after.hash, before.hash);
        }
        let Op::Shadow { radii, shadow, .. } = &doubled.commands[0].op else {
            panic!("a shadow")
        };
        assert_eq!(
            (radii.top_left, shadow.x, shadow.y, shadow.blur, shadow.spread),
            (8.0, 2.0, 4.0, 16.0, 2.0)
        );
        let Op::Stroke { width, .. } = &doubled.commands[1].op else {
            panic!("a stroke")
        };
        assert_eq!(*width, 2.0);
        let Op::Text { typography: scaled, .. } = &doubled.commands[2].op else {
            panic!("a text")
        };
        assert_eq!(
            (scaled.size, scaled.line_height),
            (typography.size * 2.0, typography.line_height * 2.0)
        );
        assert_eq!(scaled.family, typography.family);
        assert_eq!(list.scaled(1.0), list);
    }

    #[test]
    fn a_moved_list_draws_everything_a_whole_step_away_and_turns_about_the_moved_center() {
        let fill = |x| {
            let op = Op::Fill {
                rect: Rect::new(x, 5.0, 20.0, 10.0),
                radii: crate::Radii::ZERO,
                color: Color::rgb(1, 2, 3),
            };
            Command::new(NodeKey::new("n"), Part::Fill, Some(Rect::new(0.0, 0.0, 50.0, 50.0)), op)
        };
        let inside = vec![Arc::new(fill(10.0))];
        let center = [20.0, 10.0];
        let turned = Op::Turned {
            rect: crate::turn::turned_rect(&inside, 90.0, center),
            angle: 90.0,
            center,
            commands: inside,
        };
        let before = turned.rect();
        let list: DisplayList = [fill(3.5), Command::new(NodeKey::new("t"), Part::Content, None, turned)]
            .into_iter()
            .collect();
        let moved = list.moved(7.0, -2.0);
        assert_eq!(moved.commands[0].op.rect(), Rect::new(10.5, 3.0, 20.0, 10.0));
        assert_eq!(moved.commands[0].clip, Some(Rect::new(7.0, -2.0, 50.0, 50.0)));
        let Op::Turned { rect, center, .. } = &moved.commands[1].op else {
            panic!("a turned layer")
        };
        assert_eq!(*center, [27.0, 8.0]);
        assert_eq!(
            *rect,
            Rect::new(before.x + 7.0, before.y - 2.0, before.width, before.height)
        );
    }

    #[test]
    fn at_a_fractional_scale_box_edges_and_borders_land_on_whole_pixels() {
        let command = |rect, op: fn(Rect) -> Op| Command::new(NodeKey::new("n"), Part::Fill, Some(rect), op(rect));
        let fill = |rect| Op::Fill {
            rect,
            radii: crate::Radii::ZERO,
            color: Color::rgb(1, 2, 3),
        };
        let border = |rect| Op::Stroke {
            rect,
            radii: crate::Radii::ZERO,
            width: 1.0,
            color: Color::rgb(1, 2, 3),
        };
        let list: DisplayList = [
            command(Rect::new(10.3, 5.0, 20.0, 0.3), fill),
            command(Rect::new(30.3, 5.0, 7.0, 3.0), fill),
            command(Rect::new(10.3, 9.0, 27.0, 13.0), border),
        ]
        .into_iter()
        .collect();
        let scaled = list.scaled(1.5);
        let rects: Vec<Rect> = scaled.commands.iter().map(|command| command.op.rect()).collect();
        assert_eq!(
            rects,
            [
                Rect::new(15.0, 8.0, 30.0, 1.0),
                Rect::new(45.0, 8.0, 11.0, 4.0),
                Rect::new(15.0, 14.0, 41.0, 19.0)
            ],
            "the first box ends where the second starts; a sliver keeps a pixel"
        );
        assert_eq!(scaled.commands[0].clip, Some(rects[0]));
        let Op::Stroke { width, .. } = &scaled.commands[2].op else {
            panic!("a border")
        };
        assert_eq!(*width, 1.0, "a 1 px border at 1.5 is one whole pixel");
        let Op::Stroke { width, .. } = &list.scaled(2.5).commands[2].op else {
            panic!("a border")
        };
        assert_eq!(*width, 2.0);
    }
}
