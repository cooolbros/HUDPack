use std::{cmp::Ordering, ops::Range, sync::Arc};

use annotate_snippets::{AnnotationKind, Group, Level, Snippet};
use thiserror::Error;

const LINES: usize = 8;

#[derive(Debug, Error)]
#[error(transparent)]
pub enum SyntaxError {
    #[error("Unexpected EOF")]
    UnexpectedEOF { text: Arc<String> },

    #[error("Unexpected character: {unexpected:?}")]
    UnexpectedChar { text: Arc<String>, unexpected: char, range: Range<usize> },
}

impl<'a> SyntaxError {
    pub fn render(path: String, text: &str, range: Range<usize>, message: String) -> Group<'a> {
        fn get_source_range(bytes: &[u8], range: &Range<usize>) -> Range<usize> {
            let start = match bytes[..range.start].iter().rev().enumerate().filter(|(_index, byte)| **byte == b'\n').take(LINES / 2).last() {
                Some((index, _byte)) => range.start - index,
                None => 0,
            };

            let end = match bytes[range.end..].iter().enumerate().filter(|(_index, byte)| **byte == b'\n').take(LINES / 2).last() {
                Some((index, _byte)) => range.end + index - if bytes[range.end + index - 1] == b'\r' { 1 } else { 0 },
                None => bytes.len() - 1,
            };

            start..end
        }

        fn get_line_at_index(text: &str, index: usize) -> usize {
            let index = index.min(text.len());

            let mut lines = Vec::new();
            let mut i = 0;

            for line in text.split_inclusive('\n') {
                let len = line.len();
                lines.push(i..i + len);
                i += len;
            }

            if lines.is_empty() {
                return 0;
            }

            lines
                .binary_search_by(|range| {
                    if index > range.end {
                        Ordering::Less
                    } else if index < range.start {
                        Ordering::Greater
                    } else {
                        Ordering::Equal
                    }
                })
                .unwrap()
        }

        let Range { start: source_start, end: source_end } = get_source_range(text.as_bytes(), &range);
        let source = text[source_start..source_end].to_string();

        let annotation_start = range.start - source_start;
        let annotation_end = range.end - source_start;

        Level::ERROR.primary_title(message.clone()).element(
            Snippet::source(source)
                .path(path)
                .line_start(get_line_at_index(text, source_start) + 1)
                .fold(false)
                .annotation(AnnotationKind::Primary.span(annotation_start..annotation_end).label(message)),
        )
    }

    pub fn report(self, path: String) -> Group<'a> {
        match self {
            SyntaxError::UnexpectedEOF { text, .. } => {
                let bytes = text.as_bytes();

                let text_start = match bytes.iter().rev().enumerate().filter(|(_index, byte)| **byte == b'\n').take(LINES / 2).last() {
                    Some((index, _byte)) => text.len() - index,
                    None => 0,
                };

                let source = text[text_start..].to_string();
                let line_start = bytes[..text_start].iter().filter(|b| **b == b'\n').count();

                let annotation_start = source.len() - 1;
                let annotation_end = annotation_start + 1;

                Level::ERROR.primary_title("Unexpected EOF").element(
                    Snippet::source(source)
                        .path(path)
                        .line_start(line_start + 1)
                        .fold(false)
                        .annotation(AnnotationKind::Primary.span(annotation_start..annotation_end).label("Unexpected EOF")),
                )
            }
            SyntaxError::UnexpectedChar { text, unexpected, range } => {
                SyntaxError::render(path, &text, range, format!("Unexpected character: {:#?}", unexpected))
            }
        }
    }
}
