use std::{fmt::Display, ops::Range};

use derive_more::Display;
use regex::regex;

pub mod hudanimations;
pub mod tokeniser;
pub mod vdf;

#[derive(Debug)]
pub enum Node<T> {
    Comment(String),
    Value(T),
}

#[derive(Debug)]
pub struct Span<T> {
    pub value: T,
    pub range: Range<usize>,
}

#[derive(Debug)]
pub struct Text {
    string: String,
    quoted: bool,
}

impl AsRef<Text> for Text {
    fn as_ref(&self) -> &Text {
        self
    }
}

#[derive(Debug, Display)]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify, serde::Deserialize), serde(rename_all = "lowercase"))]
pub enum EOL {
    #[display("\n")]
    LF,
    #[display("\r\n")]
    CRLF,
}

#[derive(Debug, Default)]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify, serde::Deserialize))]
pub enum Indentation {
    #[default]
    Tabs,
    Spaces {
        tab_size: usize,
    },
}

impl Display for Indentation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Indentation::Tabs => write!(f, "\t"),
            Indentation::Spaces { tab_size } => {
                for _ in 0..*tab_size {
                    write!(f, " ")?;
                }

                Ok(())
            }
        }
    }
}

#[derive(Debug, Default)]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify, serde::Deserialize), serde(rename_all = "lowercase"))]
pub enum Quotes {
    #[default]
    All,
    Auto,
    Preserve,
}

impl Quotes {
    pub fn len<T: AsRef<Text>>(&self, as_text: &T) -> usize {
        fn quotes_len(quote: bool) -> usize {
            if quote { 2 } else { 0 }
        }

        let text = as_text.as_ref();

        text.string.chars().count()
            + match self {
                Quotes::All => 2,
                Quotes::Auto => quotes_len(quote(&text.string)),
                Quotes::Preserve => quotes_len(text.quoted),
            }
    }
}

pub fn quote(str: &str) -> bool {
    if str.is_empty() || regex!(r"\s").is_match(str) {
        return true;
    }

    let trimmed = str.trim();
    let contains = trimmed.contains('{') || trimmed.contains('}');
    let start = trimmed.starts_with('"') || trimmed.starts_with('[') || trimmed.starts_with("//");
    let end = trimmed.ends_with('"');

    contains || start || end
}
