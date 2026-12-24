use thiserror::Error;

/// What a system browser or mail program may be asked to open. Anything else (`file:`, `javascript:`, a scheme some
/// installed program registered) could run something on the user's machine from a text that came from elsewhere.
const WEB_SCHEMES: [&str; 2] = ["http", "https"];
const MAIL: &str = "mailto";

/// An address that is safe to hand to the system: `http`, `https` or `mailto`, without spaces and control characters.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WebUrl(String);

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum WebUrlError {
    #[error("{url:?} does not start with http://, https:// or mailto:")]
    Scheme { url: String },
    #[error("{url:?} names no address after its scheme")]
    Empty { url: String },
    #[error("{url:?} has a space or a control character, which must be percent-encoded")]
    Character { url: String },
}

impl WebUrl {
    pub fn parse(url: &str) -> Result<Self, WebUrlError> {
        let owned = || url.to_owned();
        let named = if let Some(rest) = after_scheme(url, MAIL) {
            // `mailto:?subject=Hi` is a letter whose addressee the user picks.
            !rest.is_empty()
        } else {
            let host = WEB_SCHEMES
                .iter()
                .find_map(|scheme| after_scheme(url, scheme)?.strip_prefix("//"))
                .ok_or_else(|| WebUrlError::Scheme { url: owned() })?;
            !host.is_empty() && !host.starts_with(['/', '?', '#'])
        };
        if !named {
            return Err(WebUrlError::Empty { url: owned() });
        }
        if url.contains(|c: char| c.is_whitespace() || c.is_control()) {
            return Err(WebUrlError::Character { url: owned() });
        }
        Ok(Self(owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn after_scheme<'a>(url: &'a str, scheme: &str) -> Option<&'a str> {
    let (found, rest) = url.split_once(':')?;
    found.eq_ignore_ascii_case(scheme).then_some(rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_and_mail_addresses_are_taken_as_they_are() {
        for url in [
            "https://example.org",
            "HTTP://example.org/a?b=c&d#e",
            "https://example.org/za%C5%BC%C3%B3%C5%82%C4%87",
            "mailto:someone@example.org?subject=Hi",
            "mailto:?subject=Hi",
        ] {
            assert_eq!(WebUrl::parse(url).unwrap().as_str(), url);
        }
    }

    #[test]
    fn other_schemes_and_bare_words_are_refused() {
        for url in [
            "",
            "example.org",
            "--help",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https:example.org",
            "xhttps://example.org",
            " https://example.org",
        ] {
            assert_eq!(WebUrl::parse(url), Err(WebUrlError::Scheme { url: url.to_owned() }));
        }
    }

    #[test]
    fn an_address_needs_a_host_and_no_blank_or_control_characters() {
        for url in ["https://", "https:///path", "mailto:"] {
            assert_eq!(WebUrl::parse(url), Err(WebUrlError::Empty { url: url.to_owned() }));
        }
        for url in ["https://example.org/a b", "https://example.org/\n", "https://a\0"] {
            assert_eq!(WebUrl::parse(url), Err(WebUrlError::Character { url: url.to_owned() }));
        }
    }
}
