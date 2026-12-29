//! What the checks of a screen find: each with its node, its numbers and what to do about it.

use std::fmt;

use serde::Serialize;
use zelazo_app::RenamedNode;
use zelazo_ir::{EventKind, Role, numberless, write_more};
use zelazo_theme::Color;

const MIB: f64 = 1024.0 * 1024.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LintLevel {
    /// Often meant (a long file name that ends in an ellipsis): told only when asked for (`DesignRules::with_advice`).
    Advice,
    /// Something a user cannot read or use, or work done for nothing.
    Fault,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DesignLint {
    /// An opaque node covers the window and this many visible nodes below it are still built, laid out and painted:
    /// a screen under a full-window sheet is better left out of the view.
    HiddenWork {
        cover: String,
        hidden: usize,
        first: String,
    },
    /// A pressable node (not inside another pressable one) is smaller than the rule in one direction.
    SmallTouchTarget { key: String, width: f32, height: f32 },
    /// Text whose color is too close to the one around its letters, in the frame as it is drawn now. Disabled controls
    /// are left out, as WCAG does, and so is text over a picture, which has no one color under it.
    LowContrast {
        key: String,
        #[serde(serialize_with = "color_text")]
        ink: Color,
        #[serde(serialize_with = "color_text")]
        ground: Color,
        ratio: f64,
        needed: f64,
        /// The node whose `opacity` makes the text faint, when it could be read without it.
        faded_by: Option<String>,
    },
    /// A picture of at least twice as many pixels in both directions as it is drawn with, in physical pixels: every
    /// one is decoded and kept in memory. Decode it smaller, or store a smaller file.
    OversizedPicture {
        key: String,
        source: String,
        size: (u32, u32),
        drawn: (u32, u32),
        /// Bytes kept beyond what the drawn size needs.
        wasted: usize,
    },
    /// A picture or a film drawn wider or higher than its own shape: circles become eggs.
    StretchedPicture {
        key: String,
        source: String,
        size: (u32, u32),
        drawn: (u32, u32),
    },
    /// A picture drawn over at least twice as many physical pixels as it has, in both directions.
    BlurredPicture {
        key: String,
        source: String,
        size: (u32, u32),
        drawn: (u32, u32),
    },
    /// Letters of a text are cut off where no scrolling brings them back: by the text's own box, by a box above it that
    /// clips, or by the window.
    CutText {
        key: String,
        text: String,
        /// The ink of the text.
        size: (f32, f32),
        /// How much of it is cut off, across and down.
        across: f32,
        down: f32,
        /// What cuts it: the node itself, one above it, or the window when `None`.
        by: Option<String>,
        /// It is in a row or a header of a table, whose columns a user makes narrower.
        in_table: bool,
    },
    /// Lines of a text that shows only its first one, with nothing that says there are more.
    LinesLeftOut { key: String, text: String, lines: usize },
    /// A text in so little room that a word goes on in the next line without a hyphen: a column squeezed by what is
    /// beside it. An address or another long run without a space is left out, since it fits nowhere.
    BrokenWord {
        key: String,
        word: String,
        /// The width the text has.
        room: f32,
    },
    /// A text ends in an ellipsis and no tooltip of it or of what it is in says the whole.
    ShortenedText {
        key: String,
        text: String,
        /// Characters shown, of `whole`.
        shown: usize,
        whole: usize,
        in_table: bool,
    },
    /// The letters of two texts are drawn over each other.
    OverlappingText {
        key: String,
        text: String,
        under: String,
        under_text: String,
        shared: (f32, f32),
    },
    /// A control that no scrolling brings into sight, or only a part too small to use.
    OutOfReach {
        key: String,
        /// The share of it that can be seen, 0 for none.
        seen: f32,
        by: Option<String>,
    },
    /// Something without a width or a height: a control nothing can press, a progress bar or a line nobody sees.
    NoSize {
        key: String,
        role: Role,
        /// It does something when it is pressed.
        control: bool,
        width: f32,
        height: f32,
    },
    /// A control under something else of the same layer wherever it is pressed.
    CoveredControl { key: String, by: String },
    /// A popup or dialog that is larger than the window and does not scroll what the window cuts.
    LargerThanWindow {
        key: String,
        size: (f32, f32),
        window: (f32, f32),
    },
    /// A box that should scroll but has no limit of its own: it is as long as its content and is cut where that
    /// leaves the window.
    UnboundedScroll {
        key: String,
        length: f32,
        /// How much of it is out of reach.
        lost: f32,
        by: Option<String>,
        /// The boxes around it that are as long as what is in them because they have no `min_size`, the outermost first.
        grown: Vec<String>,
        /// Controls and texts beside it that are out of reach only because of it, not told of one by one.
        pushed_out: usize,
    },
    /// A box that scrolls what it has no room for though the window has room: a box around it does not grow.
    SqueezedScroll {
        key: String,
        /// How high it is, and what is in it.
        room: f32,
        content: f32,
        /// The box that leaves room empty, how much, and the one in it that does not take it.
        inside: String,
        empty: f32,
        still: String,
    },
    /// A box that reaches past what cuts it, with several texts and controls in it that are cut off only because of that.
    CutBox {
        key: String,
        /// How much of it is out of reach.
        lost: f32,
        by: Option<String>,
        cut: usize,
        first: String,
    },
    /// A box that scrolls inside another that scrolls the same way: the wheel moves now one, now the other.
    NestedScroll { key: String, inside: String },
    /// A node that comes back under another key when it is used, or again and again by itself: to the framework it is
    /// a new one each time.
    ChangingKey {
        /// The key it has now.
        key: String,
        was: String,
        times: u32,
        message: String,
        /// The event of the node itself that did it; `None` when the application did it by itself.
        used: Option<EventKind>,
        /// It or something in it can have the focus.
        focusable: bool,
    },
    /// Children built, laid out and kept though nearly all of them are out of sight.
    UnseenChildren {
        key: String,
        children: usize,
        in_sight: usize,
    },
}

impl From<RenamedNode> for DesignLint {
    fn from(node: RenamedNode) -> Self {
        Self::ChangingKey {
            key: node.now.to_string(),
            was: node.was.to_string(),
            times: node.times,
            message: node.message,
            used: node.used,
            focusable: node.focusable,
        }
    }
}

pub(super) type Shape = (std::mem::Discriminant<DesignLint>, String);

#[expect(clippy::trivially_copy_pass_by_ref, reason = "the signature serde calls")]
fn color_text<S: serde::Serializer>(color: &Color, out: S) -> Result<S::Ok, S::Error> {
    out.collect_str(color)
}

fn cutter(by: Option<&str>) -> &str {
    by.unwrap_or("the window")
}

impl DesignLint {
    /// Its kind and the key without the numbers in it.
    pub(super) fn shape(&self) -> Shape {
        (std::mem::discriminant(self), numberless(self.key()))
    }

    /// The node it is about: the covering one for `HiddenWork`.
    pub fn key(&self) -> &str {
        match self {
            Self::HiddenWork { cover: key, .. }
            | Self::SmallTouchTarget { key, .. }
            | Self::LowContrast { key, .. }
            | Self::OversizedPicture { key, .. }
            | Self::StretchedPicture { key, .. }
            | Self::BlurredPicture { key, .. }
            | Self::CutText { key, .. }
            | Self::LinesLeftOut { key, .. }
            | Self::BrokenWord { key, .. }
            | Self::ShortenedText { key, .. }
            | Self::OverlappingText { key, .. }
            | Self::OutOfReach { key, .. }
            | Self::NoSize { key, .. }
            | Self::CoveredControl { key, .. }
            | Self::LargerThanWindow { key, .. }
            | Self::UnboundedScroll { key, .. }
            | Self::SqueezedScroll { key, .. }
            | Self::CutBox { key, .. }
            | Self::NestedScroll { key, .. }
            | Self::ChangingKey { key, .. }
            | Self::UnseenChildren { key, .. } => key,
        }
    }

    /// The other node a text is drawn over.
    pub(super) fn under(&self) -> Option<&str> {
        match self {
            Self::OverlappingText { under, .. } => Some(under),
            _ => None,
        }
    }

    pub const fn level(&self) -> LintLevel {
        match self {
            // With nothing left of the text there is nothing to guess the rest from.
            Self::ShortenedText { shown, in_table, .. } if *shown > 0 || *in_table => LintLevel::Advice,
            Self::CutText {
                across, in_table: true, ..
            } if *across > 0.0 => LintLevel::Advice,
            // Faded on purpose, to say that it is not in use.
            Self::LowContrast { faded_by: Some(_), .. }
            // Nothing of the user's is lost with it, only transitions and work.
            | Self::ChangingKey {
                used: None,
                focusable: false,
                ..
            }
            // The only size there is, or a picture the user has zoomed into.
            | Self::BlurredPicture { .. }
            | Self::NestedScroll { .. } => LintLevel::Advice,
            _ => LintLevel::Fault,
        }
    }

    /// Two or three words for a label over the node.
    pub const fn label(&self) -> &'static str {
        match self {
            Self::HiddenWork { .. } => "hides built nodes",
            Self::SmallTouchTarget { .. } => "small target",
            Self::LowContrast { .. } => "low contrast",
            Self::OversizedPicture { .. } => "oversized picture",
            Self::StretchedPicture { .. } => "stretched picture",
            Self::BlurredPicture { .. } => "blurred picture",
            Self::CutText { .. } => "cut text",
            Self::LinesLeftOut { .. } => "lines left out",
            Self::BrokenWord { .. } => "broken word",
            Self::ShortenedText { .. } => "shortened text",
            Self::OverlappingText { .. } => "text over text",
            Self::OutOfReach { .. } => "out of reach",
            Self::NoSize { .. } => "no size",
            Self::CoveredControl { .. } => "covered",
            Self::LargerThanWindow { .. } => "larger than window",
            Self::UnboundedScroll { .. } => "cannot scroll",
            Self::SqueezedScroll { .. } => "squeezed scroll",
            Self::CutBox { .. } => "cut box",
            Self::NestedScroll { .. } => "nested scroll",
            Self::ChangingKey { .. } => "changing key",
            Self::UnseenChildren { .. } => "unseen children",
        }
    }

    /// How it is mended most often.
    pub const fn hint(&self) -> &'static str {
        match self {
            Self::HiddenWork { .. } => "leave the hidden nodes out of the view while the cover is open",
            Self::SmallTouchTarget { .. } => "give it a larger size or more padding",
            Self::LowContrast { .. } => {
                "choose a color further from the one under it, in the theme when a token gave it"
            }
            Self::OversizedPicture { .. } => "decode it at the size it is drawn with, or store a smaller file",
            Self::StretchedPicture { .. } => {
                "keep its shape with `Style::fit(MediaFit::Contain)` or `Cover`, or give the box the picture's proportions"
            }
            Self::BlurredPicture { .. } => {
                "use a larger file or an SVG, or draw it smaller; `Style::pixelated()` keeps pixel art sharp"
            }
            Self::CutText { .. } => {
                "give the box more room, let the text wrap, end it with `Element::ellipsis()`, or let the box scroll"
            }
            Self::LinesLeftOut { .. } => "let the text wrap, or join its lines",
            Self::BrokenWord { .. } => {
                "give it a least width (`min_size`), or let what squeezes it shrink, wrap or end in an ellipsis"
            }
            Self::ShortenedText { .. } => "give it more room, or a tooltip with the whole text (`with_tooltip`)",
            Self::OverlappingText { .. } => {
                "put them side by side in a flex or grid container, or give the upper one a fill"
            }
            Self::OutOfReach { .. } => {
                "let the box that cuts it scroll (`Overflow::Scroll`), let its row wrap, or leave it out of the view"
            }
            Self::NoSize { .. } => {
                "give it a size or content, `Element::grow()` in a row, and `shrink: 0.0` where the row squeezes it"
            }
            Self::CoveredControl { .. } => "move one of them, or draw the control after what covers it",
            Self::LargerThanWindow { .. } => {
                "limit it to the window (`max_size` in percent) and let its content scroll"
            }
            Self::UnboundedScroll { .. } => {
                "bound it: `grow: 1.0` with a zero height or `min_size`, in a parent that has a height itself"
            }
            Self::SqueezedScroll { .. } => {
                "give the box that does not grow `grow: 1.0`, or the scrolling one a size or `max_size` when it is meant to be short"
            }
            Self::CutBox { .. } => {
                "let it shrink (`min_size` of 0) and scroll, or give what is in it less than a fixed size"
            }
            Self::NestedScroll { .. } => "let only one of them scroll that way",
            Self::ChangingKey { .. } => {
                "make the key of what the node is (a name, an id, its place), not of what it shows or of a counter"
            }
            Self::UnseenChildren { .. } => "build only the rows in sight (`virtual_list`, `virtual_grid`, `Table`)",
        }
    }
}

impl fmt::Display for DesignLint {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HiddenWork { cover, hidden, first } => write!(
                out,
                "{cover} covers the window and hides {hidden} built nodes (first: {first})"
            ),
            Self::LowContrast {
                key,
                ink,
                ground,
                ratio,
                needed,
                faded_by,
            } => {
                write!(
                    out,
                    "the text of {key} is {ink} on {ground}: a contrast of {ratio:.2}, needed {needed}"
                )?;
                match faded_by {
                    Some(faded) => write!(out, ", because of the opacity of {faded}"),
                    None => Ok(()),
                }
            }
            Self::OversizedPicture {
                key,
                source,
                size,
                drawn,
                wasted,
            } => write!(
                out,
                "{key} draws {source} of {} x {} pixels at {} x {}: {:.1} MiB kept for pixels nobody sees",
                size.0,
                size.1,
                drawn.0,
                drawn.1,
                *wasted as f64 / MIB
            ),
            Self::StretchedPicture {
                key,
                source,
                size,
                drawn,
            } => write!(
                out,
                "{key} draws {source} of {} x {} pixels out of shape, at {} x {}",
                size.0, size.1, drawn.0, drawn.1
            ),
            Self::BlurredPicture {
                key,
                source,
                size,
                drawn,
            } => write!(
                out,
                "{key} draws {source} of only {} x {} pixels at {} x {}, so it is blurred",
                size.0, size.1, drawn.0, drawn.1
            ),
            Self::SmallTouchTarget { key, width, height } => {
                write!(out, "{key} is pressable and only {width:.0} x {height:.0} units")
            }
            Self::CutText {
                key,
                text,
                size,
                across,
                down,
                by,
                ..
            } => {
                write!(out, "the text of {key} ({text:?}) is cut off by ")?;
                match by {
                    Some(by) if by == key => write!(out, "its own box")?,
                    by => write!(out, "{}", cutter(by.as_deref()))?,
                }
                write!(out, ": ")?;
                if *across > 0.0 {
                    write!(out, "{across:.0} of {:.0} units across", size.0)?;
                }
                if *down > 0.0 {
                    let joined = if *across > 0.0 { ", " } else { "" };
                    write!(out, "{joined}{down:.0} of {:.0} units down", size.1)?;
                }
                Ok(())
            }
            Self::LinesLeftOut { key, text, lines } => write!(
                out,
                "{key} shows one line ({text:?}) of a text with {lines} more and nothing says so"
            ),
            Self::BrokenWord { key, word, room } => {
                write!(
                    out,
                    "the text of {key} is {room:.0} units wide and breaks inside the word {word:?}"
                )
            }
            Self::ShortenedText {
                key,
                text,
                shown,
                whole,
                ..
            } => write!(
                out,
                "{key} shows {shown} of {whole} characters of {text:?}, and no tooltip says the rest"
            ),
            Self::OverlappingText {
                key,
                text,
                under,
                under_text,
                shared,
            } => write!(
                out,
                "the text of {key} ({text:?}) is drawn over the text of {under} ({under_text:?}), {:.0} x {:.0} units of it",
                shared.0, shared.1
            ),
            Self::OutOfReach { key, seen, by } => {
                let by = cutter(by.as_deref());
                if *seen > 0.0 {
                    let percent = seen * 100.0;
                    write!(
                        out,
                        "only {percent:.0}% of the control {key} can be brought into sight, {by} cuts the rest"
                    )
                } else {
                    write!(out, "the control {key} cannot be brought into sight, {by} cuts it off")
                }
            }
            Self::NoSize {
                key,
                role,
                control,
                width,
                height,
            } => {
                let what = if *control { "control" } else { role.as_str() };
                let so = if *control {
                    "nothing can press it"
                } else {
                    "nobody sees it"
                };
                write!(out, "the {what} {key} is {width:.0} x {height:.0} units, so {so}")
            }
            Self::CoveredControl { key, by } => {
                write!(out, "the control {key} is covered by {by} wherever it is pressed")
            }
            Self::LargerThanWindow { key, size, window } => write!(
                out,
                "{key} is {:.0} x {:.0} units in a window of {:.0} x {:.0}, and what is outside cannot be scrolled to",
                size.0, size.1, window.0, window.1
            ),
            Self::UnboundedScroll {
                key,
                length,
                lost,
                by,
                grown,
                pushed_out,
            } => {
                let by = cutter(by.as_deref());
                write!(
                    out,
                    "{key} should scroll but is {length:.0} units long, as long as its content, and {by} cuts off {lost:.0}"
                )?;
                if *pushed_out > 0 {
                    write!(out, ", with {pushed_out} controls and texts beside it")?;
                }
                if grown.is_empty() {
                    return Ok(());
                }
                write!(
                    out,
                    "; without a `min_size` of 0 no box shrinks below its content: {}",
                    grown.join(", ")
                )
            }
            Self::SqueezedScroll {
                key,
                room,
                content,
                inside,
                empty,
                still,
            } => write!(
                out,
                "{key} is {room:.0} units high and scrolls {content:.0}, while {empty:.0} units of {inside} stay empty because {still} does not grow"
            ),
            Self::CutBox {
                key,
                lost,
                by,
                cut,
                first,
            } => write!(
                out,
                "{key} reaches {lost:.0} units out of {}, which cuts off {cut} texts and controls in it (first: {first})",
                cutter(by.as_deref())
            ),
            Self::NestedScroll { key, inside } => {
                write!(out, "{key} scrolls inside {inside}, which scrolls the same way")
            }
            Self::ChangingKey {
                key,
                was,
                times,
                message,
                used,
                focusable,
            } => {
                match used {
                    Some(event) => write!(out, "{was} came back as {key} when it was used ({event:?}")?,
                    None => write!(
                        out,
                        "{was} came back as {key} without the user doing anything, {times} times so far ("
                    )?,
                }
                let joined = if used.is_some() { ", " } else { "" };
                write!(out, "{joined}message {message})")?;
                if *focusable {
                    write!(out, ": it loses the focus, the caret and a drag each time")
                } else {
                    write!(out, ": it is a new node each time, so no transition of it runs")
                }
            }
            Self::UnseenChildren {
                key,
                children,
                in_sight,
            } => write!(out, "{key} builds {children} children and shows {in_sight} of them"),
        }
    }
}

/// Findings that are one fault many times over: the same kind at the same place in the rows of a list, a table or a tree,
/// or at nodes whose keys differ only in numbers.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LintGroup {
    /// The first of them.
    #[serde(flatten)]
    pub lint: DesignLint,
    /// The keys of the others.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<String>,
}

impl fmt::Display for LintGroup {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}", self.lint)?;
        if let Some(last) = self.also.last() {
            write_more(out, self.also.len(), Some(last))?;
        }
        write!(out, "; {}", self.lint.hint())
    }
}
