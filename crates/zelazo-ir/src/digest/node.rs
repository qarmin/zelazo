use super::Digest;
use crate::node::Node;

impl Node {
    /// A hash of every field but the children: two nodes with one digest differ at most in what is under them.
    pub fn digest(&self) -> u64 {
        let Self {
            key,
            role,
            kind,
            name,
            description,
            state,
            listens,
            layer,
            layout,
            style,
            cursor,
            ties,
            focusing,
            hold_ms,
            placement,
            overhangs,
            destructive,
            input_mode,
            max_chars,
            access_key,
            capitalize,
            pan,
            reveal_focus,
            view_margin,
            covered_above,
            children: _,
        } = self;
        let mut digest = Digest::default();
        key.digest_into(&mut digest);
        digest.word(listens.bits());
        digest.word(
            u64::from(*role as u8) << 24
                | u64::from(*overhangs) << 23
                | u64::from(*destructive) << 22
                | u64::from(*layer as u8) << 16
                | u64::from(cursor.map_or(255, |cursor| cursor as u8)) << 8
                | u64::from(*capitalize as u8) << 5
                | u64::from(*input_mode as u8) << 2
                | u64::from(*focusing as u8) << 32,
        );
        if let Some(ties) = ties {
            for (place, tied) in [(5, &ties.forward_focus), (6, &ties.owner), (7, &ties.scrolls_with)] {
                if let Some(target) = tied {
                    digest.word(place << 32);
                    target.digest_into(&mut digest);
                }
            }
        }
        if let Some(ms) = hold_ms {
            digest.word(u64::from(ms.get()) | 1 << 32);
        }
        if let Some(max) = max_chars {
            digest.word(u64::from(max.get()) | 2 << 32);
        }
        if let Some(letter) = access_key {
            digest.word(u64::from(u32::from(*letter)) | 3 << 32);
        }
        if *view_margin != 0 {
            digest.word(u64::from(*view_margin) | 4 << 32);
        }
        if *covered_above != 0 {
            digest.word(u64::from(*covered_above) | 8 << 32);
        }
        if !placement.is_flow() {
            for word in placement.digest_words() {
                digest.word(word);
            }
        }
        digest.kind(kind);
        digest.content(name.as_ref());
        digest.content(description.as_deref());
        digest.state(state);
        // The layout and the style each in a chain of their own, so the processor can mix the three at once.
        let mut shape = Digest::default();
        shape.layout(layout);
        let mut look = Digest::default();
        look.style(style);
        pan.digest(&mut digest);
        digest.tag(*reveal_focus as u8);
        digest.word(shape.state);
        digest.word(look.state);
        digest.finish()
    }
}
