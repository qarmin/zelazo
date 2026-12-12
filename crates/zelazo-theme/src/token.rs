use zelazo_ir::{Code, DataValue, Diagnostic, Token};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    Color,
    Space,
    Radius,
    Elevation,
    Type,
    Motion,
}

impl Category {
    pub const ALL: [Self; 6] = [
        Self::Color,
        Self::Space,
        Self::Radius,
        Self::Elevation,
        Self::Type,
        Self::Motion,
    ];

    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Color => "color",
            Self::Space => "space",
            Self::Radius => "radius",
            Self::Elevation => "elevation",
            Self::Type => "type",
            Self::Motion => "motion",
        }
    }

    pub fn from_prefix(prefix: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|category| category.prefix() == prefix)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TokenRef<'a> {
    pub category: Category,
    pub name: &'a str,
}

pub fn is_valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
}

/// Splits `color.surface` into its category and name.
pub fn parse_token(token: &Token) -> Result<TokenRef<'_>, Diagnostic> {
    let text = token.as_str();
    let invalid = |message: String, hint: &str| {
        Diagnostic::new(Code::InvalidTokenName, message)
            .hint(hint)
            .with("token", DataValue::Text(text.to_owned()))
    };
    let Some((prefix, name)) = text.split_once('.') else {
        return Err(invalid(
            format!("token {text:?} has no category"),
            "write tokens as `category.name`, for example `color.surface`",
        ));
    };
    let Some(category) = Category::from_prefix(prefix) else {
        let known: Vec<&str> = Category::ALL.iter().map(|c| c.prefix()).collect();
        return Err(invalid(
            format!("token {text:?} has the unknown category {prefix:?}"),
            &format!("categories are {}", known.join(", ")),
        ));
    };
    if !is_valid_name(name) {
        return Err(invalid(
            format!("token {text:?} has an invalid name"),
            "names use lowercase letters, digits, `_` and `-`",
        ));
    }
    Ok(TokenRef { category, name })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_category_and_name() {
        let token = Token::new("color.on_surface-2");
        assert_eq!(
            parse_token(&token).unwrap(),
            TokenRef {
                category: Category::Color,
                name: "on_surface-2"
            }
        );
    }

    #[test]
    fn rejects_missing_unknown_and_malformed_parts() {
        for bad in [
            "surface",
            "colour.surface",
            "color.",
            "color.Surface",
            "color.a.b",
            "color.a b",
        ] {
            let error = parse_token(&Token::new(bad)).unwrap_err();
            assert_eq!(error.code, Code::InvalidTokenName, "{bad}");
            assert!(error.hint.is_some(), "{bad}");
        }
    }

    #[test]
    fn every_category_has_a_unique_round_tripping_prefix() {
        for category in Category::ALL {
            assert_eq!(Category::from_prefix(category.prefix()), Some(category));
        }
    }
}
