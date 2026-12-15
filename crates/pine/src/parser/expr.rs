//! Expression parsing for the supported Pine subset.

use super::{describe, Parser};
use crate::ast::{BinaryOp, Expr, UnaryOp};
use crate::diagnostics::{Diagnostic, Result};
use crate::lexer::TokenKind;

impl Parser {
    pub(super) fn expression(&mut self) -> Result<Expr> {
        self.ternary()
    }

    fn ternary(&mut self) -> Result<Expr> {
        let condition = self.parse_or()?;
        if !self.eat(&TokenKind::Question) {
            return Ok(condition);
        }
        let token = self.peek().clone();
        let when_true = self.expression()?;
        self.expect(&TokenKind::Colon, "':' in a ternary expression")?;
        let when_false = self.expression()?;
        Ok(Expr::Ternary {
            condition: Box::new(condition),
            when_true: Box::new(when_true),
            when_false: Box::new(when_false),
            line: token.line,
            column: token.column,
        })
    }

    fn parse_or(&mut self) -> Result<Expr> {
        self.binary(Self::parse_and, &[(TokenKind::Or, BinaryOp::Or)])
    }

    fn parse_and(&mut self) -> Result<Expr> {
        self.binary(Self::parse_equality, &[(TokenKind::And, BinaryOp::And)])
    }

    fn parse_equality(&mut self) -> Result<Expr> {
        self.binary(
            Self::parse_comparison,
            &[
                (TokenKind::Equal, BinaryOp::Equal),
                (TokenKind::NotEqual, BinaryOp::NotEqual),
            ],
        )
    }

    fn parse_comparison(&mut self) -> Result<Expr> {
        self.binary(
            Self::parse_additive,
            &[
                (TokenKind::Less, BinaryOp::Less),
                (TokenKind::LessEqual, BinaryOp::LessEqual),
                (TokenKind::Greater, BinaryOp::Greater),
                (TokenKind::GreaterEqual, BinaryOp::GreaterEqual),
            ],
        )
    }

    fn parse_additive(&mut self) -> Result<Expr> {
        self.binary(
            Self::parse_multiplicative,
            &[
                (TokenKind::Plus, BinaryOp::Add),
                (TokenKind::Minus, BinaryOp::Subtract),
            ],
        )
    }

    fn parse_multiplicative(&mut self) -> Result<Expr> {
        self.binary(
            Self::parse_unary,
            &[
                (TokenKind::Star, BinaryOp::Multiply),
                (TokenKind::Slash, BinaryOp::Divide),
                (TokenKind::Percent, BinaryOp::Remainder),
            ],
        )
    }

    fn binary(
        &mut self,
        next: fn(&mut Self) -> Result<Expr>,
        operators: &[(TokenKind, BinaryOp)],
    ) -> Result<Expr> {
        let mut left = next(self)?;
        while let Some(op) = operators
            .iter()
            .find(|(kind, _)| self.peek().kind == *kind)
            .map(|(_, op)| *op)
        {
            let token = self.advance();
            let right = next(self)?;
            self.node(token.line, token.column)?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                line: token.line,
                column: token.column,
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr> {
        let token = self.peek().clone();
        let op = match token.kind {
            TokenKind::Minus => Some(UnaryOp::Negate),
            TokenKind::Plus => None,
            TokenKind::Not => Some(UnaryOp::Not),
            _ => return self.postfix(),
        };
        self.advance();
        let expr = self.parse_unary()?;
        let Some(op) = op else {
            return Ok(expr);
        };
        self.node(token.line, token.column)?;
        Ok(Expr::Unary {
            op,
            expr: Box::new(expr),
            line: token.line,
            column: token.column,
        })
    }

    fn postfix(&mut self) -> Result<Expr> {
        let mut expr = self.primary()?;
        loop {
            if !self.eat(&TokenKind::LBracket) {
                break;
            }
            let token = self.peek().clone();
            let offset = self.expression()?;
            self.expect(&TokenKind::RBracket, "']'")?;
            self.node(token.line, token.column)?;
            expr = Expr::Index {
                series: Box::new(expr),
                offset: Box::new(offset),
                line: token.line,
                column: token.column,
            };
        }
        Ok(expr)
    }

    fn primary(&mut self) -> Result<Expr> {
        let token = self.advance();
        let line = token.line;
        let column = token.column;
        let expr = match token.kind {
            TokenKind::Number(value) => Expr::Number(value),
            TokenKind::String(value) => Expr::String {
                value,
                line,
                column,
            },
            TokenKind::HexColor(value) => Expr::Color(value),
            TokenKind::True => Expr::Bool(true),
            TokenKind::False => Expr::Bool(false),
            TokenKind::Na if matches!(self.peek().kind, TokenKind::LParen) => {
                let args = self.arguments()?;
                Expr::Call {
                    id: self.drawing_id(),
                    name: "na".to_string(),
                    args,
                    line,
                    column,
                }
            }
            TokenKind::Na => Expr::Na,
            TokenKind::Ident(name) => {
                if name == "switch" {
                    return self.switch_expression(line, column);
                }
                if matches!(self.peek().kind, TokenKind::LParen) {
                    let args = self.arguments()?;
                    if matches!(name.as_str(), "line.new" | "label.new" | "box.new") {
                        self.objects += 1;
                    }
                    Expr::Call {
                        id: self.drawing_id(),
                        name,
                        args,
                        line,
                        column,
                    }
                } else {
                    Expr::Ident { name, line, column }
                }
            }
            TokenKind::LParen => {
                let inner = self.expression()?;
                self.expect(&TokenKind::RParen, "')'")?;
                return Ok(inner);
            }
            TokenKind::LBracket => {
                return Err(Diagnostic::new(
                    "array literals are not supported in this subset",
                    line,
                    column,
                ));
            }
            TokenKind::Newline | TokenKind::Eof => {
                return Err(Diagnostic::new("expected an expression", line, column));
            }
            other => {
                return Err(Diagnostic::new(
                    format!("expected an expression, found {}", describe(&other)),
                    line,
                    column,
                ));
            }
        };
        self.node(line, column)?;
        Ok(expr)
    }

    fn switch_expression(&mut self, line: usize, column: usize) -> Result<Expr> {
        let subject = if matches!(self.peek().kind, TokenKind::Newline) {
            None
        } else {
            Some(Box::new(self.expression()?))
        };
        if !self.eat(&TokenKind::Newline) {
            return Err(self.error_here("expected a newline after switch"));
        }
        self.skip_newlines();
        if !self.eat(&TokenKind::Indent) {
            return Err(self.error_here("switch needs an indented list of arms"));
        }
        let mut arms = Vec::new();
        let mut default = None;
        loop {
            self.skip_newlines();
            if self.eat(&TokenKind::Dedent) {
                break;
            }
            if matches!(self.peek().kind, TokenKind::Eof) {
                break;
            }
            if self.eat(&TokenKind::Arrow) {
                default = Some(Box::new(self.expression()?));
            } else {
                let case = self.expression()?;
                self.expect(&TokenKind::Arrow, "'=>' after a switch case")?;
                let value = self.expression()?;
                arms.push((case, value));
            }
            if self.eat(&TokenKind::Newline) {
                continue;
            }
            if matches!(self.peek().kind, TokenKind::Dedent | TokenKind::Eof) {
                continue;
            }
            return Err(self.error_here("expected a newline after a switch arm"));
        }
        self.line_closed = true;
        Ok(Expr::Switch {
            subject,
            arms,
            default,
            line,
            column,
        })
    }
}
