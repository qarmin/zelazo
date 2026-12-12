use zelazo_app::ViewCx;
use zelazo_ir::{BORDER_WIDTH, Dimension, LayoutStyle, Size};

/// Rows a virtual widget builds before its first layout tells how tall it is: enough for a full-height window.
const FIRST_FRAME_HEIGHT: f32 = 1080.0;

/// How tall a virtual widget (`virtual_list`, `code_editor`) is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Height {
    /// It fills its parent and shows as many rows as the last layout gave it room for.
    #[default]
    Fill,
    Px(f32),
}

impl Height {
    /// The height rows are shown in, inside the border.
    pub(crate) fn inner(self, cx: &ViewCx, key: &str) -> f32 {
        let outer = match self {
            Self::Fill => cx.viewport(key).map_or(FIRST_FRAME_HEIGHT, |size| size.height),
            Self::Px(height) => height,
        };
        (outer - 2.0 * BORDER_WIDTH).max(0.0)
    }

    /// The widget's own size and flex: a fixed height does not shrink, a filling one grows into its parent and keeps
    /// room for at least `min_row` inside the border, so an unsized parent shows one row instead of nothing.
    pub(crate) fn layout(self, min_row: f32) -> LayoutStyle {
        let width = Dimension::Percent(100.0);
        match self {
            Self::Px(height) => LayoutStyle {
                size: Size {
                    width,
                    height: Dimension::Px(height),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            },
            Self::Fill => LayoutStyle {
                size: Size {
                    width,
                    height: Dimension::Auto,
                },
                min_size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(min_row + 2.0 * BORDER_WIDTH),
                },
                grow: 1.0,
                basis: Dimension::Px(0.0),
                ..LayoutStyle::default()
            },
        }
    }
}
