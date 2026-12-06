//! Recursive-descent parser for the supported Pine subset.

use crate::ast::{Arg, BinaryOp, Expr, Meta, PlotOptions, Script, Stmt, UnaryOp};
use crate::diagnostics::{Diagnostic, Result};
use crate::input::MAX_SCRIPT_INPUTS;
use crate::lexer::{Token, TokenKind};
use crate::{MAX_AST_NODES, MAX_SCRIPT_PLOTS};
use alpa_indicators::{MarkerLocation, PlotColor, PlotStyle, ShapeStyle};
use std::collections::BTreeSet;

mod input;
mod plot_args;
use self::input::{find_input_call, input_definition};
use self::plot_args::{
    marker_location_arg, plot_color_arg, plot_style_arg, plot_width_arg, shape_style_arg,
};

const UNSUPPORTED: &[&str] = &[
    "for",
    "while",
    "if",
    "var",
    "strategy",
    "security",
    "plotchar",
    "alert",
    "alertcondition",
    "input",
    "array",
    "matrix",
    "table",
    "label",
    "line",
    "box",
    "request",
    "runtime",
];

const RESERVED_SERIES: &[&str] = &[
    "open",
    "high",
    "low",
    "close",
    "volume",
    "hl2",
    "hlc3",
    "ohlc4",
    "bar_index",
];

pub fn parse(tokens: Vec<Token>) -> Result<Script> {
    Parser {
        tokens,
        position: 0,
        nodes: 0,
        plots: 0,
        inputs: 0,
        indicator_seen: false,
        shape_line: None,
        assigned: BTreeSet::new(),
    }
    .script()
}

struct Parser {
    tokens: Vec<Token>,
    position: usize,
    nodes: usize,
    plots: usize,
    inputs: usize,
    indicator_seen: bool,
    shape_line: Option<(usize, usize)>,
    assigned: BTreeSet<String>,
}

impl Parser {
    fn script(mut self) -> Result<Script> {
        let mut statements = Vec::new();
        let mut meta = Meta::default();
        loop {
            self.skip_newlines();
            if matches!(self.peek().kind, TokenKind::Eof) {
                break;
            }
            match self.statement()? {
                Some(Stmt::Indicator { title, overlay, .. }) => {
                    if self.indicator_seen {
                        return Err(self.error_here("indicator() may only appear once"));
                    }
                    self.indicator_seen = true;
                    meta.title = title;
                    meta.overlay = overlay;
                }
                Some(statement) => statements.push(statement),
                None => {}
            }
            self.terminator()?;
        }
        if self.plots == 0 {
            return Err(self.error_here("script must contain at least one plot() or plotshape()"));
        }
        if let Some((line, column)) = self.shape_line {
            if !meta.overlay {
                return Err(Diagnostic::new(
                    "plotshape() is only supported when overlay=true",
                    line,
                    column,
                ));
            }
        }
        Ok(Script { meta, statements })
    }

    fn statement(&mut self) -> Result<Option<Stmt>> {
        let token = self.peek().clone();
        if let TokenKind::Ident(name) = &token.kind {
            if UNSUPPORTED.contains(&name.as_str()) {
                return Err(Diagnostic::new(
                    format!("'{name}' is not supported in this subset"),
                    token.line,
                    token.column,
                ));
            }
            if name == "indicator" && matches!(self.peek_kind(1), TokenKind::LParen) {
                return self.indicator_statement().map(Some);
            }
            if name == "plot" && matches!(self.peek_kind(1), TokenKind::LParen) {
                return self.plot_statement().map(Some);
            }
            if name == "plotshape" && matches!(self.peek_kind(1), TokenKind::LParen) {
                return self.plotshape_statement().map(Some);
            }
            if matches!(self.peek_kind(1), TokenKind::Colon) {
                return Err(Diagnostic::new(
                    "reassignment ':=' is not supported in this subset",
                    token.line,
                    token.column,
                ));
            }
        }

        let TokenKind::Ident(name) = token.kind else {
            return Err(Diagnostic::new(
                "expected an assignment, indicator(), plot(), or plotshape()",
                token.line,
                token.column,
            ));
        };
        if RESERVED_SERIES.contains(&name.as_str()) {
            return Err(Diagnostic::new(
                format!("cannot assign to built-in series '{name}'"),
                token.line,
                token.column,
            ));
        }
        if !self.assigned.insert(name.clone()) {
            return Err(Diagnostic::new(
                format!("variable '{name}' is already defined"),
                token.line,
                token.column,
            ));
        }
        self.advance();
        self.expect(&TokenKind::Assign, "'=' after the variable name")?;
        let expr = self.expression()?;
        if let Expr::Call {
            name: function,
            args,
            line,
            column,
        } = &expr
        {
            if function.starts_with("input.") {
                self.inputs += 1;
                if self.inputs > MAX_SCRIPT_INPUTS {
                    return Err(Diagnostic::new(
                        format!("at most {MAX_SCRIPT_INPUTS} input declarations are supported"),
                        *line,
                        *column,
                    ));
                }
                let def = input_definition(&name, function, args, *line, *column)?;
                return Ok(Some(Stmt::Input {
                    def,
                    line: token.line,
                }));
            }
        }
        if let Some((line, column)) = find_input_call(&expr) {
            return Err(Diagnostic::new(
                "input.* declarations must be assigned at the top level",
                line,
                column,
            ));
        }
        Ok(Some(Stmt::Assign {
            name,
            expr,
            line: token.line,
        }))
    }

    fn indicator_statement(&mut self) -> Result<Stmt> {
        let token = self.advance();
        let args = self.arguments()?;
        let mut title = None;
        let mut overlay = true;
        let mut positional = 0usize;
        for arg in args {
            match arg.name.as_deref() {
                Some("title") => title = Some(string_arg(arg.value, token.line)?),
                Some("overlay") => overlay = bool_arg(arg.value, token.line)?,
                Some(other) => {
                    return Err(Diagnostic::new(
                        format!("indicator() does not support the '{other}' argument"),
                        token.line,
                        token.column,
                    ));
                }
                None => {
                    if positional == 0 {
                        title = Some(string_arg(arg.value, token.line)?);
                    } else {
                        return Err(Diagnostic::new(
                            "indicator() accepts only one positional title",
                            token.line,
                            token.column,
                        ));
                    }
                    positional += 1;
                }
            }
        }
        if let Some(title) = &title {
            if title.chars().count() > 60 {
                return Err(Diagnostic::new(
                    "indicator title must be 60 characters or fewer",
                    token.line,
                    token.column,
                ));
            }
        }
        Ok(Stmt::Indicator {
            title,
            overlay,
            line: token.line,
        })
    }

    fn plot_statement(&mut self) -> Result<Stmt> {
        let token = self.advance();
        let args = self.arguments()?;
        let mut series = None;
        let mut title = None;
        let mut style = PlotStyle::Line;
        let mut color = PlotColor::Theme;
        let mut width = None;
        let mut positional = 0usize;
        for arg in args {
            match arg.name.as_deref() {
                Some("series") => series = Some(arg.value),
                Some("title") => title = Some(string_arg(arg.value, token.line)?),
                Some("style") => {
                    style = plot_style_arg(&arg.value, token.line, token.column)?;
                }
                Some("color") => {
                    color = plot_color_arg(&arg.value, token.line, token.column)?;
                }
                Some("width") => {
                    width = Some(plot_width_arg(&arg.value, token.line, token.column)?);
                }
                Some(other) => {
                    return Err(Diagnostic::new(
                        format!("plot() does not support the '{other}' argument"),
                        token.line,
                        token.column,
                    ));
                }
                None => {
                    if positional == 0 {
                        series = Some(arg.value);
                    } else {
                        return Err(Diagnostic::new(
                            "plot() accepts only one positional series",
                            token.line,
                            token.column,
                        ));
                    }
                    positional += 1;
                }
            }
        }
        let Some(series) = series else {
            return Err(Diagnostic::new(
                "plot() needs a series argument",
                token.line,
                token.column,
            ));
        };
        if let Some((line, column)) = find_input_call(&series) {
            return Err(Diagnostic::new(
                "input.* declarations must be assigned at the top level",
                line,
                column,
            ));
        }
        self.count_drawing(token.line, token.column)?;
        Ok(Stmt::Plot {
            series,
            title,
            options: PlotOptions {
                style,
                color,
                width,
            },
            line: token.line,
        })
    }

    fn plotshape_statement(&mut self) -> Result<Stmt> {
        let token = self.advance();
        let args = self.arguments()?;
        let mut series = None;
        let mut title = None;
        let mut shape = ShapeStyle::Circle;
        let mut location = MarkerLocation::AboveBar;
        let mut color = PlotColor::Theme;
        let mut positional = 0usize;
        for arg in args {
            match arg.name.as_deref() {
                Some("series") => series = Some(arg.value),
                Some("title") => title = Some(string_arg(arg.value, token.line)?),
                Some("style") => {
                    shape = shape_style_arg(&arg.value, token.line, token.column)?;
                }
                Some("location") => {
                    location = marker_location_arg(&arg.value, token.line, token.column)?;
                }
                Some("color") => {
                    color = plot_color_arg(&arg.value, token.line, token.column)?;
                }
                Some(other) => {
                    return Err(Diagnostic::new(
                        format!("plotshape() does not support the '{other}' argument"),
                        token.line,
                        token.column,
                    ));
                }
                None => {
                    if positional == 0 {
                        series = Some(arg.value);
                    } else {
                        return Err(Diagnostic::new(
                            "plotshape() accepts only one positional series",
                            token.line,
                            token.column,
                        ));
                    }
                    positional += 1;
                }
            }
        }
        let Some(series) = series else {
            return Err(Diagnostic::new(
                "plotshape() needs a condition",
                token.line,
                token.column,
            ));
        };
        if let Some((line, column)) = find_input_call(&series) {
            return Err(Diagnostic::new(
                "input.* declarations must be assigned at the top level",
                line,
                column,
            ));
        }
        self.count_drawing(token.line, token.column)?;
        if self.shape_line.is_none() {
            self.shape_line = Some((token.line, token.column));
        }
        Ok(Stmt::PlotShape {
            series,
            title,
            shape,
            location,
            color,
            line: token.line,
        })
    }

    fn count_drawing(&mut self, line: usize, column: usize) -> Result<()> {
        self.plots += 1;
        if self.plots > MAX_SCRIPT_PLOTS {
            return Err(Diagnostic::new(
                format!("at most {MAX_SCRIPT_PLOTS} plot() or plotshape() calls are supported"),
                line,
                column,
            ));
        }
        Ok(())
    }

    fn arguments(&mut self) -> Result<Vec<Arg>> {
        self.expect(&TokenKind::LParen, "'('")?;
        let mut args = Vec::new();
        if self.eat(&TokenKind::RParen) {
            return Ok(args);
        }
        loop {
            let name = if let TokenKind::Ident(name) = &self.peek().kind {
                if matches!(self.peek_kind(1), TokenKind::Assign) {
                    let name = name.clone();
                    self.advance();
                    self.advance();
                    Some(name)
                } else {
                    None
                }
            } else {
                None
            };
            let value = self.expression()?;
            args.push(Arg { name, value });
            if self.eat(&TokenKind::Comma) {
                continue;
            }
            self.expect(&TokenKind::RParen, "')'")?;
            return Ok(args);
        }
    }

    fn expression(&mut self) -> Result<Expr> {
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
            TokenKind::True => Expr::Bool(true),
            TokenKind::False => Expr::Bool(false),
            TokenKind::Na if matches!(self.peek().kind, TokenKind::LParen) => {
                let args = self.arguments()?;
                Expr::Call {
                    name: "na".to_string(),
                    args,
                    line,
                    column,
                }
            }
            TokenKind::Na => Expr::Na,
            TokenKind::Ident(name) => {
                if matches!(self.peek().kind, TokenKind::LParen) {
                    let args = self.arguments()?;
                    Expr::Call {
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

    fn terminator(&mut self) -> Result<()> {
        match self.peek().kind {
            TokenKind::Newline => {
                self.advance();
                Ok(())
            }
            TokenKind::Eof => Ok(()),
            _ => Err(self.error_here("expected a newline after the statement")),
        }
    }

    fn node(&mut self, line: usize, column: usize) -> Result<()> {
        self.nodes += 1;
        if self.nodes > MAX_AST_NODES {
            return Err(Diagnostic::new(
                format!("script is too complex; at most {MAX_AST_NODES} expression nodes"),
                line,
                column,
            ));
        }
        Ok(())
    }

    fn skip_newlines(&mut self) {
        while matches!(self.peek().kind, TokenKind::Newline) {
            self.advance();
        }
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.position.min(self.tokens.len().saturating_sub(1))]
    }

    fn peek_kind(&self, ahead: usize) -> &TokenKind {
        &self
            .tokens
            .get(self.position + ahead)
            .unwrap_or_else(|| self.tokens.last().expect("lexer emits EOF"))
            .kind
    }

    fn advance(&mut self) -> Token {
        let token = self.peek().clone();
        if self.position < self.tokens.len().saturating_sub(1) {
            self.position += 1;
        }
        token
    }

    fn eat(&mut self, kind: &TokenKind) -> bool {
        if self.peek().kind == *kind {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, kind: &TokenKind, what: &str) -> Result<Token> {
        if self.peek().kind == *kind {
            Ok(self.advance())
        } else {
            Err(self.error_here(format!(
                "expected {what}, found {}",
                describe(&self.peek().kind)
            )))
        }
    }

    fn error_here(&self, message: impl Into<String>) -> Diagnostic {
        let token = self.peek();
        Diagnostic::new(message, token.line, token.column)
    }
}

fn string_arg(expr: Expr, line: usize) -> Result<String> {
    match expr {
        Expr::String { value, .. } => Ok(value),
        _ => Err(Diagnostic::new("expected a string literal", line, 1)),
    }
}

fn bool_arg(expr: Expr, line: usize) -> Result<bool> {
    match expr {
        Expr::Bool(value) => Ok(value),
        _ => Err(Diagnostic::new("expected true or false", line, 1)),
    }
}

fn describe(kind: &TokenKind) -> &'static str {
    match kind {
        TokenKind::Number(_) => "a number",
        TokenKind::String(_) => "a string",
        TokenKind::Ident(_) => "an identifier",
        TokenKind::True | TokenKind::False => "a boolean",
        TokenKind::Na => "na",
        TokenKind::And => "and",
        TokenKind::Or => "or",
        TokenKind::Not => "not",
        TokenKind::LParen => "'('",
        TokenKind::RParen => "')'",
        TokenKind::LBracket => "'['",
        TokenKind::RBracket => "']'",
        TokenKind::Comma => "','",
        TokenKind::Assign => "'='",
        TokenKind::Plus => "'+'",
        TokenKind::Minus => "'-'",
        TokenKind::Star => "'*'",
        TokenKind::Slash => "'/'",
        TokenKind::Percent => "'%'",
        TokenKind::Equal => "'=='",
        TokenKind::NotEqual => "'!='",
        TokenKind::Less => "'<'",
        TokenKind::LessEqual => "'<='",
        TokenKind::Greater => "'>'",
        TokenKind::GreaterEqual => "'>='",
        TokenKind::Question => "'?'",
        TokenKind::Colon => "':'",
        TokenKind::Newline => "a newline",
        TokenKind::Eof => "the end of the script",
    }
}
