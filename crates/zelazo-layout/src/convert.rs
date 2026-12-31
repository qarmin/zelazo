use taffy::{
    geometry::{Line, Point, Rect, Size},
    style::{
        AlignContent, AlignItems, Dimension, Direction, Display, FlexDirection, FlexWrap, GridPlacement,
        GridTemplateComponent, LengthPercentage, LengthPercentageAuto, Overflow, Position, Style, TrackSizingFunction,
    },
    style_helpers::{auto, fr, length, line, max_content, min_content, span},
};
use zelazo_ir::{
    Align, Dimension as IrDimension, Display as IrDisplay, FlexDirection as IrDirection, GridPlace, Justify,
    LayoutStyle, Overflow as IrOverflow, Position as IrPosition, Track,
};

/// `fill_viewport` makes an unsized root take the window size, like a window content area does.
pub(crate) fn to_taffy(style: &LayoutStyle, fill_viewport: Option<zelazo_ir::Size<f32>>, from_right: bool) -> Style {
    let mut size = style.size;
    if let Some(viewport) = fill_viewport {
        if size.width == IrDimension::Auto {
            size.width = IrDimension::Px(viewport.width);
        }
        if size.height == IrDimension::Auto {
            size.height = IrDimension::Px(viewport.height);
        }
    }
    Style {
        display: display(style.display),
        overflow: Point {
            x: overflow(style.overflow_x),
            y: overflow(style.overflow_y),
        },
        position: position(style.position),
        inset: Rect {
            left: inset(style.inset.left),
            right: inset(style.inset.right),
            top: inset(style.inset.top),
            bottom: inset(style.inset.bottom),
        },
        size: dimensions(size),
        min_size: limits(style.min_size),
        max_size: limits(style.max_size),
        margin: Rect {
            left: LengthPercentageAuto::length(style.margin.left),
            right: LengthPercentageAuto::length(style.margin.right),
            top: LengthPercentageAuto::length(style.margin.top),
            bottom: LengthPercentageAuto::length(style.margin.bottom),
        },
        padding: Rect {
            left: LengthPercentage::length(style.padding.left),
            right: LengthPercentage::length(style.padding.right),
            top: LengthPercentage::length(style.padding.top),
            bottom: LengthPercentage::length(style.padding.bottom),
        },
        gap: Size {
            width: LengthPercentage::length(style.gap),
            height: LengthPercentage::length(style.gap),
        },
        align_items: align(style.align_items),
        align_self: style.align_self.map(align),
        justify_content: justify(style.justify),
        flex_direction: direction(style.direction),
        direction: across(style, from_right),
        flex_wrap: if style.wrap { FlexWrap::Wrap } else { FlexWrap::NoWrap },
        flex_basis: dimension(style.basis),
        flex_grow: style.grow,
        flex_shrink: style.shrink,
        grid_template_columns: style
            .grid
            .columns
            .iter()
            .map(|&t| GridTemplateComponent::Single(track(t)))
            .collect(),
        grid_template_rows: style
            .grid
            .rows
            .iter()
            .map(|&t| GridTemplateComponent::Single(track(t)))
            .collect(),
        grid_auto_rows: style.grid.auto_rows.iter().map(|&t| track(t)).collect(),
        grid_column: place(style.grid.column),
        grid_row: place(style.grid.row),
        aspect_ratio: style.aspect_ratio.filter(|ratio| *ratio > 0.0),
        ..Style::default()
    }
}

/// Where the children of a column start in an area that runs `from_right`. A row says it itself
/// (`FlexDirection::RowReverse`), and what scrolls sideways counts its offset from the left.
pub(crate) fn across(style: &LayoutStyle, from_right: bool) -> Direction {
    let column = matches!(style.direction, IrDirection::Column | IrDirection::ColumnReverse);
    let sideways = matches!(style.overflow_x, IrOverflow::Scroll | IrOverflow::ScrollHidden);
    if from_right && column && style.display == IrDisplay::Flex && !sideways {
        Direction::Rtl
    } else {
        Direction::Ltr
    }
}

fn dimensions(size: zelazo_ir::Size<IrDimension>) -> Size<Dimension> {
    Size {
        width: dimension(size.width),
        height: dimension(size.height),
    }
}

fn limits(size: zelazo_ir::Size<IrDimension>) -> Size<LengthPercentageAuto> {
    Size {
        width: limit(size.width),
        height: limit(size.height),
    }
}

fn limit(value: IrDimension) -> LengthPercentageAuto {
    match value {
        IrDimension::Px(px) => LengthPercentageAuto::length(px),
        IrDimension::Percent(percent) => LengthPercentageAuto::percent(percent / 100.0),
        _ => LengthPercentageAuto::auto(),
    }
}

/// `Percent(50.0)` means 50 percent; Taffy wants the fraction.
fn dimension(value: IrDimension) -> Dimension {
    match value {
        IrDimension::Px(px) => Dimension::length(px),
        IrDimension::Percent(percent) => Dimension::percent(percent / 100.0),
        _ => Dimension::auto(),
    }
}

fn inset(value: Option<f32>) -> LengthPercentageAuto {
    value.map_or_else(LengthPercentageAuto::auto, LengthPercentageAuto::length)
}

fn track(value: Track) -> TrackSizingFunction {
    match value {
        Track::Px(px) => length(px),
        Track::Percent(percent) => taffy::style_helpers::percent(percent / 100.0),
        Track::Fr(share) => fr(share),
        Track::MinContent => min_content(),
        Track::MaxContent => max_content(),
        _ => auto(),
    }
}

fn place(value: GridPlace) -> Line<GridPlacement> {
    Line {
        start: value.start.map_or_else(auto, line),
        end: if value.span > 1 { span(value.span) } else { auto() },
    }
}

fn display(value: IrDisplay) -> Display {
    match value {
        IrDisplay::Block => Display::Block,
        IrDisplay::Grid => Display::Grid,
        IrDisplay::Hidden => Display::None,
        _ => Display::Flex,
    }
}

fn direction(value: IrDirection) -> FlexDirection {
    match value {
        IrDirection::Column => FlexDirection::Column,
        IrDirection::RowReverse => FlexDirection::RowReverse,
        IrDirection::ColumnReverse => FlexDirection::ColumnReverse,
        _ => FlexDirection::Row,
    }
}

fn align(value: Align) -> AlignItems {
    match value {
        Align::Start => AlignItems::FLEX_START,
        Align::End => AlignItems::FLEX_END,
        Align::Center => AlignItems::CENTER,
        Align::Baseline => AlignItems::BASELINE,
        _ => AlignItems::STRETCH,
    }
}

fn justify(value: Justify) -> AlignContent {
    match value {
        Justify::End => AlignContent::FLEX_END,
        Justify::Center => AlignContent::CENTER,
        Justify::SpaceBetween => AlignContent::SPACE_BETWEEN,
        Justify::SpaceAround => AlignContent::SPACE_AROUND,
        Justify::SpaceEvenly => AlignContent::SPACE_EVENLY,
        _ => AlignContent::FLEX_START,
    }
}

fn position(value: IrPosition) -> Position {
    match value {
        IrPosition::Absolute => Position::Absolute,
        IrPosition::Fixed => Position::Fixed,
        _ => Position::Relative,
    }
}

fn overflow(value: IrOverflow) -> Overflow {
    match value {
        IrOverflow::Clip => Overflow::Hidden,
        IrOverflow::Scroll | IrOverflow::ScrollHidden => Overflow::Scroll,
        _ => Overflow::Visible,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_aspect_ratio_that_is_not_positive_is_none() {
        let ratio = |aspect_ratio| {
            to_taffy(
                &LayoutStyle {
                    aspect_ratio,
                    ..LayoutStyle::default()
                },
                None,
                false,
            )
            .aspect_ratio
        };
        assert_eq!(ratio(Some(1.5)), Some(1.5));
        assert_eq!(ratio(Some(0.0)), None);
        assert_eq!(ratio(Some(-2.0)), None);
        assert_eq!(ratio(None), None);
    }
}
