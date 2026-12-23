use std::{
    cmp::Ordering,
    fmt,
    hash::{Hash, Hasher},
    sync::Arc,
};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub const MAX_KEY_LEN: usize = 128;

/// What stands between the name of a scope and a key in it.
pub const KEY_SCOPE: char = ':';

/// How long a key can be and still live in the key itself: nearly every key does, and a view of thousands of nodes
/// makes thousands of keys a frame, which would otherwise each be an allocation.
const INLINE: usize = 22;

#[derive(Clone)]
enum Text {
    /// The bytes of a `str`, zeros after `len`.
    Inline {
        len: u8,
        bytes: [u8; INLINE],
    },
    Shared(Arc<str>),
}

#[derive(Clone)]
pub struct NodeKey(Text);

impl NodeKey {
    pub fn new(key: impl AsRef<str>) -> Self {
        let key = key.as_ref();
        Self::inline(key.as_bytes()).unwrap_or_else(|| Self(Text::Shared(Arc::from(key))))
    }

    /// `text` must be the bytes of a `str`.
    fn inline(text: &[u8]) -> Option<Self> {
        let mut bytes = [0; INLINE];
        bytes.get_mut(..text.len())?.copy_from_slice(text);
        Some(Self(Text::Inline {
            len: u8::try_from(text.len()).ok()?,
            bytes,
        }))
    }

    pub fn indexed(base: &str, index: impl fmt::Display) -> Self {
        Self::formatted(format_args!("{base}-{index}"))
    }

    /// `base` followed by `suffix`, such as the key of a part of a widget.
    pub fn joined(base: &str, suffix: &str) -> Self {
        let end = base.len() + suffix.len();
        let mut bytes = [0; INLINE];
        if let Some((head, tail)) = bytes
            .get_mut(..end)
            .and_then(|text| text.split_at_mut_checked(base.len()))
            && let Ok(len) = u8::try_from(end)
        {
            head.copy_from_slice(base.as_bytes());
            tail.copy_from_slice(suffix.as_bytes());
            return Self(Text::Inline { len, bytes });
        }
        let mut buffer = KeyBuffer::default();
        buffer.push(base);
        buffer.push(suffix);
        buffer.finish()
    }

    /// The key a node built as `key` has in the window when its view is in `scope` (`ViewCx::scoped` of `zelazo-app`).
    pub fn scoped(scope: &str, key: &str) -> Self {
        Self::formatted(format_args!("{scope}{KEY_SCOPE}{key}"))
    }

    /// Like `format!`, without growing a `String` and copying it into the key.
    pub fn formatted(args: fmt::Arguments<'_>) -> Self {
        let mut buffer = KeyBuffer::default();
        if let Some(text) = args.as_str() {
            buffer.push(text);
        } else {
            let _ = fmt::Write::write_fmt(&mut buffer, args);
        }
        buffer.finish()
    }

    pub fn as_str(&self) -> &str {
        match &self.0 {
            // Always a `str`: the bytes came from one.
            Text::Inline { .. } => std::str::from_utf8(self.as_bytes()).unwrap_or_default(),
            Text::Shared(text) => text,
        }
    }

    /// How many bytes the key has.
    pub fn len(&self) -> usize {
        match &self.0 {
            Text::Inline { len, .. } => usize::from(*len),
            Text::Shared(text) => text.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Feeds the key to `digest`: a key that lives in itself as its three words of length and zero-padded bytes.
    pub(crate) fn digest_into(&self, digest: &mut crate::Digest) {
        match &self.0 {
            Text::Inline { len, bytes } => {
                let mut first = [0u8; 8];
                first[0] = *len;
                first[1..].copy_from_slice(&bytes[..7]);
                digest.word(u64::from_le_bytes(first));
                let mut second = [0u8; 8];
                second.copy_from_slice(&bytes[7..15]);
                digest.word(u64::from_le_bytes(second));
                let mut third = [0u8; 8];
                third[..7].copy_from_slice(&bytes[15..22]);
                digest.word(u64::from_le_bytes(third));
            }
            Text::Shared(text) => digest.bytes(text.as_bytes()),
        }
    }

    /// The key without checking again that it is text, for comparing and hashing.
    pub fn as_bytes(&self) -> &[u8] {
        match &self.0 {
            Text::Inline { len, bytes } => bytes.get(..usize::from(*len)).unwrap_or_default(),
            Text::Shared(text) => text.as_bytes(),
        }
    }

    pub fn is_valid(&self) -> bool {
        let text = self.as_bytes();
        !text.is_empty()
            && text.len() <= MAX_KEY_LEN
            && text.iter().all(|b| KEY_BYTES.get(usize::from(*b)) == Some(&true))
    }
}

impl PartialEq for NodeKey {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (
                Text::Inline { len, bytes },
                Text::Inline {
                    len: other_len,
                    bytes: other_bytes,
                },
            ) => len == other_len && bytes == other_bytes,
            _ => self.as_bytes() == other.as_bytes(),
        }
    }
}

impl Eq for NodeKey {}

impl Hash for NodeKey {
    /// As a `str` hashes.
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write(self.as_bytes());
        state.write_u8(0xff);
    }
}

impl PartialOrd for NodeKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for NodeKey {
    fn cmp(&self, other: &Self) -> Ordering {
        self.as_bytes().cmp(other.as_bytes())
    }
}

impl fmt::Debug for NodeKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("NodeKey").field(&self.as_str()).finish()
    }
}

impl Serialize for NodeKey {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for NodeKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self::new)
    }
}

#[expect(
    clippy::indexing_slicing,
    reason = "`get_mut` is not const yet, and a byte is below 256"
)]
const KEY_BYTES: [bool; 256] = {
    let mut table = [false; 256];
    let mut byte = 0_u8;
    while byte < 128 {
        table[byte as usize] = byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b':');
        byte += 1;
    }
    table
};

/// Builds a key on the stack and allocates it once; a key longer than any valid one goes through a `String`.
struct KeyBuffer {
    bytes: [u8; MAX_KEY_LEN],
    len: usize,
    spilled: Option<String>,
}

impl Default for KeyBuffer {
    fn default() -> Self {
        Self {
            bytes: [0; MAX_KEY_LEN],
            len: 0,
            spilled: None,
        }
    }
}

impl KeyBuffer {
    fn push(&mut self, text: &str) {
        if let Some(spilled) = &mut self.spilled {
            spilled.push_str(text);
            return;
        }
        let end = self.len + text.len();
        if let Some(slot) = self.bytes.get_mut(self.len..end) {
            slot.copy_from_slice(text.as_bytes());
            self.len = end;
        } else {
            let mut spilled = String::from(self.as_str());
            spilled.push_str(text);
            self.spilled = Some(spilled);
        }
    }

    fn as_str(&self) -> &str {
        self.bytes
            .get(..self.len)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .unwrap_or_default()
    }

    fn finish(self) -> NodeKey {
        if let Some(spilled) = self.spilled {
            NodeKey::new(spilled)
        } else {
            let bytes = self.bytes.get(..self.len).unwrap_or_default();
            NodeKey::inline(bytes).unwrap_or_else(|| NodeKey::new(self.as_str()))
        }
    }
}

impl fmt::Write for KeyBuffer {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.push(text);
        Ok(())
    }
}

impl From<&str> for NodeKey {
    fn from(key: &str) -> Self {
        Self::new(key)
    }
}

impl From<&String> for NodeKey {
    fn from(key: &String) -> Self {
        Self::new(key.as_str())
    }
}

impl From<String> for NodeKey {
    fn from(key: String) -> Self {
        Self::new(key)
    }
}

impl fmt::Display for NodeKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Keys of every node from the window root down to the node, and the child index taken at each step.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodePath {
    keys: Vec<NodeKey>,
    idx: Vec<u32>,
}

impl NodePath {
    pub fn root(key: &NodeKey) -> Self {
        Self {
            keys: vec![key.clone()],
            idx: Vec::new(),
        }
    }

    /// This path extended by one step, with room for exactly that.
    pub fn child(&self, key: NodeKey, index: usize) -> Self {
        let mut keys = Vec::with_capacity(self.keys.len() + 1);
        keys.extend_from_slice(&self.keys);
        keys.push(key);
        let mut idx = Vec::with_capacity(self.idx.len() + 1);
        idx.extend_from_slice(&self.idx);
        idx.push(u32::try_from(index).unwrap_or(u32::MAX));
        Self { keys, idx }
    }

    pub fn push(&mut self, key: NodeKey, index: usize) {
        self.keys.push(key);
        self.idx.push(u32::try_from(index).unwrap_or(u32::MAX));
    }

    pub fn pop(&mut self) {
        self.keys.pop();
        self.idx.pop();
    }

    pub fn keys(&self) -> &[NodeKey] {
        &self.keys
    }

    pub fn idx(&self) -> &[u32] {
        &self.idx
    }

    pub fn depth(&self) -> usize {
        self.idx.len()
    }
}

impl fmt::Display for NodePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut keys = self.keys.iter();
        if let Some(first) = keys.next() {
            write!(f, "{first}")?;
        }
        keys.try_for_each(|key| write!(f, "/{key}"))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WindowId(pub u32);

impl WindowId {
    pub const MAIN: Self = Self(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_accept_plain_ids_and_reject_the_rest() {
        assert!(NodeKey::new("save_button").is_valid());
        assert!(NodeKey::new("row-12:cell.3").is_valid());
        assert!(!NodeKey::new("").is_valid());
        assert!(!NodeKey::new("has space").is_valid());
        assert!(!NodeKey::new("a/b").is_valid());
        assert!(!NodeKey::new("x".repeat(MAX_KEY_LEN + 1)).is_valid());
        assert!(NodeKey::new("x".repeat(MAX_KEY_LEN)).is_valid());
        for c in '\0'..='\u{3ff}' {
            let expected = c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':');
            assert_eq!(NodeKey::new(format!("a{c}")).is_valid(), expected, "{c:?}");
        }
    }

    #[test]
    fn short_keys_live_in_the_key_and_long_ones_behave_the_same() {
        assert_eq!(size_of::<NodeKey>(), 24);
        assert_eq!(size_of::<Option<NodeKey>>(), 24);
        let hash = |key: &NodeKey| {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            key.hash(&mut hasher);
            hasher.finish()
        };
        let text_hash = |text: &str| {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            text.hash(&mut hasher);
            hasher.finish()
        };
        let texts: Vec<String> = (0..=40)
            .map(|length| "kęy-".chars().cycle().take(length).collect())
            .collect();
        for text in &texts {
            let key = NodeKey::new(text);
            assert_eq!(key.as_str(), text);
            assert_eq!(key.as_bytes(), text.as_bytes());
            assert_eq!(key, NodeKey::new(text.clone()));
            assert_eq!(key, key.clone());
            assert_eq!(hash(&key), text_hash(text), "{text}");
            assert_eq!(format!("{key:?}"), format!("NodeKey({text:?})"));
            assert_eq!(key.to_string(), *text);
            let json = serde_json::to_string(&key).unwrap();
            assert_eq!(json, serde_json::to_string(text).unwrap());
            assert_eq!(serde_json::from_str::<NodeKey>(&json).unwrap(), key);
            assert_eq!(NodeKey::joined(text, "").as_str(), text);
        }
        // Around the length that still fits, a key and the next longer one differ and sort as their texts do.
        for pair in texts.windows(2) {
            let (shorter, longer) = (NodeKey::new(&pair[0]), NodeKey::new(&pair[1]));
            assert_ne!(shorter, longer);
            assert_eq!(shorter.cmp(&longer), pair[0].cmp(&pair[1]));
        }
        let mut sorted: Vec<NodeKey> = ["b", "a", "aa-long-enough-to-be-shared-by-far", "ab"]
            .map(NodeKey::new)
            .into();
        sorted.sort();
        let order: Vec<&str> = sorted.iter().map(NodeKey::as_str).collect();
        assert_eq!(order, ["a", "aa-long-enough-to-be-shared-by-far", "ab", "b"]);
    }

    #[test]
    fn indexed_keys_join_base_and_index() {
        assert_eq!(NodeKey::indexed("row", 7).as_str(), "row-7");
    }

    #[test]
    fn built_keys_equal_formatted_strings_also_past_the_stack_buffer() {
        let long = "x".repeat(MAX_KEY_LEN - 2);
        for base in ["save", "zażółć", long.as_str(), ""] {
            assert_eq!(NodeKey::joined(base, "-label").as_str(), format!("{base}-label"));
            assert_eq!(NodeKey::indexed(base, 123_456).as_str(), format!("{base}-123456"));
            assert_eq!(NodeKey::formatted(format_args!("{base}")).as_str(), base);
        }
    }

    #[test]
    fn a_joined_key_is_the_key_of_the_whole_text_at_every_length_around_the_one_that_fits() {
        for total in INLINE - 2..=INLINE + 2 {
            for split in [0, 1, total / 2, total - 1, total] {
                let (base, suffix) = ("b".repeat(split), "s".repeat(total - split));
                let (joined, whole) = (NodeKey::joined(&base, &suffix), NodeKey::new(format!("{base}{suffix}")));
                assert_eq!(joined, whole, "{total} {split}");
                assert_eq!(joined.as_str(), whole.as_str());
                assert_eq!(joined.cmp(&whole), Ordering::Equal);
                assert_eq!(
                    matches!(joined.0, Text::Inline { .. }),
                    total <= INLINE,
                    "{total} {split}"
                );
            }
        }
    }

    #[test]
    fn path_displays_keys_and_tracks_indices() {
        let mut path = NodePath::root(&NodeKey::new("root"));
        path.push(NodeKey::new("form"), 2);
        path.push(NodeKey::new("save"), 0);
        assert_eq!(path.to_string(), "root/form/save");
        assert_eq!(path.idx(), &[2, 0]);
        assert_eq!(path.depth(), 2);
        path.pop();
        assert_eq!(path.to_string(), "root/form");
    }
}
