use thiserror::Error;

#[derive(Debug, Error)]
#[error(transparent)]
pub enum SyntaxError {
    #[error("Unexpected EOF")]
    UnexpectedEOF { text: String },

    #[error("Unexpected character: {unexpected:?}")]
    UnexpectedChar { text: String, unexpected: char },
}
