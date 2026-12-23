use serde::{Deserialize, Serialize};

/// The name an image node gives the renderer's assets, and whose colors the picture is shown in. Boxed names keep a node
/// small.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ImageSource {
    /// A picture with colors of its own; a `foreground` the node names itself multiplies them.
    Picture(Box<str>),
    /// A white drawing shown in the text color of its place, as a letter would be: an icon in a button or a menu.
    Mask { mask: Box<str> },
}

impl ImageSource {
    pub fn mask(name: impl Into<Box<str>>) -> Self {
        Self::Mask { mask: name.into() }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Picture(name) | Self::Mask { mask: name } => name,
        }
    }

    pub const fn is_mask(&self) -> bool {
        matches!(self, Self::Mask { .. })
    }
}

impl From<String> for ImageSource {
    fn from(name: String) -> Self {
        Self::Picture(name.into())
    }
}

impl From<&str> for ImageSource {
    fn from(name: &str) -> Self {
        Self::Picture(name.into())
    }
}

impl From<&String> for ImageSource {
    fn from(name: &String) -> Self {
        Self::Picture(name.as_str().into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_written_as_its_name_and_a_mask_says_that_it_is_one() {
        let text = |source: &ImageSource| serde_json::to_string(source).unwrap();
        let (picture, mask) = (ImageSource::from("logo.png"), ImageSource::mask("gear"));
        assert_eq!(text(&picture), r#""logo.png""#);
        assert_eq!(text(&mask), r#"{"mask":"gear"}"#);
        for source in [picture, mask] {
            assert_eq!(serde_json::from_str::<ImageSource>(&text(&source)).unwrap(), source);
        }
    }
}
