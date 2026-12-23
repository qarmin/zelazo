use std::{borrow::Cow, collections::HashMap, sync::Arc};

use rustc_hash::FxHashMap;
pub use zelazo_ir::BORDER_WIDTH;
use zelazo_ir::{
    BorderOpening, Code, Diagnostic, Diagnostics, FocusRing, Interaction, Node, NodeKey, NodePath, Primitive, Shown,
    Style, TextContent, Token, tokens::color,
};
use zelazo_layout::{Layout, NodeLayout, Rect};
use zelazo_theme::{Color, Motion, ResolvedStyle, Theme};

use crate::{
    fade::{Fade, inherited_fades},
    inherit::{TextStyle, inherited_text_styles},
    ink::{NoInk, TextInk},
    list::DisplayList,
    op::{Command, Op, Part, Turning, polyline_bounds},
    text_op::Defaults,
};

mod bars;
mod outline;
mod states;

pub use bars::{SCROLL_BAR_COLOR, SCROLL_BAR_IDLE_COLOR, SCROLL_BAR_MARGIN, SCROLL_BAR_THICKNESS, scroll_bar_look};
use bars::{add_scroll_bars, note_scroll_bars};
pub(crate) use bars::{bar_look, hover_chain, scroll_bar_commands};
use outline::{along_sides, open_at_top, radii_of, rounded_outline};
use states::{boxed_target, owner, with_interaction};

pub const FOCUS_RING_WIDTH: f32 = 2.0;

#[derive(Debug)]
pub struct Scene {
    pub list: DisplayList,
    pub diagnostics: Diagnostics,
    /// Nodes whose style moves between colors rather than jumping, for the [`crate::Animator`].
    pub motions: Arc<HashMap<NodeKey, Motion>>,
}

/// Turns a laid out tree into a display list with nothing hovered, pressed or focused.
pub fn build_scene(root: &Node, layout: &Layout, theme: &Theme) -> Scene {
    build_scene_with(root, layout, theme, &Interaction::default())
}

/// Turns a laid out tree into a display list. `layout` must come from `root`, or every node is reported as a mismatch.
/// Hover and pressed swap the colors of an interactive node for the theme's `-hover` and `-pressed` variants when the
/// theme defines them, and the focused node gets a focus ring; the tree itself never changes for either.
pub fn build_scene_with(root: &Node, layout: &Layout, theme: &Theme, interaction: &Interaction) -> Scene {
    build_scene_inked(root, layout, theme, interaction, &NoInk)
}

/// `build_scene_with` whose texts reach as far as `ink` finds their glyphs do.
pub fn build_scene_inked(
    root: &Node,
    layout: &Layout,
    theme: &Theme,
    interaction: &Interaction,
    ink: &dyn TextInk,
) -> Scene {
    let mut diagnostics = Diagnostics::default();
    let mut sources: Vec<&Node> = Vec::with_capacity(layout.nodes().len());
    root.visit_indexed(|node, _| sources.push(node));
    if !belongs_together(&sources, layout) {
        let message = format!(
            "the layout has {} nodes but the tree has {}, or their keys differ",
            layout.nodes().len(),
            sources.len()
        );
        diagnostics.push(
            Diagnostic::new(Code::LayoutMismatch, message)
                .hint("lay out the same tree you paint, after every change to it"),
        );
        return Scene {
            list: DisplayList::default(),
            diagnostics,
            motions: Arc::default(),
        };
    }
    let text_styles = inherited_text_styles(&sources, layout);
    let inherited = inherited_fades(&sources, layout, theme);
    let none = Fade::default();
    let mut commands = Vec::with_capacity(sources.len());
    let mut motions = HashMap::new();
    let mut bars_after: HashMap<usize, usize> = HashMap::new();
    let mut painter = Painter::new((theme, ink), interaction, &sources, layout.nodes());
    for placed in layout.paint_order() {
        if let (Some(source), Some(text_style)) = (sources.get(placed.index), text_styles.get(placed.index)) {
            let fade = inherited.get(placed.index).unwrap_or(&none);
            let own = painter.paint(source, text_style, placed, fade, &mut commands, &mut diagnostics);
            let motion = if own == Motion::None { fade.motion } else { own };
            if motion != Motion::None {
                motions.insert(placed.key.clone(), motion);
            }
            note_scroll_bars(layout, placed, commands.len(), &mut bars_after);
        }
    }
    add_scroll_bars(
        layout,
        theme,
        interaction.hover.as_ref(),
        (&bars_after, &inherited),
        &mut commands,
    );
    let commands = crate::turn::group_turned(commands, inherited.iter().any(|fade| fade.turn.is_some()));
    Scene {
        list: DisplayList { commands },
        diagnostics,
        motions: Arc::new(motions),
    }
}

pub(crate) fn belongs_together(sources: &[&Node], layout: &Layout) -> bool {
    sources.len() == layout.nodes().len()
        && sources
            .iter()
            .zip(layout.nodes())
            .all(|(source, placed)| source.key == placed.key)
}

/// Colors of an interactive, enabled node under the pointer: `color.accent` becomes `color.accent-hover` when defined.
/// Many nodes share a style, so one that resolves without problems is resolved once per scene.
struct Resolver<'t> {
    defaults: Defaults<'t>,
    known: FxHashMap<Style, ResolvedStyle>,
}

impl Resolver<'_> {
    fn resolve(&mut self, style: Cow<'_, Style>, node: &NodePath, found: &mut Diagnostics) -> ResolvedStyle {
        if let Some(resolved) = self.known.get(style.as_ref()) {
            return resolved.clone();
        }
        let (resolved, problems) = self.defaults.theme.resolve(&style, Some(node));
        if problems.is_empty() {
            self.known.insert(style.into_owned(), resolved.clone());
        } else {
            found.extend(problems);
        }
        resolved
    }
}

/// Only nodes that draw text or a mask resolve the inherited tokens, so a bad token of an ancestor is reported where it takes effect.
/// A text in a state names the default color, so that it can take that color's state variant.
fn effective_style<'s>(source: &'s Node, text_style: &TextStyle) -> Cow<'s, Style> {
    let foreground = || {
        text_style
            .foreground
            .clone()
            .or_else(|| (text_style.disabled || text_style.selected).then(|| Token::new(color::ON_SURFACE)))
    };
    match &source.kind {
        Primitive::Text(_) => Cow::Owned(Style {
            foreground: foreground(),
            typography: text_style.typography.clone(),
            ..source.style.clone()
        }),
        Primitive::Image(picture) if picture.is_mask() => Cow::Owned(Style {
            foreground: foreground(),
            ..source.style.clone()
        }),
        _ => Cow::Borrowed(&source.style),
    }
}

/// Paints nodes one at a time; styles that resolve without problems are resolved once for all of them.
pub(crate) struct Painter<'a> {
    resolver: Resolver<'a>,
    /// The resolvers of the themes subtrees name, made when a node first names one.
    nested: FxHashMap<Arc<str>, Resolver<'a>>,
    ink: &'a dyn TextInk,
    interaction: &'a Interaction,
    /// The whole tree, indexed like the layout: a part of a control looks up to the node it belongs to.
    sources: &'a [&'a Node],
    nodes: &'a [NodeLayout],
}

impl<'a> Painter<'a> {
    pub(crate) fn new(
        (theme, ink): (&'a Theme, &'a dyn TextInk),
        interaction: &'a Interaction,
        sources: &'a [&'a Node],
        nodes: &'a [NodeLayout],
    ) -> Self {
        Self {
            resolver: Resolver {
                defaults: Defaults::new(theme, ink),
                known: FxHashMap::default(),
            },
            nested: FxHashMap::default(),
            ink,
            interaction,
            sources,
            nodes,
        }
    }

    /// Adds the node's commands, their colors faded and their places moved by what reaches the node from above, and
    /// returns the node's own motion.
    pub(crate) fn paint(
        &mut self,
        source: &Node,
        text_style: &TextStyle,
        placed: &NodeLayout,
        fade: &Fade,
        commands: &mut Vec<Arc<Command>>,
        found: &mut Diagnostics,
    ) -> Motion {
        paint_node(source, text_style, placed, fade, self, commands, found)
    }
}

/// The box and corners of the first child of `placed`: what a `FocusRing::Mark` runs round.
fn mark_of(
    placed: &NodeLayout,
    (sources, nodes): (&[&Node], &[NodeLayout]),
    resolver: &mut Resolver<'_>,
    found: &mut Diagnostics,
) -> Option<(Rect, crate::Radii)> {
    let child = nodes
        .get(placed.index + 1)
        .filter(|child| child.parent == Some(placed.index))?;
    let source = sources.get(child.index)?;
    let style = resolver.resolve(Cow::Borrowed(&source.style), &child.path, found);
    let corners = (source.style.effects.corners.as_ref(), style.radius.unwrap_or(0.0));
    let radii = radii_of(corners, child.rect, resolver.defaults.theme, (&child.path, found));
    Some((child.rect, radii))
}

fn paint_node(
    source: &Node,
    text_style: &TextStyle,
    placed: &NodeLayout,
    fade: &Fade,
    painter: &mut Painter<'_>,
    commands: &mut Vec<Arc<Command>>,
    found: &mut Diagnostics,
) -> Motion {
    let Painter {
        resolver,
        nested,
        ink,
        interaction,
        sources,
        nodes,
    } = painter;
    let resolver = match &text_style.theme {
        None => resolver,
        Some(name) => {
            let window = resolver.defaults.theme;
            if let Some(theme) = window.nested(name) {
                nested.entry(Arc::clone(name)).or_insert_with(|| Resolver {
                    defaults: Defaults::new(theme, *ink),
                    known: FxHashMap::default(),
                })
            } else {
                found.push(
                    Diagnostic::new(Code::UnknownSubtreeTheme, format!("no theme {name} was registered"))
                        .at(&placed.path)
                        .hint("build the subtree with `ViewCx::themed`, which registers its theme"),
                );
                resolver
            }
        }
    };
    let theme = resolver.defaults.theme;
    if placed.visible_rect().is_none() {
        return Motion::None;
    }
    let target = boxed_target(source, placed, nodes, interaction);
    let own = (source, &placed.key, target);
    let state_of = if source.style.effects.part {
        owner(placed, sources, nodes).map_or(own, |(source, key)| (source, key, None))
    } else {
        own
    };
    let styled = with_interaction(
        effective_style(source, text_style),
        state_of,
        text_style,
        interaction,
        theme,
    );
    let style = resolver.resolve(styled, &placed.path, found);
    let rect = placed.rect;
    let corners = (source.style.effects.corners.as_ref(), style.radius.unwrap_or(0.0));
    let radii = radii_of(corners, rect, theme, (&placed.path, found));
    let border_width = source
        .style
        .effects
        .border_width
        .map_or(BORDER_WIDTH, |width| width.0.max(0.0));
    let opacity = fade.opacity;
    let clip = crate::turn::inner_clip(fade.clip(placed.clip), fade.turn.as_ref());
    // The round box moves with a moved subtree as the clips inside it do.
    let round = fade.round_clip.map(|(rect, radii)| match fade.clip(Some(rect)) {
        Some(moved) if moved != rect => (moved, radii.map(|radius| radius * fade.transform.scale)),
        _ => (rect, radii),
    });
    let clip_radii = crate::fade::clip_corners(clip, round);
    let mut push = |part: Part, op: Op| {
        let op = if fade.transform.is_identity() {
            op
        } else {
            op.transformed(fade.transform)
        };
        let mut command = Command::new(placed.key.clone(), part, clip, op).rounded_clip(clip_radii);
        if opacity < 1.0 {
            command.fade(opacity);
        }
        command.moved.clone_from(&fade.moved);
        command.turn.clone_from(&fade.turn);
        commands.push(Arc::new(command));
    };
    if let Some(shadow) = style.elevation.filter(|shadow| shadow.color.a > 0) {
        push(Part::Shadow, Op::Shadow { rect, radii, shadow });
    }
    if let Some(blur) = source
        .style
        .effects
        .backdrop_blur
        .map(|blur| blur.0)
        .filter(|blur| *blur > 0.0)
    {
        let op = Op::Backdrop {
            rect,
            radii,
            blur,
            tint: Color::white(),
        };
        push(Part::Backdrop, op);
    }
    if let Some(color) = style.fill {
        // A polyline's fill is the area its points enclose, not its box: an area chart, a pie slice, an arrow.
        match &source.kind {
            Primitive::Polyline(line) => {
                let points = line.placed([rect.x, rect.y], [rect.width, rect.height]);
                if points.len() >= 3 {
                    push(
                        Part::Fill,
                        Op::Polygon {
                            rect: polyline_bounds(&points, 0.0),
                            points,
                            color,
                        },
                    );
                }
            }
            _ => push(Part::Fill, Op::Fill { rect, radii, color }),
        }
    }
    let dash = source
        .style
        .effects
        .border_dash
        .map(|lengths| lengths.map(|length| length.0));
    let opening = source.style.effects.border_open;
    let sides = match opening {
        Some(BorderOpening::Sides { first, last }) if (last.index() + 1) % 4 != first.index() => {
            Some([first.index(), last.index()])
        }
        _ => None,
    };
    let gap = match opening {
        Some(BorderOpening::Gap { start, length }) => Some([start.0, length.0]),
        _ => None,
    };
    if let (Some(color), true) = (
        style.border.filter(|_| border_width > 0.0),
        dash.is_some() || gap.is_some() || sides.is_some(),
    ) {
        let points = match (sides, gap) {
            (Some(sides), _) => along_sides(rect, radii, border_width / 2.0, sides),
            (None, Some(gap)) => open_at_top(rounded_outline(rect, radii, border_width / 2.0), rect.x, gap),
            (None, None) => rounded_outline(rect, radii, border_width / 2.0),
        };
        push(
            Part::Border,
            Op::Polyline {
                rect: polyline_bounds(&points, border_width),
                points,
                width: border_width,
                closed: sides.is_none() && gap.is_none(),
                breaks: Vec::new(),
                cap: zelazo_ir::LineCap::Butt,
                dash,
                color,
                turning: None,
            },
        );
    } else if let Some(color) = style.border.filter(|_| border_width > 0.0) {
        push(
            Part::Border,
            Op::Stroke {
                rect,
                radii,
                width: border_width,
                color,
            },
        );
    }
    let ring_kind = source.style.effects.focus_ring.unwrap_or_default();
    let ring = ring_kind != FocusRing::Hidden;
    let focused = interaction.focus_visible
        && interaction
            .focus
            .as_ref()
            .is_some_and(|focus| *focus == placed.key || Some(focus) == target);
    if ring && theme.focus_ring.width > 0.0 && (focused || source.style.effects.shown == Some(Shown::Focused)) {
        let look = theme.focus_ring;
        let (target, target_radii) = match ring_kind {
            FocusRing::Mark => mark_of(placed, (sources, nodes), resolver, found).unwrap_or((rect, radii)),
            _ => (rect, radii),
        };
        // The line of a ring round a mark sits just outside it instead of on its border.
        let out = look.offset + if ring_kind == FocusRing::Mark { look.width } else { 0.0 };
        let radii = target_radii;
        let ring = Rect::new(
            target.x - out,
            target.y - out,
            target.width + 2.0 * out,
            target.height + 2.0 * out,
        );

        match theme.color(&Token::new(color::FOCUS_RING)) {
            Ok(color) => {
                push(
                    Part::Focus,
                    Op::Stroke {
                        rect: ring,
                        radii: radii.grown(out),
                        width: look.width,
                        color,
                    },
                );
                // A ring of the fill's own color (the accent on a primary button) cannot be seen, so a line of the
                // color for text on it runs just inside the ring.
                if style.fill == Some(color) {
                    match theme.color(&Token::new(color::ON_ACCENT)) {
                        Ok(inner) => push(
                            Part::FocusInner,
                            Op::Stroke {
                                rect: Rect::new(
                                    ring.x + look.width,
                                    ring.y + look.width,
                                    (ring.width - 2.0 * look.width).max(0.0),
                                    (ring.height - 2.0 * look.width).max(0.0),
                                ),
                                radii: radii.grown(out - look.width),
                                width: look.width,
                                color: inner,
                            },
                        ),
                        Err(problem) => found.push(problem.at(&placed.path)),
                    }
                }
            }
            Err(problem) => found.push(problem.at(&placed.path)),
        }
    }
    if let Some(op) = content_op(
        source,
        (rect, radii),
        &style,
        &resolver.defaults,
        found,
        (placed, text_style.direction),
    ) {
        push(Part::Content, op);
    }
    style.motion
}

fn content_op(
    source: &Node,
    (rect, radii): (Rect, crate::Radii),
    style: &zelazo_theme::ResolvedStyle,
    defaults: &Defaults<'_>,
    found: &mut Diagnostics,
    (placed, direction): (&NodeLayout, Option<zelazo_ir::WritingDirection>),
) -> Option<Op> {
    let theme = defaults.theme;
    match &source.kind {
        Primitive::Text(content) => {
            crate::text_op::text_op(source, content, rect, (style, defaults), (placed, found, direction))
        }
        Primitive::Image(picture) => Some(Op::Image {
            rect,
            source: picture.name().to_owned(),
            fit: source.style.effects.fit.unwrap_or_default(),
            tint: match style.foreground {
                Some(color) => color,
                None if picture.is_mask() => default_token(defaults.foreground(), placed, found)?,
                None => Color::white(),
            },
            sampling: source.style.effects.sampling.unwrap_or_default(),
        }),
        Primitive::Video(stream) => Some(Op::Video {
            rect,
            source: stream.clone(),
            fit: source.style.effects.fit.unwrap_or_default(),
            tint: Color::white(),
            sampling: source.style.effects.sampling.unwrap_or_default(),
        }),
        // Width 0 is a shape drawn only by its fill.
        Primitive::Polyline(line) if line.width <= 0.0 => None,
        Primitive::Polyline(line) => {
            let color = style
                .foreground
                .or_else(|| default_token(defaults.foreground(), placed, found))?;
            let points = line.placed([rect.x, rect.y], [rect.width, rect.height]);
            Some(Op::Polyline {
                rect: polyline_bounds(&points, line.width),
                points,
                width: line.width,
                closed: line.closed,
                breaks: line.breaks.clone(),
                cap: line.cap,
                dash: line.dash,
                color,
                turning: line.spin.map(|spin| Turning {
                    center: [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0],
                    width: rect.width,
                    spin,
                }),
            })
        }
        Primitive::Gradient(gradient) => {
            let tokens = std::iter::once(&gradient.from)
                .chain(&gradient.via)
                .chain([&gradient.to]);
            let stops = tokens
                .map(|token| default_token(theme.color(token), placed, found))
                .collect::<Option<Vec<_>>>()?;
            Some(Op::Gradient {
                rect,
                radii,
                stops,
                angle: gradient.angle_degrees(),
                shape: gradient.shape,
            })
        }
        Primitive::Canvas(source) => Some(Op::Canvas {
            rect,
            source: source.clone(),
            tint: Color::white(),
        }),
        _ => None,
    }
}

pub(crate) fn default_token<T>(
    result: Result<T, Diagnostic>,
    placed: &NodeLayout,
    found: &mut Diagnostics,
) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(problem) => {
            found.push(problem.at(&placed.path));
            None
        }
    }
}

/// A message id stands in for its text until translations are resolved.
pub(crate) fn text_of(content: &TextContent) -> Option<&str> {
    match content {
        TextContent::Literal(text) | TextContent::Message(text) => Some(text),
        _ => None,
    }
}
