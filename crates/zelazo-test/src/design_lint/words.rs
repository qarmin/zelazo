//! What each finding says.

use std::fmt;

use super::DesignLint;

const MIB: f64 = 1024.0 * 1024.0;

fn cutter(by: Option<&str>) -> &str {
    by.unwrap_or("the window")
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
                part,
                ink,
                ground,
                ratio,
                needed,
                faded_by,
            } => {
                if let Some(part) = part {
                    write!(out, "{part:?} in ")?;
                }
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
            Self::CoveredText {
                key,
                text,
                by,
                hidden,
                scrolls,
                more,
                ..
            } => {
                write!(out, "the text of {key} ({text:?}) ")?;
                match scrolls {
                    Some(scrolls) => write!(out, "stays under {by} however far {scrolls} scrolls")?,
                    None => write!(out, "is hidden under {by}, {:.0}% of it", hidden * 100.0)?,
                }
                if *more > 0 {
                    write!(out, ", and {more} more under it")?;
                }
                Ok(())
            }
            Self::UnderScrollBar {
                key,
                text,
                scrolls,
                shared: (width, height),
            } => write!(
                out,
                "the text of {key} ({text:?}) stays under the scroll bar of {scrolls}, {width:.0} x {height:.0} units of it"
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
            Self::ContentOut { key, found } => write!(out, "{key}: {found}"),
            Self::PointerOnly { key, .. } => {
                write!(
                    out,
                    "the keyboard focus stops at {key}, which only the pointer works: no key does anything there"
                )
            }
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
