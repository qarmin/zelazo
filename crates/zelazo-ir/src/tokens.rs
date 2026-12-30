//! The names of the tokens every built-in theme defines, as constants: a widget names `color::ON_SURFACE`, so a typo
//! is a compile error instead of a token that is missing at paint time. Each module's `REQUIRED` is what a theme
//! must define (tokens in brackets are only defined by the built-in themes); `zelazo-theme` rejects a theme without one of them. Tokens an application adds in its own theme file
//! are named by its own constants.

macro_rules! tokens {
    ($(
        $(#[$meta:meta])*
        $module:ident $prefix:literal {
            $($constant:ident => $name:literal),* $(,)?
        } $([$($optional:ident => $optional_name:literal),* $(,)?])?
    )*) => {
        $(
            $(#[$meta])*
            pub mod $module {
                $(pub const $constant: &str = concat!($prefix, ".", $name);)*
                $($(pub const $optional: &str = concat!($prefix, ".", $optional_name);)*)?
                pub const REQUIRED: &[&str] = &[$($constant),*];
            }
        )*
    };
}

tokens! {
    color "color" {
        BACKGROUND => "background",
        SURFACE => "surface",
        SURFACE_VARIANT => "surface_variant",
        ON_SURFACE => "on_surface",
        ON_SURFACE_MUTED => "on_surface_muted",
        ACCENT => "accent",
        ON_ACCENT => "on_accent",
        ACCENT_TEXT => "accent_text",
        SECONDARY => "secondary",
        ON_SECONDARY => "on_secondary",
        BORDER => "border",
        FOCUS_RING => "focus_ring",
        DANGER => "danger",
        ON_DANGER => "on_danger",
        WARNING => "warning",
        ON_WARNING => "on_warning",
        SUCCESS => "success",
        ON_SUCCESS => "on_success",
        INFO => "info",
        ON_INFO => "on_info",
        SHADOW => "shadow",
        SELECTION => "selection",
    } [
        TEXT_SELECTED => "text_selected",
        GHOST => "ghost",
    ]
    space "space" {
        XS => "xs",
        SM => "sm",
        MD => "md",
        LG => "lg",
        XL => "xl",
    } [
        CONTROL_HEIGHT => "control_height",
        CONTROL_PADDING_Y => "control_padding_y",
        MARK => "mark",
        SWITCH_WIDTH => "switch_width",
        SWITCH_HEIGHT => "switch_height",
        SWITCH_THUMB => "switch_thumb",
        TABLE_ROW => "table_row",
        TABLE_HEADER => "table_header",
        TREE_ROW => "tree_row",
        TREE_INDENT => "tree_indent",
    ]
    radius "radius" {
        SM => "sm",
        MD => "md",
        LG => "lg",
        FULL => "full",
    }
    elevation "elevation" {
        NONE => "none",
        LOW => "low",
        HIGH => "high",
    }
    /// The `type.*` tokens: font, size and line height.
    typography "type" {
        BODY => "body",
        CAPTION => "caption",
        TITLE => "title",
        HEADING => "heading",
        MONO => "mono",
        STRONG => "strong",
        EMPHASIS => "emphasis",
        STRONG_EMPHASIS => "strong_emphasis",
    }
    motion "motion" {
        NONE => "none",
    } [
        QUICK => "quick",
        SPRING => "spring",
    ]
}

/// `color.on_surface` without its category: the key in the theme file's `[color]` table.
pub fn short_name(token: &str) -> &str {
    token.split_once('.').map_or(token, |(_, name)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_carry_their_category() {
        assert_eq!(color::ON_SURFACE, "color.on_surface");
        assert_eq!(typography::BODY, "type.body");
        assert_eq!(motion::QUICK, "motion.quick");
        assert_eq!(short_name(radius::FULL), "full");
        assert_eq!(color::REQUIRED.len(), 22);
    }
}
