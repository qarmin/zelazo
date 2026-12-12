use zelazo_ir::NodeKey;
use zelazo_layout::Rect;
use zelazo_scene::{Command, DisplayList, Op, Part, Radii};
use zelazo_theme::Color;

/// Pixels allowed to differ from the reference by more than `CORNER_TOLERANCE` in `corners`; the distance ramp the
/// renderers used before covering a corner by its area made 115 of them on Vulkan.
pub const CORNER_PIXELS: usize = 40;
pub const CORNER_TOLERANCE: u8 = 24;

/// Light boxes on a dark ground with round corners of radius 1 to half their width, at whole, quarter, half and other
/// pixel offsets: every corner pixel of a small radius, where an antialiasing ramp and the area differ most.
pub fn corners() -> DisplayList {
    let mut commands = Vec::new();
    for (row, offset) in [0.0_f32, 0.25, 0.5, 0.7].into_iter().enumerate() {
        let mut x = 2.0;
        for side in [6.0, 8.0, 9.0, 12.0, 16.0, 20.0, 24.0] {
            for radius in [1.0, 2.0, 4.0, side / 2.0] {
                if radius > side / 2.0 || x + side > 236.0 {
                    continue;
                }
                let rect = Rect::new(x + offset, 4.0 + row as f32 * 38.0 + offset, side, side + 6.0);
                commands.push(Command::new(
                    NodeKey::new(format!("box{}", commands.len())),
                    Part::Fill,
                    None,
                    Op::Fill {
                        rect,
                        radii: Radii::all(radius),
                        color: Color::rgb(230, 230, 240),
                    },
                ));
                x += side + 2.0;
            }
        }
    }
    DisplayList::from_iter(commands)
}
