use thiserror::Error;

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Number(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    LParen,
    RParen,
    Pipe,
    Comma,
    Eof,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub pos: usize,
}

#[derive(Debug, Error, Clone, PartialEq)]
pub enum ExprError {
    #[error("unexpected character '{ch}' at byte {pos}")]
    UnexpectedChar { ch: char, pos: usize },
    #[error("invalid number literal at byte {pos}")]
    InvalidNumber { pos: usize },
    #[error("unexpected token at byte {pos}: {message}")]
    ParseError { pos: usize, message: String },
    #[error("unknown function `{name}` at byte {pos}")]
    UnknownFunction { name: String, pos: usize },
    #[error("function `{name}` expects {expected} arguments, got {actual}")]
    WrongArity {
        name: String,
        expected: usize,
        actual: usize,
    },
    #[error("expression is empty")]
    Empty,
    #[error("numerical integration failed: {0}")]
    IntegrationError(String),
    #[error("expression limit exceeded: {0}")]
    LimitExceeded(String),
}

pub fn tokenize(src: &str) -> Result<Vec<Token>, ExprError> {
    let bytes = src.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        if tokens.len() >= crate::MAX_EXPR_TOKENS {
            return Err(ExprError::LimitExceeded(format!(
                "token count exceeds limit ({})",
                crate::MAX_EXPR_TOKENS
            )));
        }
        let ch = src[i..].chars().next().unwrap();
        if ch.is_whitespace() {
            i += ch.len_utf8();
            continue;
        }
        let pos = i;
        if ch.is_ascii_digit() || ch == '.' {
            let start = i;
            let mut has_dot = ch == '.';
            i += 1;
            while i < bytes.len() {
                let c = bytes[i];
                if c.is_ascii_digit() {
                    i += 1;
                } else if c == b'.' && !has_dot {
                    has_dot = true;
                    i += 1;
                } else {
                    break;
                }
            }
            if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
                let exp_pos = i;
                let mut j = i + 1;
                if j < bytes.len() && (bytes[j] == b'+' || bytes[j] == b'-') {
                    j += 1;
                }
                let digits_start = j;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if j > digits_start {
                    i = j;
                } else {
                    i = exp_pos;
                }
            }
            let num: f64 = src[start..i]
                .parse()
                .map_err(|_| ExprError::InvalidNumber { pos })?;
            tokens.push(Token {
                kind: TokenKind::Number(num),
                pos,
            });
            continue;
        }

        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            i += 1;
            while i < bytes.len() {
                let c = bytes[i];
                if c.is_ascii_alphanumeric() || c == b'_' {
                    i += 1;
                } else {
                    break;
                }
            }
            tokens.push(Token {
                kind: TokenKind::Ident(src[start..i].to_owned()),
                pos,
            });
            continue;
        }

        if ch == '*' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            tokens.push(Token {
                kind: TokenKind::Caret,
                pos,
            });
            continue;
        }

        let kind = match ch {
            '+' => TokenKind::Plus,
            '-' => TokenKind::Minus,
            '*' => TokenKind::Star,
            '/' => TokenKind::Slash,
            '^' => TokenKind::Caret,
            '(' => TokenKind::LParen,
            ')' => TokenKind::RParen,
            '|' => TokenKind::Pipe,
            ',' => TokenKind::Comma,
            _ => return Err(ExprError::UnexpectedChar { ch, pos }),
        };
        i += 1;
        tokens.push(Token { kind, pos });
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        pos: src.len(),
    });
    Ok(tokens)
}
