use std::collections::BTreeSet;

use rustc_hash::FxHashSet;
use zelazo_ir::{Code, DataValue, Diagnostic, Diagnostics, NodeKey};
use zelazo_scene::{Command, DisplayList, Op, unshared};
use zelazo_text::{GlyphRun, SharedText};

/// Glyph 0 is the font's box for "no such character"; it has an outline, so nothing else would notice it.
const NOTDEF: u32 = 0;

const NO_GLYPH_HINT: &str = "add a font that has them (`WindowOptions::fonts`, `TextEngine::add_font`, `ZELAZO_FONTS`; a window also asks the system's fonts), or use other characters (type.mono has arrows)";
const ONLY_PICTURES_HINT: &str = "add a font with outlines of them, such as Noto Emoji without color (`WindowOptions::fonts`, `ZELAZO_FONTS`), which is asked before the system's fonts, or show a picture (`Element::image`)";

/// Texts of `list` that would show boxes because no font has some of their characters, or gaps because a font has them
/// only as color pictures. Shaping is cached, so this costs a lookup per text; both renderers draw the same shaped
/// glyphs, so one check covers them.
pub fn missing_glyphs(list: &DisplayList, text: &SharedText) -> Diagnostics {
    GlyphCheck::default().missing_glyphs(list, None, text, 0)
}

/// How many complete texts are remembered before the memory starts over.
const REMEMBERED: usize = 1 << 16;

/// `missing_glyphs` that skips the texts whose command hash it found complete before with the same `fonts`
/// (anything that changes which fonts the engine has); a frame after a small change shapes only what changed.
#[derive(Default)]
pub struct GlyphCheck {
    fonts: u64,
    complete: FxHashSet<u64>,
    /// The last list had no text with a missing glyph.
    clean: bool,
}

impl GlyphCheck {
    /// `checked` is the list of the last call: a command the two lists share at the same place is not looked at
    /// again when that list had nothing to report.
    pub fn missing_glyphs(
        &mut self,
        list: &DisplayList,
        checked: Option<&DisplayList>,
        text: &SharedText,
        fonts: u64,
    ) -> Diagnostics {
        if fonts != self.fonts || self.complete.len() > REMEMBERED {
            self.complete.clear();
            self.fonts = fonts;
            self.clean = false;
        }
        let checked = checked.filter(|_| self.clean);
        let found = self.check(list, checked, text);
        self.clean = found.is_empty();
        found
    }

    fn check(&mut self, list: &DisplayList, checked: Option<&DisplayList>, text: &SharedText) -> Diagnostics {
        let mut found = Diagnostics::default();
        let mut reported = BTreeSet::new();
        let before = checked.map_or(&[][..], |checked| checked.commands.as_slice());
        let placed = before.len().min(list.commands.len());
        let changed = unshared(before, &list.commands).chain(placed..list.commands.len());
        for command in changed.filter_map(|index| list.commands.get(index)) {
            self.check_command(command, text, (&mut found, &mut reported));
        }
        found
    }

    /// Reports a text of `command` that shows boxes, the texts of a turned layer included.
    fn check_command(
        &mut self,
        command: &Command,
        text: &SharedText,
        (found, reported): (&mut Diagnostics, &mut BTreeSet<NodeKey>),
    ) {
        if let Op::Turned { commands, .. } = &command.op {
            for command in commands {
                self.check_command(command, text, (&mut *found, &mut *reported));
            }
            return;
        }
        let Op::Text {
            rect,
            wrap,
            text: content,
            typography,
            placement,
            ..
        } = &command.op
        else {
            return;
        };
        if self.complete.contains(&command.hash) {
            return;
        }
        let shaped =
            text.with(|engine| engine.shape_placed(content, typography, (rect.width, rect.height, *wrap), *placement));
        let missing = (shaped.runs.iter())
            .flat_map(|run| &run.glyphs)
            .filter(|glyph| glyph.id == NOTDEF)
            .count();
        let pictures: usize = shaped.runs.iter().map(GlyphRun::only_pictures).sum();
        if missing == 0 && pictures == 0 {
            self.complete.insert(command.hash);
            return;
        }
        if !reported.insert(command.key.clone()) {
            return;
        }
        let shown: String = content.chars().take(40).collect();
        let key = command.key.as_str();
        if missing > 0 {
            let message =
                format!("{key:?} shows {missing} boxes: the fonts have no glyph for some characters of {shown:?}");
            found.push(
                Diagnostic::new(Code::MissingGlyph, message)
                    .hint(NO_GLYPH_HINT)
                    .with("node_key", DataValue::Text(key.to_owned()))
                    .with("missing", count(missing)),
            );
        }
        if pictures > 0 {
            let message = format!(
                "{key:?} leaves {pictures} gaps: the font has only color pictures of some characters of {shown:?}, and \
                 only outlines are drawn"
            );
            found.push(
                Diagnostic::new(Code::GlyphUnavailable, message)
                    .hint(ONLY_PICTURES_HINT)
                    .with("node_key", DataValue::Text(key.to_owned()))
                    .with("missing", count(pictures)),
            );
        }
    }
}

fn count(glyphs: usize) -> DataValue {
    DataValue::Int(i64::try_from(glyphs).unwrap_or(i64::MAX))
}
