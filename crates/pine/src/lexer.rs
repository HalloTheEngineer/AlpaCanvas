//! Tokenizer for the supported Pine subset.

use crate::diagnostics::{Diagnostic, Result};

#[derive(Clone, Debug, PartialEq)]
pub enum TokenKind {
    Number(f64),
    String(String),
    HexColor(u32),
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
    ColonAssign,
    Arrow,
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
    Indent,
    Dedent,
    Eof,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub line: usize,
    pub column: usize,
}

/// Width assumed for a tab when measuring block indentation.
const TAB_WIDTH: usize = 4;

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
    let mut line_start = true;
    let mut indent = 0usize;
    let mut indents = vec![0usize];

    while index < chars.len() {
        let ch = chars[index];

        if line_start {
            match ch {
                ' ' => {
                    indent += 1;
                    index += 1;
                    column += 1;
                    continue;
                }
                '\t' => {
                    indent += TAB_WIDTH;
                    index += 1;
                    column += 1;
                    continue;
                }
                '\r' => {
                    index += 1;
                    column += 1;
                    continue;
                }
                '\n' => {
                    tokens.push(simple(TokenKind::Newline, line, column));
                    index += 1;
                    line += 1;
                    column = 1;
                    indent = 0;
                    continue;
                }
                '/' if chars.get(index + 1) == Some(&'/') => {
                    while index < chars.len() && chars[index] != '\n' {
                        index += 1;
                        column += 1;
                    }
                    continue;
                }
                _ => {
                    open_block(&mut tokens, &mut indents, indent, line, column)?;
                    line_start = false;
                }
            }
        }

        match ch {
            ' ' | '\t' | '\r' => {
                index += 1;
                column += 1;
            }
            '\n' => {
                if depth == 0 && !continues(tokens.last()) {
                    tokens.push(simple(TokenKind::Newline, line, column));
                    line_start = true;
                    indent = 0;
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
                if chars.get(index + 1) == Some(&'=') {
                    tokens.push(simple(TokenKind::ColonAssign, line, column));
                    index += 2;
                    column += 2;
                } else {
                    tokens.push(simple(TokenKind::Colon, line, column));
                    index += 1;
                    column += 1;
                }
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
                if next == Some(&'>') {
                    tokens.push(simple(TokenKind::Arrow, line, column));
                    index += 2;
                    column += 2;
                } else if next == Some(&'=') {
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
            '#' => {
                let (value, consumed) = hex_color(&chars, index, line, column)?;
                tokens.push(Token {
                    kind: TokenKind::HexColor(value),
                    line,
                    column,
                });
                index += consumed;
                column += consumed;
            }
            '"' | '\'' => {
                let (value, consumed) = quoted(&chars, index, ch, line, column)?;
                tokens.push(Token {
                    kind: TokenKind::String(value),
                    line,
                    column,
                });
                index += consumed;
                column += consumed;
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

    while indents.len() > 1 {
        indents.pop();
        tokens.push(simple(TokenKind::Dedent, line, column));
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

/// Emits the indentation change for the first token on a line.
fn open_block(
    tokens: &mut Vec<Token>,
    indents: &mut Vec<usize>,
    indent: usize,
    line: usize,
    column: usize,
) -> Result<()> {
    let current = *indents.last().expect("indentation stack is never empty");
    if indent > current {
        indents.push(indent);
        tokens.push(simple(TokenKind::Indent, line, column));
        return Ok(());
    }
    while indent < *indents.last().expect("indentation stack is never empty") {
        indents.pop();
        tokens.push(simple(TokenKind::Dedent, line, column));
    }
    if indent != *indents.last().expect("indentation stack is never empty") {
        return Err(Diagnostic::new(
            "inconsistent indentation; align the block with an enclosing statement",
            line,
            column,
        ));
    }
    Ok(())
}

/// True when the previous token cannot end a statement, so the next line is a
/// continuation of the same expression.
fn continues(previous: Option<&Token>) -> bool {
    matches!(
        previous.map(|token| &token.kind),
        Some(
            TokenKind::Assign
                | TokenKind::ColonAssign
                | TokenKind::Arrow
                | TokenKind::Plus
                | TokenKind::Minus
                | TokenKind::Star
                | TokenKind::Slash
                | TokenKind::Percent
                | TokenKind::Equal
                | TokenKind::NotEqual
                | TokenKind::Less
                | TokenKind::LessEqual
                | TokenKind::Greater
                | TokenKind::GreaterEqual
                | TokenKind::Question
                | TokenKind::Colon
                | TokenKind::Comma
                | TokenKind::And
                | TokenKind::Or
                | TokenKind::Not
                | TokenKind::LParen
                | TokenKind::LBracket
        )
    )
}

fn quoted(
    chars: &[char],
    start: usize,
    quote: char,
    line: usize,
    column: usize,
) -> Result<(String, usize)> {
    let mut index = start + 1;
    let mut value = String::new();
    while index < chars.len() {
        let current = chars[index];
        if current == quote {
            return Ok((value, index + 1 - start));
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
                '\'' => '\'',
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
            continue;
        }
        value.push(current);
        index += 1;
    }
    Err(Diagnostic::new("unterminated string literal", line, column))
}

fn hex_color(chars: &[char], start: usize, line: usize, column: usize) -> Result<(u32, usize)> {
    let mut end = start + 1;
    while end < chars.len() && chars[end].is_ascii_hexdigit() {
        end += 1;
    }
    let digits = &chars[start + 1..end];
    let value = match digits.len() {
        3 | 4 => {
            let mut expanded = String::new();
            for digit in digits {
                expanded.push(*digit);
                expanded.push(*digit);
            }
            let alpha = if digits.len() == 4 { "" } else { "ff" };
            format!("{expanded}{alpha}")
        }
        6 => format!("{}ff", digits.iter().collect::<String>()),
        8 => digits.iter().collect::<String>(),
        _ => {
            return Err(Diagnostic::new(
                "colour literals need 3, 4, 6, or 8 hex digits",
                line,
                column,
            ));
        }
    };
    let value = u32::from_str_radix(&value, 16)
        .map_err(|_| Diagnostic::new("invalid colour literal", line, column))?;
    Ok((value, end - start))
}
