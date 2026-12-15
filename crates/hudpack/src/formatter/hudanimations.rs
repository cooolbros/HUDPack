use std::fmt::Write;
use std::num::ParseFloatError;
use std::ops::Range;
use std::sync::Arc;

use annotate_snippets::Group;
use derive_more::AsRef;
use enum_common_fields::EnumCommonFields;
use thiserror::Error;

use crate::formatter::tokeniser::FromFormatterToken;
use crate::formatter::{Quotes, Span, Text, quote};
use crate::{
    core::de::error::SyntaxError,
    formatter::{
        EOL, Indentation, Node,
        tokeniser::{FormatterToken, FormatterTokeniser},
    },
};

#[derive(Debug)]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify, serde::Deserialize), tsify(rename = "HUDAnimationsFormatConfig"), serde(rename_all = "camelCase"))]
pub struct FormatConfig {
    pub eol: EOL,
    pub indentation: Indentation,
    pub tabs: i8,
    pub quotes: Quotes,
    pub layout_scope: LayoutScope,
    pub fix_unknown_interpolator: bool,
    pub insert_open_brace_on_new_line: bool,
    pub insert_new_line_after_event: bool,
    pub insert_final_newline: bool,
}

#[derive(Debug, Default)]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify, serde::Deserialize), serde(rename_all = "lowercase"))]
pub enum LayoutScope {
    #[default]
    Event,
    File,
}

pub struct HUDAnimations(pub Vec<Node<Event>>);

pub struct Event {
    keyword: Span<Text>,
    name: Span<Text>,
    conditional: Option<String>,
    comment: Option<String>,
    animations: Vec<Node<Animation>>,
}

#[rustfmt::skip]
#[derive(Debug, EnumCommonFields)]
#[common_field(conditional: Option<String>)]
#[common_field(comment: Option<String>)]
pub enum Animation {
    Animate { keyword: Span<Text>, element: Span<Text>, property: Span<Text>, value: Span<Text>, interpolator: Span<Interpolator>, delay: Span<Float>, duration: Span<Float>, conditional: Option<String>, comment: Option<String> },
    RunEvent { keyword: Span<Text>, event: Span<Text>, delay: Span<Float>, conditional: Option<String>, comment: Option<String> },
    StopEvent { keyword: Span<Text>, event: Span<Text>, delay: Span<Float>, conditional: Option<String>, comment: Option<String> },
    SetVisible { keyword: Span<Text>, element: Span<Text>, visible: Span<Bit>, delay: Span<Float>, conditional: Option<String>, comment: Option<String> },
    FireCommand { keyword: Span<Text>, delay: Span<Float>, command: Span<Text>, conditional: Option<String>, comment: Option<String> },
    RunEventChild { keyword: Span<Text>, element: Span<Text>, event: Span<Text>, delay: Span<Float>, conditional: Option<String>, comment: Option<String> },
    SetInputEnabled { keyword: Span<Text>, element: Span<Text>, enabled: Span<Bit>, delay: Span<Float>, conditional: Option<String>, comment: Option<String> },
    PlaySound { keyword: Span<Text>, delay: Span<Float>, sound: Span<Text>, conditional: Option<String>, comment: Option<String> },
    StopPanelAnimations { keyword: Span<Text>, element: Span<Text>, delay: Span<Float>, conditional: Option<String>, comment: Option<String> },
    StopAnimation { keyword: Span<Text>, element: Span<Text>, property: Span<Text>, delay: Span<Float>, conditional: Option<String>, comment: Option<String> },
    SetFont { keyword: Span<Text>, element: Span<Text>, property: Span<Text>, font: Span<Text>, delay: Span<Float>, conditional: Option<String>, comment: Option<String> },
    SetTexture { keyword: Span<Text>, element: Span<Text>, property: Span<Text>, texture: Span<Text>, delay: Span<Float>, conditional: Option<String>, comment: Option<String> },
    SetString { keyword: Span<Text>, element: Span<Text>, property: Span<Text>, string: Span<Text>, delay: Span<Float>, conditional: Option<String>, comment: Option<String> },
}

#[derive(Debug, AsRef)]
pub struct Float(Text);

#[derive(Debug, AsRef)]
pub struct Bit(Text);

#[derive(Debug, EnumCommonFields)]
#[common_field(text: Text)]
pub enum Interpolator {
    Linear { text: Text },
    Accel { text: Text },
    DeAccel { text: Text },
    Pulse { text: Text, frequency: Span<Float> },
    Flicker { text: Text, randomness: Span<Float> },
    Spline { text: Text },
    Bounce { text: Text },
    Bias { text: Text, bias: Span<Float> },
    Gain { text: Text, bias: Span<Float> },
    Unknown { text: Text },
}

#[derive(Debug, Error)]
#[error(transparent)]
pub enum HUDAnimationsSyntaxError {
    SyntaxError(#[from] SyntaxError),

    #[error("Unexpected token: {token:?}")]
    UnexpectedToken {
        text: Arc<String>,
        token: FormatterToken,
    },

    #[error("Invalid float: {string}")]
    ParseFloatError {
        text: Arc<String>,
        string: String,
        range: Range<usize>,
        error: ParseFloatError,
    },

    #[error("Invalid bit: {string}")]
    ParseBitError {
        text: Arc<String>,
        string: String,
        range: Range<usize>,
    },
}

impl FromFormatterToken for HUDAnimationsSyntaxError {
    fn from_token(text: Arc<String>, token: FormatterToken) -> Self {
        HUDAnimationsSyntaxError::UnexpectedToken { text, token }
    }
}

impl<'a> HUDAnimationsSyntaxError {
    pub fn report(self, path: String) -> Group<'a> {
        match self {
            HUDAnimationsSyntaxError::SyntaxError(syntax_error) => syntax_error.report(path),
            HUDAnimationsSyntaxError::UnexpectedToken { text, token } => {
                let start = token.range().start;
                let (name, content) = token.name();
                let end = start + content.len();
                SyntaxError::render(path, &text, start..end, format!("Unexpected {} '{}'", name, content))
            }
            HUDAnimationsSyntaxError::ParseFloatError { text, string, range, error: _error } => {
                SyntaxError::render(path, &text, range, format!("Invalid float: {}", string))
            }
            HUDAnimationsSyntaxError::ParseBitError { text, string, range } => SyntaxError::render(path, &text, range, format!("Invalid bit: {}", string)),
        }
    }
}

pub fn parse(text: String) -> Result<HUDAnimations, HUDAnimationsSyntaxError> {
    fn next_float<'text>(tokeniser: &mut FormatterTokeniser<'text, HUDAnimationsSyntaxError>) -> Result<Span<Float>, HUDAnimationsSyntaxError> {
        let span = tokeniser.next_string()?;

        let mut result = String::with_capacity(span.value.string.len());
        let mut seen = false;

        for char in span.value.string.chars() {
            if char == '.' {
                if !seen {
                    result.push(char);
                    seen = true;
                }
            } else {
                result.push(char);
            }
        }

        match span.value.string.parse::<f32>() {
            Ok(_) => Ok(Span { value: Float(span.value), range: span.range }),
            Err(error) => Err(HUDAnimationsSyntaxError::ParseFloatError { text: tokeniser.text.clone(), string: span.value.string, range: span.range, error }),
        }
    }

    fn next_bit<'text>(tokeniser: &mut FormatterTokeniser<'text, HUDAnimationsSyntaxError>) -> Result<Span<Bit>, HUDAnimationsSyntaxError> {
        let span = tokeniser.next_string()?;
        match span.value.string.as_str() {
            "0" | "1" => Ok(Span { value: Bit(span.value), range: span.range }),
            _ => Err(HUDAnimationsSyntaxError::ParseBitError { text: tokeniser.text.clone(), string: span.value.string, range: span.range }),
        }
    }

    let text = Arc::new(text);
    let mut tokeniser = FormatterTokeniser::<HUDAnimationsSyntaxError>::new(&text);
    let mut nodes: Vec<Node<Event>> = Vec::new();

    while let Some(token) = tokeniser.next() {
        match token? {
            FormatterToken::String(event_keyword) if event_keyword.value.string.eq_ignore_ascii_case("event") => {
                // Event Name
                let name = tokeniser.next_string()?;

                // Conditional
                let conditional = tokeniser.conditional(true);

                // Comment
                let comment = tokeniser.comment(true);

                // '{'
                let open_brace = tokeniser.next_token()?;
                if !matches!(open_brace, FormatterToken::OpenBrace(..)) {
                    return Err(HUDAnimationsSyntaxError::UnexpectedToken { text: tokeniser.text, token: open_brace });
                }

                let mut animations: Vec<Node<Animation>> = Vec::new();

                loop {
                    match tokeniser.next_token()? {
                        FormatterToken::String(command) => {
                            animations.push(Node::Value(match command.value.string.to_lowercase().as_ref() {
                                "animate" => {
                                    Animation::Animate {
                                        keyword: command,
                                        element: tokeniser.next_string()?,
                                        property: tokeniser.next_string()?,
                                        value: tokeniser.next_string()?,
                                        interpolator: {
                                            let interpolator = tokeniser.next_string()?;
                                            Span {
                                                value: match interpolator.value.string.to_lowercase().as_ref() {
                                                    "linear" => Interpolator::Linear { text: interpolator.value },
                                                    "accel" => Interpolator::Accel { text: interpolator.value },
                                                    "deaccel" => Interpolator::DeAccel { text: interpolator.value },
                                                    "pulse" => Interpolator::Pulse { text: interpolator.value, frequency: next_float(&mut tokeniser)? },
                                                    "flicker" => Interpolator::Flicker { text: interpolator.value, randomness: next_float(&mut tokeniser)? },
                                                    "spline" => Interpolator::Spline { text: interpolator.value },
                                                    "bounce" => Interpolator::Bounce { text: interpolator.value },
                                                    "bias" => Interpolator::Bias { text: interpolator.value, bias: next_float(&mut tokeniser)? },
                                                    "gain" => Interpolator::Gain { text: interpolator.value, bias: next_float(&mut tokeniser)? },
                                                    _ => Interpolator::Unknown { text: interpolator.value },
                                                },
                                                range: interpolator.range,
                                            }
                                        },
                                        delay: next_float(&mut tokeniser)?,
                                        duration: next_float(&mut tokeniser)?,
                                        conditional: tokeniser.conditional(false),
                                        comment: tokeniser.comment(false),
                                    }
                                }
                                "runevent" => {
                                    Animation::RunEvent {
                                        keyword: command,
                                        event: tokeniser.next_string()?,
                                        delay: next_float(&mut tokeniser)?,
                                        conditional: tokeniser.conditional(false),
                                        comment: tokeniser.comment(false),
                                    }
                                }
                                "stopevent" => {
                                    Animation::StopEvent {
                                        keyword: command,
                                        event: tokeniser.next_string()?,
                                        delay: next_float(&mut tokeniser)?,
                                        conditional: tokeniser.conditional(false),
                                        comment: tokeniser.comment(false),
                                    }
                                }
                                "setvisible" => {
                                    Animation::SetVisible {
                                        keyword: command,
                                        element: tokeniser.next_string()?,
                                        visible: next_bit(&mut tokeniser)?,
                                        delay: next_float(&mut tokeniser)?,
                                        conditional: tokeniser.conditional(false),
                                        comment: tokeniser.comment(false),
                                    }
                                }
                                "firecommand" => {
                                    Animation::FireCommand {
                                        keyword: command,
                                        delay: next_float(&mut tokeniser)?,
                                        command: tokeniser.next_string()?,
                                        conditional: tokeniser.conditional(false),
                                        comment: tokeniser.comment(false),
                                    }
                                }
                                "runeventchild" => {
                                    Animation::RunEventChild {
                                        keyword: command,
                                        element: tokeniser.next_string()?,
                                        event: tokeniser.next_string()?,
                                        delay: next_float(&mut tokeniser)?,
                                        conditional: tokeniser.conditional(false),
                                        comment: tokeniser.comment(false),
                                    }
                                }
                                "setinputenabled" => {
                                    Animation::SetInputEnabled {
                                        keyword: command,
                                        element: tokeniser.next_string()?,
                                        enabled: next_bit(&mut tokeniser)?,
                                        delay: next_float(&mut tokeniser)?,
                                        conditional: tokeniser.conditional(false),
                                        comment: tokeniser.comment(false),
                                    }
                                }
                                "playsound" => {
                                    Animation::PlaySound {
                                        keyword: command,
                                        delay: next_float(&mut tokeniser)?,
                                        sound: tokeniser.next_string()?,
                                        conditional: tokeniser.conditional(false),
                                        comment: tokeniser.comment(false),
                                    }
                                }
                                "stoppanelanimations" => {
                                    Animation::StopPanelAnimations {
                                        keyword: command,
                                        element: tokeniser.next_string()?,
                                        delay: next_float(&mut tokeniser)?,
                                        conditional: tokeniser.conditional(false),
                                        comment: tokeniser.comment(false),
                                    }
                                }
                                "stopanimation" => {
                                    Animation::StopAnimation {
                                        keyword: command,
                                        element: tokeniser.next_string()?,
                                        property: tokeniser.next_string()?,
                                        delay: next_float(&mut tokeniser)?,
                                        conditional: tokeniser.conditional(false),
                                        comment: tokeniser.comment(false),
                                    }
                                }
                                "setfont" => {
                                    Animation::SetFont {
                                        keyword: command,
                                        element: tokeniser.next_string()?,
                                        property: tokeniser.next_string()?,
                                        font: tokeniser.next_string()?,
                                        delay: next_float(&mut tokeniser)?,
                                        conditional: tokeniser.conditional(false),
                                        comment: tokeniser.comment(false),
                                    }
                                }
                                "settexture" => {
                                    Animation::SetTexture {
                                        keyword: command,
                                        element: tokeniser.next_string()?,
                                        property: tokeniser.next_string()?,
                                        texture: tokeniser.next_string()?,
                                        delay: next_float(&mut tokeniser)?,
                                        conditional: tokeniser.conditional(false),
                                        comment: tokeniser.comment(false),
                                    }
                                }
                                "setstring" => {
                                    Animation::SetString {
                                        keyword: command,
                                        element: tokeniser.next_string()?,
                                        property: tokeniser.next_string()?,
                                        string: tokeniser.next_string()?,
                                        delay: next_float(&mut tokeniser)?,
                                        conditional: tokeniser.conditional(false),
                                        comment: tokeniser.comment(false),
                                    }
                                }
                                _ => return Err(HUDAnimationsSyntaxError::UnexpectedToken { text: tokeniser.text, token: FormatterToken::String(command) }),
                            }));
                        }
                        FormatterToken::Comment(comment) => {
                            animations.push(Node::Comment(comment.value));
                        }
                        FormatterToken::NewLine(..) => continue,
                        FormatterToken::CloseBrace(..) => break,
                        token => return Err(HUDAnimationsSyntaxError::UnexpectedToken { text: tokeniser.text, token }),
                    }
                }

                nodes.push(Node::Value(Event { keyword: event_keyword, name, conditional, comment, animations }));
            }
            FormatterToken::Comment(comment) => {
                nodes.push(Node::Comment(comment.value));
            }
            FormatterToken::NewLine(..) => continue,
            token => return Err(HUDAnimationsSyntaxError::UnexpectedToken { text: tokeniser.text, token }),
        }
    }

    Ok(HUDAnimations(nodes))
}

pub fn stringify(hud_animations: HUDAnimations, config: FormatConfig) -> String {
    fn event_key_lengths(event: &Event, config: &FormatConfig) -> [usize; 16] {
        event
            .animations
            .iter()
            .filter_map(|node| {
                match node {
                    Node::Comment(_) => None,
                    Node::Value(animation) => Some(animation),
                }
            })
            .fold([0; 16], |mut key_lengths, animation| {
                struct State<'a> {
                    config: &'a FormatConfig,
                    key_lengths: &'a mut [usize; 16],
                    i: usize,
                }

                fn max_span<T: AsRef<Text>>(state: &mut State, span_as_text: &Span<T>) {
                    state.key_lengths[state.i] = state.key_lengths[state.i].max(state.config.quotes.len(span_as_text.value.as_ref()));
                    state.i += 1;
                }

                fn max_text<T: AsRef<Text>>(state: &mut State, text: &T) {
                    state.key_lengths[state.i] = state.key_lengths[state.i].max(state.config.quotes.len(text.as_ref()));
                    state.i += 1;
                }

                let mut state = State { config, key_lengths: &mut key_lengths, i: 0 };

                match animation {
                    Animation::Animate { keyword, element, property, value, interpolator, delay, duration, .. } => {
                        max_span(&mut state, keyword);
                        max_span(&mut state, element);
                        max_span(&mut state, property);
                        max_span(&mut state, value);
                        match &interpolator.value {
                            Interpolator::Linear { text } => {
                                max_text(&mut state, text);
                            }
                            Interpolator::Accel { text } => {
                                max_text(&mut state, text);
                            }
                            Interpolator::DeAccel { text } => {
                                max_text(&mut state, text);
                            }
                            Interpolator::Pulse { text, frequency } => {
                                max_text(&mut state, text);
                                max_span(&mut state, frequency);
                            }
                            Interpolator::Flicker { text, randomness } => {
                                max_text(&mut state, text);
                                max_span(&mut state, randomness);
                            }
                            Interpolator::Spline { text } => {
                                max_text(&mut state, text);
                            }
                            Interpolator::Bounce { text } => {
                                max_text(&mut state, text);
                            }
                            Interpolator::Bias { text, bias } => {
                                max_text(&mut state, text);
                                max_span(&mut state, bias);
                            }
                            Interpolator::Gain { text, bias } => {
                                max_text(&mut state, text);
                                max_span(&mut state, bias);
                            }
                            Interpolator::Unknown { text } => {
                                if config.fix_unknown_interpolator {
                                    max_text(&mut state, &Text { string: "Linear".to_string(), quoted: text.quoted })
                                } else {
                                    max_span(&mut state, &Span { value: text, range: interpolator.range.clone() });
                                }
                            }
                        }
                        max_span(&mut state, delay);
                        max_span(&mut state, duration);
                    }
                    Animation::RunEvent { keyword, event, delay, .. } => {
                        max_span(&mut state, keyword);
                        max_span(&mut state, event);
                        max_span(&mut state, delay);
                    }
                    Animation::StopEvent { keyword, event, delay, .. } => {
                        max_span(&mut state, keyword);
                        max_span(&mut state, event);
                        max_span(&mut state, delay);
                    }
                    Animation::SetVisible { keyword, element, visible, delay, .. } => {
                        max_span(&mut state, keyword);
                        max_span(&mut state, element);
                        max_span(&mut state, visible);
                        max_span(&mut state, delay);
                    }
                    Animation::FireCommand { keyword, delay, command, .. } => {
                        max_span(&mut state, keyword);
                        max_span(&mut state, delay);
                        max_span(&mut state, command);
                    }
                    Animation::RunEventChild { keyword, element, event, delay, .. } => {
                        max_span(&mut state, keyword);
                        max_span(&mut state, element);
                        max_span(&mut state, event);
                        max_span(&mut state, delay);
                    }
                    Animation::SetInputEnabled { keyword, element, enabled, delay, .. } => {
                        max_span(&mut state, keyword);
                        max_span(&mut state, element);
                        max_span(&mut state, enabled);
                        max_span(&mut state, delay);
                    }
                    Animation::PlaySound { keyword, delay, sound, .. } => {
                        max_span(&mut state, keyword);
                        max_span(&mut state, delay);
                        max_span(&mut state, sound);
                    }
                    Animation::StopPanelAnimations { keyword, element, delay, .. } => {
                        max_span(&mut state, keyword);
                        max_span(&mut state, element);
                        max_span(&mut state, delay);
                    }
                    Animation::StopAnimation { keyword, element, property, delay, .. } => {
                        max_span(&mut state, keyword);
                        max_span(&mut state, element);
                        max_span(&mut state, property);
                        max_span(&mut state, delay);
                    }
                    Animation::SetFont { keyword, element, property, font, delay, .. } => {
                        max_span(&mut state, keyword);
                        max_span(&mut state, element);
                        max_span(&mut state, property);
                        max_span(&mut state, font);
                        max_span(&mut state, delay);
                    }
                    Animation::SetTexture { keyword, element, property, texture, delay, .. } => {
                        max_span(&mut state, keyword);
                        max_span(&mut state, element);
                        max_span(&mut state, property);
                        max_span(&mut state, texture);
                        max_span(&mut state, delay);
                    }
                    Animation::SetString { keyword, element, property, string, delay, .. } => {
                        max_span(&mut state, keyword);
                        max_span(&mut state, element);
                        max_span(&mut state, property);
                        max_span(&mut state, string);
                        max_span(&mut state, delay);
                    }
                }

                key_lengths
            })
    }

    let mut text = String::new();

    if hud_animations.0.is_empty() {
        return text;
    }

    let file_scope_max_key_lengths = match config.layout_scope {
        LayoutScope::Event => None,
        LayoutScope::File => {
            Some(hud_animations.0.iter().fold([0usize; 16], |mut key_lengths, event| {
                if let Node::Value(event) = event {
                    for (i, len) in event_key_lengths(event, &config).iter().enumerate() {
                        key_lengths[i] = key_lengths[i].max(*len);
                    }
                }
                key_lengths
            }))
        }
    };

    let last_index = hud_animations.0.len() - 1;
    for (index, node) in hud_animations.0.into_iter().enumerate() {
        match node {
            Node::Comment(comment) => {
                let _ = write!(text, "//{}", comment.trim_end());
                if index != last_index || config.insert_final_newline {
                    let _ = write!(text, "{}", config.eol);
                }
            }
            Node::Value(event) => {
                // "event" keyword
                let quote_event_keyword = match config.quotes {
                    Quotes::All => true,
                    Quotes::Auto => quote("event"),
                    Quotes::Preserve => event.keyword.value.quoted,
                };

                if quote_event_keyword {
                    let _ = write!(&mut text, "\"event\" ");
                } else {
                    let _ = write!(text, "event ");
                }

                // Event Name
                let quote_event_name = match config.quotes {
                    Quotes::All => true,
                    Quotes::Auto => quote(&event.name.value.string),
                    Quotes::Preserve => event.name.value.quoted,
                };

                if quote_event_name {
                    let _ = write!(&mut text, "\"{}\"", event.name.value.string);
                } else {
                    let _ = write!(&mut text, "{}", event.name.value.string);
                }

                // Conditional
                if let Some(conditional) = &event.conditional {
                    let _ = write!(text, " {conditional}");
                }

                // '{'
                if config.insert_open_brace_on_new_line {
                    // Comment
                    if let Some(comment) = &event.comment {
                        let _ = write!(text, "{}//{}", config.indentation, comment.trim_end());
                    }

                    // NewLine
                    let _ = write!(text, "{}", config.eol);

                    let _ = write!(text, "{{{}", config.eol);
                } else {
                    let _ = write!(text, " {{");

                    // Comment
                    if let Some(comment) = &event.comment {
                        let _ = write!(text, "{}//{}", config.indentation, comment.trim_end());
                    }

                    // NewLine
                    let _ = write!(text, "{}", config.eol);
                }

                let key_lengths = file_scope_max_key_lengths.unwrap_or_else(|| event_key_lengths(&event, &config));

                for animation in event.animations.into_iter() {
                    // Indentation
                    let _ = write!(text, "{}", config.indentation);

                    match animation {
                        Node::Comment(comment) => {
                            let _ = write!(text, "//{}", comment.trim_end());
                        }
                        Node::Value(animation) => {
                            struct State<'a> {
                                config: &'a FormatConfig,
                                text: &'a mut String,
                                key_lengths: &'a [usize; 16],
                                line_len: usize,
                                i: usize,
                            }

                            fn push_str(state: &mut State, str: &str, quoted: bool, append_whitespace: bool) {
                                let quote = match state.config.quotes {
                                    Quotes::All => true,
                                    Quotes::Auto => quote(str),
                                    Quotes::Preserve => quoted,
                                };

                                let token_len = if quote {
                                    let _ = write!(state.text, "\"");
                                    let _ = write!(state.text, "{}", str);
                                    let _ = write!(state.text, "\"");
                                    str.chars().count() + 2
                                } else {
                                    let _ = write!(state.text, "{}", str);
                                    str.chars().count()
                                };

                                state.line_len += token_len;

                                if append_whitespace {
                                    if state.config.tabs == -1 {
                                        let _ = write!(state.text, " ");
                                    } else {
                                        let config_tabs = state.config.tabs.max(0) as usize;

                                        match state.config.indentation {
                                            Indentation::Tabs => {
                                                let mut tabs = 0;
                                                tabs += (state.key_lengths[state.i] / 4) - (token_len / 4);
                                                tabs += 1;
                                                tabs += config_tabs;
                                                let _ = write!(state.text, "{}", "\t".repeat(tabs));
                                                state.line_len += tabs;
                                            }
                                            Indentation::Spaces { tab_size } => {
                                                let mut spaces = 0;
                                                spaces += state.key_lengths[state.i] - token_len;
                                                spaces += (state.line_len + spaces).next_multiple_of(tab_size) - (state.line_len + spaces);
                                                spaces += tab_size;
                                                spaces += tab_size * config_tabs;
                                                let _ = write!(state.text, "{}", " ".repeat(spaces));
                                                state.line_len += spaces;
                                            }
                                        }
                                    }
                                }

                                state.i += 1;
                            }

                            fn push_span<T: AsRef<Text>>(state: &mut State, span: &Span<T>, append_whitespace: bool) {
                                let text = span.value.as_ref();
                                push_str(state, &text.string, text.quoted, append_whitespace);
                            }

                            let mut state = State { config: &config, text: &mut text, key_lengths: &key_lengths, line_len: 0, i: 0 };

                            match &animation {
                                Animation::Animate { keyword, element, property, value, interpolator, delay, duration, .. } => {
                                    push_str(&mut state, "Animate", keyword.value.quoted, true);
                                    push_span(&mut state, element, true);
                                    push_span(&mut state, property, true);
                                    push_span(&mut state, value, true);
                                    match &interpolator.value {
                                        Interpolator::Linear { text } => {
                                            push_str(&mut state, "Linear", text.quoted, true);
                                        }
                                        Interpolator::Accel { text } => {
                                            push_str(&mut state, "Accel", text.quoted, true);
                                        }
                                        Interpolator::DeAccel { text } => {
                                            push_str(&mut state, "DeAccel", text.quoted, true);
                                        }
                                        Interpolator::Pulse { text, frequency } => {
                                            push_str(&mut state, "Pulse", text.quoted, true);
                                            push_span(&mut state, frequency, true);
                                        }
                                        Interpolator::Flicker { text, randomness } => {
                                            push_str(&mut state, "Flicker", text.quoted, true);
                                            push_span(&mut state, randomness, true);
                                        }
                                        Interpolator::Spline { text } => {
                                            push_str(&mut state, "Spline", text.quoted, true);
                                        }
                                        Interpolator::Bounce { text } => {
                                            push_str(&mut state, "Bounce", text.quoted, true);
                                        }
                                        Interpolator::Bias { text, bias } => {
                                            push_str(&mut state, "Bias", text.quoted, true);
                                            push_span(&mut state, bias, true);
                                        }
                                        Interpolator::Gain { text, bias } => {
                                            push_str(&mut state, "Gain", text.quoted, true);
                                            push_span(&mut state, bias, true);
                                        }
                                        Interpolator::Unknown { text } => {
                                            if config.fix_unknown_interpolator {
                                                push_str(&mut state, "Linear", text.quoted, true);
                                            } else {
                                                push_span(&mut state, &Span { value: text, range: interpolator.range.clone() }, true);
                                            }
                                        }
                                    }
                                    push_span(&mut state, delay, true);
                                    push_span(&mut state, duration, false);
                                }
                                Animation::RunEvent { keyword, event, delay, .. } => {
                                    push_str(&mut state, "RunEvent", keyword.value.quoted, true);
                                    push_span(&mut state, event, true);
                                    push_span(&mut state, delay, false);
                                }
                                Animation::StopEvent { keyword, event, delay, .. } => {
                                    push_str(&mut state, "StopEvent", keyword.value.quoted, true);
                                    push_span(&mut state, event, true);
                                    push_span(&mut state, delay, false);
                                }
                                Animation::SetVisible { keyword, element, visible, delay, .. } => {
                                    push_str(&mut state, "SetVisible", keyword.value.quoted, true);
                                    push_span(&mut state, element, true);
                                    push_span(&mut state, visible, true);
                                    push_span(&mut state, delay, false);
                                }
                                Animation::FireCommand { keyword, delay, command, .. } => {
                                    push_str(&mut state, "FireCommand", keyword.value.quoted, true);
                                    push_span(&mut state, delay, true);
                                    push_span(&mut state, command, false);
                                }
                                Animation::RunEventChild { keyword, element, event, delay, .. } => {
                                    push_str(&mut state, "RunEventChild", keyword.value.quoted, true);
                                    push_span(&mut state, element, true);
                                    push_span(&mut state, event, true);
                                    push_span(&mut state, delay, false);
                                }
                                Animation::SetInputEnabled { keyword, element, enabled, delay, .. } => {
                                    push_str(&mut state, "SetInputEnabled", keyword.value.quoted, true);
                                    push_span(&mut state, element, true);
                                    push_span(&mut state, enabled, true);
                                    push_span(&mut state, delay, false);
                                }
                                Animation::PlaySound { keyword, delay, sound, .. } => {
                                    push_str(&mut state, "PlaySound", keyword.value.quoted, true);
                                    push_span(&mut state, delay, true);
                                    push_span(&mut state, sound, false);
                                }
                                Animation::StopPanelAnimations { keyword, element, delay, .. } => {
                                    push_str(&mut state, "StopPanelAnimations", keyword.value.quoted, true);
                                    push_span(&mut state, element, true);
                                    push_span(&mut state, delay, false);
                                }
                                Animation::StopAnimation { keyword, element, property, delay, .. } => {
                                    push_str(&mut state, "StopAnimation", keyword.value.quoted, true);
                                    push_span(&mut state, element, true);
                                    push_span(&mut state, property, true);
                                    push_span(&mut state, delay, false);
                                }
                                Animation::SetFont { keyword, element, property, font, delay, .. } => {
                                    push_str(&mut state, "SetFont", keyword.value.quoted, true);
                                    push_span(&mut state, element, true);
                                    push_span(&mut state, property, true);
                                    push_span(&mut state, font, true);
                                    push_span(&mut state, delay, false);
                                }
                                Animation::SetTexture { keyword, element, property, texture, delay, .. } => {
                                    push_str(&mut state, "SetTexture", keyword.value.quoted, true);
                                    push_span(&mut state, element, true);
                                    push_span(&mut state, property, true);
                                    push_span(&mut state, texture, true);
                                    push_span(&mut state, delay, false);
                                }
                                Animation::SetString { keyword, element, property, string, delay, .. } => {
                                    push_str(&mut state, "SetString", keyword.value.quoted, true);
                                    push_span(&mut state, element, true);
                                    push_span(&mut state, property, true);
                                    push_span(&mut state, string, true);
                                    push_span(&mut state, delay, false);
                                }
                            }

                            if let Some(conditional) = animation.conditional() {
                                let _ = write!(text, " {}", conditional);
                            }

                            if let Some(comment) = animation.comment() {
                                let _ = write!(text, "{}//{}", config.indentation, comment.trim_end());
                            }
                        }
                    }

                    let _ = write!(text, "{}", config.eol);
                }

                // '}'
                text += "}";

                if index != last_index {
                    text += &config.eol.to_string();
                    if config.insert_new_line_after_event {
                        text += &config.eol.to_string();
                    }
                } else if config.insert_final_newline {
                    text += &config.eol.to_string();
                }
            }
        }
    }

    text
}

pub fn format(text: String, config: FormatConfig) -> Result<String, HUDAnimationsSyntaxError> {
    Ok(stringify(parse(text)?, config))
}
