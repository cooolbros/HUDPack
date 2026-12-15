use std::{collections::HashSet, fmt::Write, sync::Arc};

use annotate_snippets::Group;
use thiserror::Error;

use crate::{
    core::de::error::SyntaxError,
    formatter::{
        EOL, Indentation, Node, Quotes, Span, Text, quote,
        tokeniser::{FormatterToken, FormatterTokeniser, FromFormatterToken},
    },
};

#[derive(Debug)]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify, serde::Deserialize), tsify(rename = "VDFParseConfig"), serde(rename_all = "camelCase"))]
pub struct ParseConfig {
    pub multiline_values: MultilineValues,
}

#[derive(Debug)]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify, serde::Deserialize), serde(rename_all = "lowercase"))]
pub enum MultilineValues {
    All,
    None,
    Keys(HashSet<String>),
}

#[derive(Debug)]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify, serde::Deserialize), tsify(rename = "VDFFormatConfig"), serde(rename_all = "camelCase"))]
pub struct FormatConfig {
    pub eol: EOL,
    pub indentation: Indentation,
    pub tabs: i8,
    pub quotes: Quotes,
    pub insert_newline_before_objects: bool,
    pub insert_open_brace_on_new_line: bool,
    pub insert_final_newline: bool,
}

pub struct KeyValues(Vec<Node<KeyValue>>);

pub struct KeyValue {
    key: Span<Text>,
    value: Value,
    conditional: Option<String>,
    comment: Option<String>,
}

pub enum Value {
    String(Span<Text>),
    KeyValues(KeyValues),
}

#[derive(Debug, Error)]
#[error(transparent)]
pub enum VDFSyntaxError {
    SyntaxError(#[from] SyntaxError),

    #[error("Unexpected token: {token:?}")]
    UnexpectedToken {
        text: Arc<String>,
        token: FormatterToken,
    },
}

impl FromFormatterToken for VDFSyntaxError {
    fn from_token(text: Arc<String>, token: FormatterToken) -> Self {
        VDFSyntaxError::UnexpectedToken { text, token }
    }
}

impl<'a> VDFSyntaxError {
    pub fn report(self, path: String) -> Group<'a> {
        match self {
            VDFSyntaxError::SyntaxError(syntax_error) => syntax_error.report(path),
            VDFSyntaxError::UnexpectedToken { text, token } => {
                let start = token.range().start;
                let (name, content) = token.name();
                let end = start + content.len();
                SyntaxError::render(path, &text, start..end, format!("Unexpected {} '{}'", name, content))
            }
        }
    }
}

pub fn parse(text: String, config: ParseConfig) -> Result<KeyValues, VDFSyntaxError> {
    fn parse_object(tokeniser: &mut FormatterTokeniser<VDFSyntaxError>, config: &ParseConfig, is_object: bool) -> Result<KeyValues, VDFSyntaxError> {
        let mut nodes: Vec<Node<KeyValue>> = Vec::new();

        loop {
            tokeniser.allow_multiline_string = false;
            match tokeniser.next() {
                Some(token) => {
                    match token? {
                        FormatterToken::String(key) => {
                            let value: Value;
                            let mut conditional: Option<String>;
                            let comment: Option<String>;

                            tokeniser.allow_multiline_string = match &config.multiline_values {
                                MultilineValues::All => true,
                                MultilineValues::None => false,
                                MultilineValues::Keys(keys) => keys.iter().any(|k| k.eq_ignore_ascii_case(&key.value.string)),
                            };

                            match tokeniser.next_token()? {
                                FormatterToken::String(span) => {
                                    value = Value::String(span);
                                    // This should cause SyntaxError if conditional is on next line,
                                    // do not consume FormatterToken::NewLine tokens or
                                    // comment on next line will be attached to this node
                                    conditional = tokeniser.conditional(false);
                                    comment = tokeniser.comment(false);
                                }
                                FormatterToken::OpenBrace(..) => {
                                    value = Value::KeyValues(parse_object(tokeniser, config, true)?);
                                    conditional = None;
                                    comment = None;
                                }
                                FormatterToken::CloseBrace(span) => {
                                    return Err(VDFSyntaxError::UnexpectedToken { text: tokeniser.text.clone(), token: FormatterToken::CloseBrace(span) });
                                }
                                FormatterToken::Conditional(span) => {
                                    conditional = Some(span.value);
                                    match tokeniser.next_token()? {
                                        FormatterToken::String(span) => {
                                            value = Value::String(span);
                                            conditional = tokeniser.conditional(false).or(conditional);
                                            comment = tokeniser.comment(false);
                                        }
                                        FormatterToken::OpenBrace(..) => {
                                            value = Value::KeyValues(parse_object(tokeniser, config, true)?);
                                            comment = None;
                                        }
                                        FormatterToken::Comment(span) => {
                                            comment = Some(span.value);
                                            match tokeniser.next_token()? {
                                                FormatterToken::OpenBrace(..) => {
                                                    value = Value::KeyValues(parse_object(tokeniser, config, true)?);
                                                }
                                                token => return Err(VDFSyntaxError::UnexpectedToken { text: tokeniser.text.clone(), token }),
                                            }
                                        }
                                        FormatterToken::NewLine(..) => unreachable!(),
                                        token => return Err(VDFSyntaxError::UnexpectedToken { text: tokeniser.text.clone(), token }),
                                    }
                                }
                                FormatterToken::Comment(span) => {
                                    comment = Some(span.value);
                                    match tokeniser.next_token()? {
                                        FormatterToken::OpenBrace(..) => {
                                            value = Value::KeyValues(parse_object(tokeniser, config, true)?);
                                            conditional = None;
                                        }
                                        token => return Err(VDFSyntaxError::UnexpectedToken { text: tokeniser.text.clone(), token }),
                                    }
                                }
                                FormatterToken::NewLine(..) => unreachable!(),
                            }

                            nodes.push(Node::Value(KeyValue { key, value, conditional, comment }));
                        }
                        FormatterToken::CloseBrace(..) if is_object => break,
                        FormatterToken::Comment(comment) => {
                            nodes.push(Node::Comment(comment.value));
                        }
                        FormatterToken::NewLine(..) => continue,
                        token => return Err(VDFSyntaxError::UnexpectedToken { text: tokeniser.text.clone(), token }),
                    }
                }
                None => {
                    if is_object {
                        return Err(VDFSyntaxError::SyntaxError(SyntaxError::UnexpectedEOF { text: tokeniser.text.clone() }));
                    } else {
                        break;
                    }
                }
            }
        }

        Ok(KeyValues(nodes))
    }

    let text = Arc::new(text);
    let mut tokeniser = FormatterTokeniser::<VDFSyntaxError>::new(&text);
    parse_object(&mut tokeniser, &config, false)
}

pub fn stringify(key_values: KeyValues, config: FormatConfig) -> String {
    fn stringify_object(text: &mut String, config: &FormatConfig, key_values: &KeyValues, depth: usize) {
        if key_values.0.is_empty() {
            return;
        }

        let last_index = key_values.0.len() - 1;

        let longest_key_len = key_values
            .0
            .iter()
            .filter_map(|node| {
                match node {
                    Node::Value(KeyValue { key, value: Value::String(_), .. }) => Some(config.quotes.len(&key.value)),
                    _ => None,
                }
            })
            .max()
            .unwrap_or(0);

        for (index, node) in key_values.0.iter().enumerate() {
            match node {
                Node::Comment(comment) => {
                    // Insert NewLine before comment if all:
                    // - config.insert_newline_before_objects == true
                    // - The current node is not the first node
                    // - The previous node is not a comment
                    // - The next non-comment node has a value of KeyValues(..)
                    //
                    // Insert NewLine on behalf of next object, so that the comment is
                    // printed immediately above object without NewLine and NewLine
                    // is printed above block comment(s)
                    if config.insert_newline_before_objects
                        && index != 0
                        && !matches!(key_values.0[index - 1], Node::Comment(..))
                        && matches!(
                            &key_values.0[index..].iter().find_map(|node| {
                                match node {
                                    Node::Comment(_) => None,
                                    Node::Value(key_value) => Some(key_value),
                                }
                            }),
                            Some(KeyValue { value: Value::KeyValues(..), .. })
                        )
                    {
                        let _ = write!(text, "{}", config.eol);
                    }

                    // Indentation
                    for _ in 0..depth {
                        let _ = write!(text, "{}", config.indentation);
                    }

                    let _ = write!(text, "//{}", comment.trim_end());
                }
                Node::Value(key_value) => {
                    match &key_value.value {
                        Value::String(value) => {
                            if config.insert_newline_before_objects
                                && index != 0
                                && matches!(key_values.0[index - 1], Node::Value(KeyValue { value: Value::KeyValues(..), .. }))
                            {
                                let _ = write!(text, "{}", config.eol);
                            }

                            // Indentation
                            for _ in 0..depth {
                                let _ = write!(text, "{}", config.indentation);
                            }

                            // Key
                            let quote_key = match config.quotes {
                                Quotes::All => true,
                                Quotes::Auto => quote(&key_value.key.value.string),
                                Quotes::Preserve => key_value.key.value.quoted,
                            };

                            if quote_key {
                                let _ = write!(text, "\"{}\"", key_value.key.value.string);
                            } else {
                                let _ = write!(text, "{}", key_value.key.value.string);
                            }

                            // Whitespace
                            if config.tabs == -1 {
                                let _ = write!(text, " ");
                            } else {
                                let config_tabs = config.tabs.max(0) as usize;
                                let quotes_len = if quote_key { 2 } else { 0 };

                                match config.indentation {
                                    Indentation::Tabs => {
                                        let mut tabs = 0;

                                        // Floor the character length difference between the longest and current to get the tabs required
                                        tabs += longest_key_len / 4 - (key_value.key.value.string.chars().count() + quotes_len) / 4;

                                        // Add another tab to account for keys that are already a multiple of the tab size (such as "blue_active_xpos_minmode" for tab size 4), and prevent syntax error
                                        tabs += 1;

                                        // Add the configured tabs
                                        tabs += config_tabs;

                                        let _ = write!(text, "{}", "\t".repeat(tabs));
                                    }
                                    Indentation::Spaces { tab_size } => {
                                        let mut spaces = 0;

                                        // Round the longest key length up to the nearest multiple of the tab size (e.g. 4)
                                        spaces += longest_key_len.next_multiple_of(tab_size);

                                        // Add another tab to account for keys that are already a multiple of the tab size (such as "blue_active_xpos_minmode" for tab size 4), and prevent syntax error
                                        spaces += tab_size;

                                        // Subtract the current key length
                                        spaces -= key_value.key.value.string.chars().count() + quotes_len;

                                        // Add the configured tabs
                                        spaces += config_tabs * tab_size;

                                        let _ = write!(text, "{}", " ".repeat(spaces));
                                    }
                                }
                            }

                            // Value
                            let quote_value = match config.quotes {
                                Quotes::All => true,
                                Quotes::Auto => quote(&value.value.string),
                                Quotes::Preserve => value.value.quoted,
                            };

                            if quote_value {
                                let _ = write!(text, "\"{}\"", value.value.string);
                            } else {
                                let _ = write!(text, "{}", value.value.string);
                            }

                            // Conditional
                            if let Some(conditional) = &key_value.conditional {
                                let _ = write!(text, " {}", conditional);
                            }

                            // Comment
                            if let Some(comment) = &key_value.comment {
                                let _ = write!(text, "{}//{}", config.indentation, comment.trim_end());
                            }
                        }
                        Value::KeyValues(value) => {
                            // NewLine
                            if config.insert_newline_before_objects && index != 0 && matches!(key_values.0[index - 1], Node::Value(..)) {
                                let _ = write!(text, "{}", config.eol);
                            }

                            // Indentation
                            for _ in 0..depth {
                                let _ = write!(text, "{}", config.indentation);
                            }

                            // Key
                            let quote_key = match config.quotes {
                                Quotes::All => true,
                                Quotes::Auto => quote(&key_value.key.value.string),
                                Quotes::Preserve => key_value.key.value.quoted,
                            };

                            if quote_key {
                                let _ = write!(text, "\"{}\"", key_value.key.value.string);
                            } else {
                                let _ = write!(text, "{}", key_value.key.value.string);
                            }

                            // Conditional
                            if let Some(conditional) = &key_value.conditional {
                                let _ = write!(text, " {}", conditional);
                            }

                            // '{'
                            if config.insert_open_brace_on_new_line {
                                // Comment
                                if let Some(comment) = &key_value.comment {
                                    let _ = write!(text, "{}//{}", config.indentation, comment.trim_end());
                                }

                                // NewLine
                                let _ = write!(text, "{}", config.eol);

                                // Indentation
                                for _ in 0..depth {
                                    let _ = write!(text, "{}", config.indentation);
                                }

                                let _ = write!(text, "{{{}", config.eol);
                            } else {
                                let _ = write!(text, " {{");

                                // Comment
                                if let Some(comment) = &key_value.comment {
                                    let _ = write!(text, "{}//{}", config.indentation, comment.trim_end());
                                }

                                // NewLine
                                let _ = write!(text, "{}", config.eol);
                            }

                            // Value
                            stringify_object(text, config, value, depth + 1);

                            // '}'
                            for _ in 0..depth {
                                let _ = write!(text, "{}", config.indentation);
                            }
                            let _ = write!(text, "}}");
                        }
                    }
                }
            }

            if depth != 0 || index != last_index || config.insert_final_newline {
                let _ = write!(text, "{}", config.eol);
            }
        }
    }

    let mut text = String::new();
    stringify_object(&mut text, &config, &key_values, 0);
    text
}

pub fn format(text: String, parse_config: ParseConfig, config: FormatConfig) -> Result<String, VDFSyntaxError> {
    Ok(stringify(parse(text, parse_config)?, config))
}
