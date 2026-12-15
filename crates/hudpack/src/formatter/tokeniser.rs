use std::{iter::Peekable, ops::Range, str::Chars, sync::Arc};

use enum_common_fields::EnumCommonFields;

use crate::{
    core::de::error::SyntaxError,
    formatter::{Span, Text},
};

#[derive(Debug, EnumCommonFields)]
#[common_field(range: Range<usize>)]
pub enum FormatterToken {
    String(Span<Text>),
    OpenBrace(Span<()>),
    CloseBrace(Span<()>),
    Conditional(Span<String>),
    Comment(Span<String>),
    NewLine(Span<()>),
}

#[derive(Debug)]
pub struct FormatterTokeniser<'text, E>
where
    E: From<SyntaxError> + FromFormatterToken,
{
    pub text: Arc<String>,
    chars: Peekable<Chars<'text>>,
    pub allow_multiline_string: bool,
    index: usize,
    peeked: Option<Option<Result<FormatterToken, E>>>,
}

pub trait FromFormatterToken {
    fn from_token(text: Arc<String>, token: FormatterToken) -> Self;
}

impl FormatterToken {
    pub fn name(self) -> (&'static str, String) {
        match self {
            FormatterToken::String(span) => ("string", span.value.string),
            FormatterToken::OpenBrace(..) => ("open brace", String::from("{")),
            FormatterToken::CloseBrace(..) => ("close brace", String::from("}")),
            FormatterToken::Conditional(span) => ("conditional", span.value),
            FormatterToken::Comment(span) => ("comment", span.value),
            FormatterToken::NewLine(..) => ("newline", String::from("\\n")),
        }
    }
}

impl<'text, E> Iterator for FormatterTokeniser<'text, E>
where
    E: From<SyntaxError> + FromFormatterToken,
{
    type Item = Result<FormatterToken, E>;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(token) = self.peeked.take() {
            return token;
        }

        let char = loop {
            match self.next_char()? {
                // '\v' | '\f'
                ' ' | '\t' | '\r' => continue,
                char => break char,
            }
        };

        Some(match char {
            '\n' => {
                let range = self.index - 1..self.index;
                debug_assert_eq!("\n", &self.text[range.clone()]);
                Ok(FormatterToken::NewLine(Span { value: (), range }))
            }
            '{' => {
                let range = self.index - 1..self.index;
                debug_assert_eq!("{", &self.text[range.clone()]);
                Ok(FormatterToken::OpenBrace(Span { value: (), range }))
            }
            '}' => {
                let range = self.index - 1..self.index;
                debug_assert_eq!("}", &self.text[range.clone()]);
                Ok(FormatterToken::CloseBrace(Span { value: (), range }))
            }
            '"' => {
                let outer_start = self.index - 1;
                let inner_start = self.index;
                loop {
                    match self.next_char() {
                        Some('"') => break,
                        Some('\\') => {
                            if self.next_char().is_none() {
                                return Some(Err(E::from(SyntaxError::UnexpectedEOF { text: self.text.clone() })));
                            }
                        }
                        Some('\n') if !self.allow_multiline_string => {
                            return Some(Err(E::from(SyntaxError::UnexpectedChar {
                                text: self.text.clone(),
                                unexpected: '\n',
                                range: outer_start..self.index - 1,
                            })));
                        }
                        Some(_) => continue,
                        None => return Some(Err(E::from(SyntaxError::UnexpectedEOF { text: self.text.clone() }))),
                    }
                }
                let inner_end = self.index - 1;
                let outer_end = self.index;
                Ok(FormatterToken::String(Span {
                    value: Text { string: self.text[inner_start..inner_end].to_string(), quoted: true },
                    range: outer_start..outer_end,
                }))
            }
            '[' => {
                let start = self.index - 1;
                loop {
                    match self.next_char() {
                        Some(']') => break,
                        Some('\n') => {
                            return Some(Err(E::from(SyntaxError::UnexpectedChar { text: self.text.clone(), unexpected: '\n', range: start..self.index - 1 })));
                        }
                        Some(_) => continue,
                        None => return Some(Err(E::from(SyntaxError::UnexpectedEOF { text: self.text.clone() }))),
                    }
                }
                let end = self.index;
                Ok(FormatterToken::Conditional(Span { value: self.text[start..end].to_string(), range: start..end }))
            }
            '/' if matches!(self.chars.peek(), Some('/')) => {
                self.next_char();
                let start = self.index;
                while let Some(char) = self.next_char() {
                    match char {
                        '\r' | '\n' => break,
                        _ => continue,
                    }
                }
                let end = self.index;
                debug_assert_eq!("//", &self.text[start - 2..start]);
                Ok(FormatterToken::Comment(Span { value: self.text[start..end].to_string(), range: start..end }))
            }
            _ => {
                let start = self.index - 1;
                while let Some(char) = self.chars.peek() {
                    match char {
                        ' ' | '\t' | '\r' | '\n' | '"' | '{' | '}' => break,
                        _ => {
                            self.next_char();
                        }
                    }
                }
                let end = self.index;
                Ok(FormatterToken::String(Span { value: Text { string: self.text[start..end].to_string(), quoted: false }, range: start..end }))
            }
        })
    }
}

impl<'text, E> FormatterTokeniser<'text, E>
where
    E: From<SyntaxError> + FromFormatterToken,
{
    pub fn new(text: &'text Arc<String>) -> Self {
        FormatterTokeniser { text: text.clone(), chars: text.chars().peekable(), allow_multiline_string: false, index: 0, peeked: None }
    }

    fn next_char(&mut self) -> Option<char> {
        let char = self.chars.next()?;
        self.index += char.len_utf8();
        Some(char)
    }

    pub fn next_if_map<R>(&mut self, f: impl FnOnce(FormatterToken) -> Result<R, FormatterToken>) -> Option<R> {
        match self.peeked.take().unwrap_or_else(|| self.next()) {
            Some(Ok(token)) => {
                match f(token) {
                    Ok(value) => Some(value),
                    Err(token) => {
                        self.peeked.replace(Some(Ok(token)));
                        None
                    }
                }
            }
            token => {
                self.peeked.replace(token);
                None
            }
        }
    }

    pub fn next_token(&mut self) -> Result<FormatterToken, E> {
        self.find_map(|token| {
            match token {
                Ok(FormatterToken::NewLine(..)) => None,
                Ok(token) => Some(Ok(token)),
                Err(err) => Some(Err(err)),
            }
        })
        .ok_or(SyntaxError::UnexpectedEOF { text: self.text.clone() })?
    }

    pub fn next_string(&mut self) -> Result<Span<Text>, E> {
        match self.next_token()? {
            FormatterToken::String(span) => Ok(span),
            token => Err(E::from_token(self.text.clone(), token)),
        }
    }

    pub fn conditional(&mut self, skip_newlines: bool) -> Option<String> {
        loop {
            let conditional = self.next_if_map(|token| {
                match token {
                    FormatterToken::Conditional(conditional) => Ok(Some(conditional)),
                    FormatterToken::NewLine(..) if skip_newlines => Ok(None),
                    token => Err(token),
                }
            });

            match conditional {
                Some(Some(conditional)) => return Some(conditional.value),
                Some(None) => continue,
                None => return None,
            }
        }
    }

    pub fn comment(&mut self, skip_newlines: bool) -> Option<String> {
        loop {
            let comment = self.next_if_map(|token| {
                match token {
                    FormatterToken::Comment(comment) => Ok(Some(comment)),
                    FormatterToken::NewLine(..) if skip_newlines => Ok(None),
                    token => Err(token),
                }
            });

            match comment {
                Some(Some(comment)) => return Some(comment.value),
                Some(None) => continue,
                None => return None,
            }
        }
    }
}
