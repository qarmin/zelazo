use xxhash_rust::xxh3::xxh3_64;
use zelazo_ir::MediaFit;
use zelazo_layout::Rect;
use zelazo_theme::{Color, FontFamily, FontFeature, Shadow, Typography};

const INLINE: usize = 128;

/// Feeds values to xxh3 in a fixed byte layout, so a hash means the same on every platform and Rust version.
/// The bytes are gathered first and hashed at once: the streaming hasher costs more than a command's few bytes.
pub struct Fingerprint {
    inline: [u8; INLINE],
    len: usize,
    spilled: Vec<u8>,
}

impl Fingerprint {
    pub fn new() -> Self {
        Self {
            inline: [0; INLINE],
            len: 0,
            spilled: Vec::new(),
        }
    }

    pub fn finish(&self) -> u64 {
        match self.inline.get(..self.len) {
            Some(bytes) if self.spilled.is_empty() => xxh3_64(bytes),
            _ => xxh3_64(&self.spilled),
        }
    }

    fn fixed<const N: usize>(&mut self, bytes: [u8; N]) {
        if self.spilled.is_empty()
            && let Some(free) = self.inline.get_mut(self.len..self.len + N)
            && let Ok(free) = <&mut [u8; N]>::try_from(free)
        {
            *free = bytes;
            self.len += N;
            return;
        }
        self.update(&bytes);
    }

    fn update(&mut self, bytes: &[u8]) {
        if self.spilled.is_empty()
            && let Some(free) = self.inline.get_mut(self.len..self.len + bytes.len())
        {
            free.copy_from_slice(bytes);
            self.len += bytes.len();
            return;
        }
        if self.spilled.is_empty() {
            self.spilled
                .extend_from_slice(self.inline.get(..self.len).unwrap_or_default());
        }
        self.spilled.extend_from_slice(bytes);
    }

    pub fn tag(&mut self, tag: u8) -> &mut Self {
        self.fixed([tag]);
        self
    }

    pub fn radii(&mut self, radii: crate::Radii) -> &mut Self {
        radii.fingerprint(self);
        self
    }

    pub fn fit(&mut self, fit: MediaFit) -> &mut Self {
        let [kind, rest @ ..] = fit.bits();
        self.tag(kind as u8);
        if matches!(fit, MediaFit::Sliced(_)) {
            for word in rest {
                self.fixed(word.to_le_bytes());
            }
        }
        self
    }

    pub fn float(&mut self, value: f32) -> &mut Self {
        let canonical = if value == 0.0 { 0.0 } else { value };
        self.fixed(canonical.to_bits().to_le_bytes());
        self
    }

    pub fn number(&mut self, value: u32) -> &mut Self {
        self.fixed(value.to_le_bytes());
        self
    }

    pub fn text(&mut self, text: &str) -> &mut Self {
        self.fixed((text.len() as u64).to_le_bytes());
        self.update(text.as_bytes());
        self
    }

    pub fn rect(&mut self, rect: Rect) -> &mut Self {
        self.float(rect.x).float(rect.y).float(rect.width).float(rect.height)
    }

    pub fn optional_rect(&mut self, rect: Option<Rect>) -> &mut Self {
        match rect {
            Some(rect) => self.tag(1).rect(rect),
            None => self.tag(0),
        }
    }

    pub fn color(&mut self, color: Color) -> &mut Self {
        self.fixed([color.r, color.g, color.b, color.a]);
        self
    }

    pub fn shadow(&mut self, shadow: Shadow) -> &mut Self {
        self.float(shadow.x)
            .float(shadow.y)
            .float(shadow.blur)
            .float(shadow.spread)
            .color(shadow.color)
    }

    pub fn typography(&mut self, typography: &Typography) -> &mut Self {
        match &typography.family {
            FontFamily::Sans => self.tag(0),
            FontFamily::Mono => self.tag(1),
            FontFamily::Named(name) => self.tag(2).text(name),
        };
        self.float(typography.size)
            .float(f32::from(typography.weight))
            .float(typography.line_height)
            .float(typography.letter_spacing);
        // Only an italic and advances on whole pixels add to it, so the hashes of other text stay what they were.
        if typography.italic {
            self.tag(1);
        }
        if let Some(step) = typography.advances.step() {
            self.tag(2).float(step);
        }
        self.features(4, &typography.features);
        for part in &typography.parts {
            self.tag(3).number(part.start).number(part.end);
            match &part.family {
                FontFamily::Sans => self.tag(0),
                FontFamily::Mono => self.tag(1),
                FontFamily::Named(name) => self.tag(2).text(name),
            };
            self.float(part.size)
                .float(f32::from(part.weight))
                .float(part.line_height)
                .tag(u8::from(part.italic));
            self.features(5, &part.features);
        }
        self
    }

    /// Adds nothing without features, as most texts are.
    fn features(&mut self, tag: u8, features: &[FontFeature]) {
        for feature in features {
            self.tag(tag).number(feature.value().into()).fixed(feature.tag());
        }
    }
}

#[cfg(test)]
mod tests {
    use zelazo_theme::TextAdvances;

    use super::*;

    #[test]
    fn same_input_same_hash_and_negative_zero_is_canonical() {
        let hash = |value: f32| Fingerprint::new().float(value).finish();
        assert_eq!(hash(1.5), hash(1.5));
        assert_ne!(hash(1.5), hash(1.6));
        assert_eq!(hash(0.0), hash(-0.0));
    }

    #[test]
    fn text_is_length_prefixed_so_boundaries_matter() {
        let hash = |a: &str, b: &str| Fingerprint::new().text(a).text(b).finish();
        assert_ne!(hash("ab", "c"), hash("a", "bc"));
    }

    #[test]
    fn optional_rect_distinguishes_none_from_an_empty_rect() {
        let none = Fingerprint::new().optional_rect(None).finish();
        let empty = Fingerprint::new().optional_rect(Some(Rect::default())).finish();
        assert_ne!(none, empty);
    }

    #[test]
    fn a_long_text_spilling_out_of_the_inline_buffer_hashes_like_one_buffer() {
        let text = "x".repeat(300);
        let mut whole = vec![7];
        whole.extend_from_slice(&(text.len() as u64).to_le_bytes());
        whole.extend_from_slice(text.as_bytes());
        whole.push(9);
        assert_eq!(Fingerprint::new().tag(7).text(&text).tag(9).finish(), xxh3_64(&whole));
    }

    #[test]
    fn every_field_of_a_typography_changes_its_hash() {
        let base = Typography {
            family: FontFamily::Sans,
            size: 14.0,
            weight: 400,
            line_height: 20.0,
            letter_spacing: 0.0,
            italic: false,
            advances: TextAdvances::Fractional,
            features: Vec::new(),
            parts: Vec::new(),
        };
        let hash = |typography: &Typography| Fingerprint::new().typography(typography).finish();
        let changed = [
            Typography {
                family: FontFamily::Mono,
                ..base.clone()
            },
            Typography {
                size: 15.0,
                ..base.clone()
            },
            Typography {
                weight: 500,
                ..base.clone()
            },
            Typography {
                line_height: 21.0,
                ..base.clone()
            },
            Typography {
                letter_spacing: 0.5,
                ..base.clone()
            },
            Typography {
                italic: true,
                ..base.clone()
            },
            Typography {
                features: vec!["tnum".parse().unwrap()],
                ..base.clone()
            },
            Typography {
                features: vec!["-tnum".parse().unwrap()],
                ..base.clone()
            },
            Typography {
                advances: TextAdvances::Pixel,
                ..base.clone()
            },
            Typography {
                advances: TextAdvances::Pixel.scaled(1.25),
                ..base.clone()
            },
        ];
        for typography in &changed {
            assert_ne!(hash(&base), hash(typography), "{typography:?}");
        }
    }

    #[test]
    fn hash_values_are_pinned_across_platforms() {
        assert_eq!(
            Fingerprint::new().tag(7).float(1.0).text("x").finish(),
            0x9035_25bc_afa8_ec9f_u64
        );
    }
}
