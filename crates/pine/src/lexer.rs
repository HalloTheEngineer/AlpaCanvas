//! Tokenizer for the supported Pine subset.

use crate::diagnostics::{Diagnostic, Result};

#[derive(Clone, Debug, PartialEq)]
pub enum TokenKind {
    Number(f64),
    String(String),
    Ident(String),
    True,
    False,
    Na,
    And,
    Or,
    Not,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Comma,
    Assign,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Question,
    Colon,
    Newline,
    Eof,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub line: usize,
    pub column: usize,
}

pub fn lex(source: &str) -> Result<Vec<Token>> {
    let chars = source
        .trim_start_matches('\u{feff}')
        .chars()
        .collect::<Vec<_>>();
    let mut tokens = Vec::new();
    let mut index = 0;
    let mut line = 1;
    let mut column = 1;
    let mut depth = 0usize;

    while index < chars.len() {
        let ch = chars[index];
        match ch {
            ' ' | '\t' | '\r' => {
                index += 1;
                column += 1;
            }
            '\n' => {
                if depth == 0 {
                    tokens.push(Token {
                        kind: TokenKind::Newline,
                        line,
                        column,
                    });
                }
                index += 1;
                line += 1;
                column = 1;
            }
            '/' if chars.get(index + 1) == Some(&'/') => {
                while index < chars.len() && chars[index] != '\n' {
                    index += 1;
                    column += 1;
                }
            }
            '(' => {
                depth += 1;
                tokens.push(simple(TokenKind::LParen, line, column));
                index += 1;
                column += 1;
            }
            ')' => {
                depth = depth.saturating_sub(1);
                tokens.push(simple(TokenKind::RParen, line, column));
                index += 1;
                column += 1;
            }
            '[' => {
                depth += 1;
                tokens.push(simple(TokenKind::LBracket, line, column));
                index += 1;
                column += 1;
            }
            ']' => {
                depth = depth.saturating_sub(1);
                tokens.push(simple(TokenKind::RBracket, line, column));
                index += 1;
                column += 1;
            }
            ',' => {
                tokens.push(simple(TokenKind::Comma, line, column));
                index += 1;
                column += 1;
            }
            '?' => {
                tokens.push(simple(TokenKind::Question, line, column));
                index += 1;
                column += 1;
            }
            ':' => {
                tokens.push(simple(TokenKind::Colon, line, column));
                index += 1;
                column += 1;
            }
            '+' => {
                tokens.push(simple(TokenKind::Plus, line, column));
                index += 1;
                column += 1;
            }
            '-' => {
                tokens.push(simple(TokenKind::Minus, line, column));
                index += 1;
                column += 1;
            }
            '*' => {
                tokens.push(simple(TokenKind::Star, line, column));
                index += 1;
                column += 1;
            }
            '/' => {
                tokens.push(simple(TokenKind::Slash, line, column));
                index += 1;
                column += 1;
            }
            '%' => {
                tokens.push(simple(TokenKind::Percent, line, column));
                index += 1;
                column += 1;
            }
            '=' => {
                let next = chars.get(index + 1);
                if next == Some(&'=') {
                    tokens.push(simple(TokenKind::Equal, line, column));
                    index += 2;
                    column += 2;
                } else {
                    tokens.push(simple(TokenKind::Assign, line, column));
                    index += 1;
                    column += 1;
                }
            }
            '!' => {
                if chars.get(index + 1) == Some(&'=') {
                    tokens.push(simple(TokenKind::NotEqual, line, column));
                    index += 2;
                    column += 2;
                } else {
                    return Err(Diagnostic::new(
                        "unexpected '!'; use 'not' for negation",
                        line,
                        column,
                    ));
                }
            }
            '<' => {
                if chars.get(index + 1) == Some(&'=') {
                    tokens.push(simple(TokenKind::LessEqual, line, column));
                    index += 2;
                    column += 2;
                } else {
                    tokens.push(simple(TokenKind::Less, line, column));
                    index += 1;
                    column += 1;
                }
            }
            '>' => {
                if chars.get(index + 1) == Some(&'=') {
                    tokens.push(simple(TokenKind::GreaterEqual, line, column));
                    index += 2;
                    column += 2;
                } else {
                    tokens.push(simple(TokenKind::Greater, line, column));
                    index += 1;
                    column += 1;
                }
            }
            '"' => {
                let start_line = line;
                let start_column = column;
                index += 1;
                column += 1;
                let mut value = String::new();
                let mut closed = false;
                while index < chars.len() {
                    let current = chars[index];
                    if current == '"' {
                        index += 1;
                        column += 1;
                        closed = true;
                        break;
                    }
                    if current == '\n' {
                        break;
                    }
                    if current == '\\' {
                        let Some(escaped) = chars.get(index + 1).copied() else {
                            break;
                        };
                        let replacement = match escaped {
                            'n' => '\n',
                            't' => '\t',
                            'r' => '\r',
                            '\\' => '\\',
                            '"' => '"',
                            other => {
                                return Err(Diagnostic::new(
                                    format!("unsupported string escape \\{other}"),
                                    line,
                                    column,
                                ));
                            }
                        };
                        value.push(replacement);
                        index += 2;
                        column += 2;
                        continue;
                    }
                    value.push(current);
                    index += 1;
                    column += 1;
                }
                if !closed {
                    return Err(Diagnostic::new(
                        "unterminated string literal",
                        start_line,
                        start_column,
                    ));
                }
                tokens.push(Token {
                    kind: TokenKind::String(value),
                    line: start_line,
                    column: start_column,
                });
            }
            _ if ch.is_ascii_digit()
                || (ch == '.'
                    && chars
                        .get(index + 1)
                        .is_some_and(|next| next.is_ascii_digit())) =>
            {
                let start = index;
                let start_column = column;
                let mut seen_dot = ch == '.';
                index += 1;
                column += 1;
                while index < chars.len() {
                    let current = chars[index];
                    if current.is_ascii_digit() {
                        index += 1;
                        column += 1;
                    } else if current == '.' && !seen_dot {
                        seen_dot = true;
                        index += 1;
                        column += 1;
                    } else {
                        break;
                    }
                }
                if matches!(chars.get(index), Some('e' | 'E')) {
                    index += 1;
                    column += 1;
                    if matches!(chars.get(index), Some('+' | '-')) {
                        index += 1;
                        column += 1;
                    }
                    let exponent_start = index;
                    while index < chars.len() && chars[index].is_ascii_digit() {
                        index += 1;
                        column += 1;
                    }
                    if exponent_start == index {
                        return Err(Diagnostic::new("malformed exponent", line, start_column));
                    }
                }
                let text = chars[start..index].iter().collect::<String>();
                let value = text.parse::<f64>().map_err(|_| {
                    Diagnostic::new(format!("invalid number {text}"), line, start_column)
                })?;
                tokens.push(Token {
                    kind: TokenKind::Number(value),
                    line,
                    column: start_column,
                });
            }
            _ if ch.is_ascii_alphabetic() || ch == '_' => {
                let start_column = column;
                let start = index;
                index += 1;
                column += 1;
                while index < chars.len() {
                    let current = chars[index];
                    if current.is_ascii_alphanumeric()
                        || current == '_'
                        || (current == '.'
                            && chars
                                .get(index + 1)
                                .is_some_and(|next| next.is_ascii_alphabetic() || *next == '_'))
                    {
                        index += 1;
                        column += 1;
                    } else {
                        break;
                    }
                }
                let text = chars[start..index].iter().collect::<String>();
                let kind = match text.as_str() {
                    "true" => TokenKind::True,
                    "false" => TokenKind::False,
                    "na" => TokenKind::Na,
                    "and" => TokenKind::And,
                    "or" => TokenKind::Or,
                    "not" => TokenKind::Not,
                    _ => TokenKind::Ident(text),
                };
                tokens.push(Token {
                    kind,
                    line,
                    column: start_column,
                });
            }
            other => {
                return Err(Diagnostic::new(
                    format!("unexpected character '{other}'"),
                    line,
                    column,
                ));
            }
        }
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        line,
        column,
    });
    Ok(tokens)
}

fn simple(kind: TokenKind, line: usize, column: usize) -> Token {
    Token { kind, line, column }
}
