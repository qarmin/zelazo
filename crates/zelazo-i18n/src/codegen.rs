use std::fmt::Write as _;

use fluent_syntax::{
    ast::{Entry, Expression, InlineExpression, Pattern, PatternElement},
    parser::parse,
};

#[derive(Debug, thiserror::Error)]
#[error("the Fluent source does not parse: {0}")]
pub struct IdError(pub String);

/// A message of a Fluent source as generated code sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageInfo {
    pub id: String,
    /// The id as a Rust constant: `settings-title` is `SETTINGS_TITLE`.
    pub name: String,
    /// The variables its value and attributes use, in order of first use, each once: what a caller must pass.
    pub variables: Vec<String>,
}

/// The ids of the messages in a Fluent source, in order.
pub fn message_ids(source: &str) -> Result<Vec<String>, IdError> {
    Ok(messages(source)?.into_iter().map(|message| message.id).collect())
}

/// The messages of a Fluent source in order, with the variables each one takes: what a `build.rs` turns into typed
/// constants, so a call with a misspelled id or a missing argument does not compile.
pub fn messages(source: &str) -> Result<Vec<MessageInfo>, IdError> {
    let resource = parse(source).map_err(|(_, errors)| IdError(format!("{errors:?}")))?;
    Ok(resource
        .body
        .iter()
        .filter_map(|entry| match entry {
            Entry::Message(message) => {
                let mut variables = Vec::new();
                let patterns = message
                    .value
                    .iter()
                    .chain(message.attributes.iter().map(|attribute| &attribute.value));
                for pattern in patterns {
                    pattern_variables(pattern, &mut variables);
                }
                Some(MessageInfo {
                    id: message.id.name.to_owned(),
                    name: constant_name(message.id.name),
                    variables,
                })
            }
            _ => None,
        })
        .collect())
}

fn constant_name(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

fn pattern_variables(pattern: &Pattern<&str>, found: &mut Vec<String>) {
    for element in &pattern.elements {
        if let PatternElement::Placeable { expression } = element {
            expression_variables(expression, found);
        }
    }
}

fn expression_variables(expression: &Expression<&str>, found: &mut Vec<String>) {
    match expression {
        Expression::Select { selector, variants } => {
            inline_variables(selector, found);
            for variant in variants {
                pattern_variables(&variant.value, found);
            }
        }
        Expression::Inline(inline) => inline_variables(inline, found),
    }
}

fn inline_variables(inline: &InlineExpression<&str>, found: &mut Vec<String>) {
    match inline {
        InlineExpression::VariableReference { id } => {
            if !found.iter().any(|known| known == id.name) {
                found.push(id.name.to_owned());
            }
        }
        InlineExpression::FunctionReference { arguments, .. } => {
            let named = arguments.named.iter().map(|argument| &argument.value);
            for argument in arguments.positional.iter().chain(named) {
                inline_variables(argument, found);
            }
        }
        InlineExpression::Placeable { expression } => expression_variables(expression, found),
        InlineExpression::StringLiteral { .. }
        | InlineExpression::NumberLiteral { .. }
        | InlineExpression::MessageReference { .. }
        | InlineExpression::TermReference { .. } => {}
    }
}

/// Rust source with one constant per message id (`settings-title` becomes `SETTINGS_TITLE`), for a `build.rs` to
/// write into `OUT_DIR` and the application to `include!`: a misspelled id then fails to compile.
pub fn rust_constants(source: &str) -> Result<String, IdError> {
    let mut code = String::from("// Generated from the Fluent source by zelazo_i18n::rust_constants; do not edit.\n");
    for message in messages(source)? {
        let _ = writeln!(code, "pub const {}: &str = {:?};", message.name, message.id);
    }
    Ok(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_become_constants_and_terms_and_comments_are_skipped() {
        let source = "# a comment\n-brand = Zelazo\nsettings-title = Settings of { -brand }\nsave = Save\n";
        assert_eq!(message_ids(source).unwrap(), ["settings-title", "save"]);
        let code = rust_constants(source).unwrap();
        assert!(code.contains("pub const SETTINGS_TITLE: &str = \"settings-title\";"));
        assert!(code.contains("pub const SAVE: &str = \"save\";"));
    }

    #[test]
    fn a_message_lists_its_variables_once_in_order_of_use() {
        let source = "files = { $count ->\n    [one] One file in { $dir }\n   *[other] { $count } files in { $dir }\n}\n\
            .title = { NUMBER($size, style: \"percent\") } of { $dir }\nok = OK\n";
        let found = messages(source).unwrap();
        assert_eq!(found[0].variables, ["count", "dir", "size"]);
        assert_eq!((found[1].name.as_str(), found[1].variables.len()), ("OK", 0));
    }
}
