//! Enums whose variants have fixed names in text: a command line, a protocol method, a theme. Text is parsed into the
//! enum once, where it comes in, and everything after matches on variants, so a rename or a typo is a compile error
//! instead of a branch that silently stops being taken.

/// A name that is none of an enum's variants; says which names there are.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{name:?} is not a known {what}, use one of: {known}")]
pub struct UnknownName {
    pub what: &'static str,
    pub name: String,
    pub known: String,
}

/// Gives a field-less enum `ALL` (its variants in order), `as_str` (each one's name), `Display` and `FromStr` (which
/// fails with [`UnknownName`]):
///
/// ```
/// zelazo_ir::named_enum! {
///     /// How the examples serve the control protocol.
///     pub enum Serve: "protocol mode" {
///         Stdio => "stdio",
///         Mcp => "mcp",
///     }
/// }
/// assert_eq!("mcp".parse::<Serve>(), Ok(Serve::Mcp));
/// assert_eq!(Serve::Stdio.as_str(), "stdio");
/// assert!("tcp".parse::<Serve>().unwrap_err().to_string().contains("stdio, mcp"));
/// ```
#[macro_export]
macro_rules! named_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident : $what:literal {
            $($(#[$variant_meta:meta])* $variant:ident => $text:literal),* $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        $vis enum $name {
            $($(#[$variant_meta])* $variant),*
        }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),*];

            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),*
                }
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl ::std::str::FromStr for $name {
            type Err = $crate::UnknownName;

            fn from_str(text: &str) -> ::std::result::Result<Self, Self::Err> {
                Self::ALL.iter().copied().find(|variant| variant.as_str() == text).ok_or_else(|| $crate::UnknownName {
                    what: $what,
                    name: text.to_owned(),
                    known: Self::ALL.iter().map(|variant| variant.as_str()).collect::<Vec<_>>().join(", "),
                })
            }
        }
    };
}

#[cfg(test)]
mod tests {
    named_enum! {
        enum Fruit: "fruit" {
            Apple => "apple",
            /// With a doc comment.
            Plum => "plum",
        }
    }

    #[test]
    fn names_round_trip_and_an_unknown_one_lists_the_known() {
        for fruit in Fruit::ALL {
            assert_eq!(fruit.as_str().parse::<Fruit>(), Ok(*fruit));
        }
        assert_eq!(Fruit::Plum.to_string(), "plum");
        let error = "pear".parse::<Fruit>().unwrap_err();
        assert_eq!(
            error.to_string(),
            "\"pear\" is not a known fruit, use one of: apple, plum"
        );
    }
}
