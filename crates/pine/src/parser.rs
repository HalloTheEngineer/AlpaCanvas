//! Recursive-descent parser for the supported Pine subset.

use crate::ast::{Arg, Expr, Meta, Script, Stmt, VarType};
use crate::diagnostics::{Diagnostic, Result};
use crate::input::MAX_SCRIPT_INPUTS;
use crate::lexer::{Token, TokenKind};
use crate::MAX_AST_NODES;
use std::collections::BTreeSet;

mod drawings;
mod expr;
mod input;
pub(crate) mod plot_args;
use self::input::{find_input_call, input_definition};

const UNSUPPORTED: &[&str] = &[
    "for",
    "while",
    "strategy",
    "security",
    "alert",
    "alertcondition",
    "barcolor",
    "input",
    "array",
    "matrix",
    "request",
    "runtime",
];

const IGNORED_INDICATOR_ARGS: &[&str] = &[
    "precision",
    "format",
    "timeframe",
    "timeframe_gaps",
    "max_bars_back",
    "max_labels_count",
    "max_lines_count",
    "max_boxes_count",
    "max_polylines_count",
    "explicit_plot_zorder",
    "behind_chart",
    "scale",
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
        objects: 0,
        inputs: 0,
        next_id: 0,
        indicator_seen: false,
        shape_line: None,
        bg_line: None,
        assigned: BTreeSet::new(),
        line_closed: false,
    }
    .script()
}

struct Parser {
    tokens: Vec<Token>,
    position: usize,
    nodes: usize,
    plots: usize,
    objects: usize,
    inputs: usize,
    next_id: u32,
    indicator_seen: bool,
    shape_line: Option<(usize, usize)>,
    bg_line: Option<(usize, usize)>,
    assigned: BTreeSet<String>,
    /// True when the previous construct already consumed its trailing newline.
    line_closed: bool,
}

impl Parser {
    fn script(mut self) -> Result<Script> {
        let mut statements = Vec::new();
        let mut meta = Meta::default();
        loop {
            self.skip_newlines();
            match self.peek().kind {
                TokenKind::Eof => break,
                TokenKind::Dedent => {
                    self.advance();
                    continue;
                }
                _ => {}
            }
            match self.statement(false)? {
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
        if self.plots == 0 && self.objects == 0 {
            return Err(self.error_here(
                "script must draw something: plot(), plotshape(), hline(), fill(), bgcolor(), line.new(), label.new(), or box.new()",
            ));
        }
        if let (Some((line, column)), false) = (self.bg_line, meta.overlay) {
            return Err(Diagnostic::new(
                "bgcolor() is only supported when overlay=true",
                line,
                column,
            ));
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

    fn statement(&mut self, local: bool) -> Result<Option<Stmt>> {
        self.line_closed = false;
        let token = self.peek().clone();
        if let TokenKind::Ident(name) = &token.kind {
            if name == "if" {
                return self.if_statement().map(Some);
            }
            if name == "else" {
                return Err(Diagnostic::new(
                    "'else' must follow an if block",
                    token.line,
                    token.column,
                ));
            }
            if name == "var" {
                return self.var_statement(local).map(Some);
            }
            if let Some(var_type) = VarType::from_name(name) {
                if matches!(self.peek_kind(1), TokenKind::Ident(_)) {
                    self.advance();
                    return self.assignment(local, Some(var_type)).map(Some);
                }
            }
            if UNSUPPORTED.contains(&name.as_str()) {
                return Err(Diagnostic::new(
                    format!("'{name}' is not supported in this subset"),
                    token.line,
                    token.column,
                ));
            }
            if name == "indicator" && matches!(self.peek_kind(1), TokenKind::LParen) {
                if local {
                    return Err(Diagnostic::new(
                        "indicator() must appear at the top level",
                        token.line,
                        token.column,
                    ));
                }
                return self.indicator_statement().map(Some);
            }
            if name == "plot" && matches!(self.peek_kind(1), TokenKind::LParen) {
                return self.plot_statement().map(Some);
            }
            if name == "plotshape" && matches!(self.peek_kind(1), TokenKind::LParen) {
                return self.plotshape_statement().map(Some);
            }
            if name == "hline" && matches!(self.peek_kind(1), TokenKind::LParen) {
                return self.hline_statement().map(Some);
            }
            if name == "fill" && matches!(self.peek_kind(1), TokenKind::LParen) {
                return self.fill_statement().map(Some);
            }
            if name == "bgcolor" && matches!(self.peek_kind(1), TokenKind::LParen) {
                return self.bgcolor_statement().map(Some);
            }
            if name == "plotchar" && matches!(self.peek_kind(1), TokenKind::LParen) {
                return Err(Diagnostic::new(
                    "'plotchar' is not supported in this subset; use plotshape() for markers",
                    token.line,
                    token.column,
                ));
            }
            if matches!(self.peek_kind(1), TokenKind::ColonAssign) {
                self.advance();
                self.advance();
                let expr = self.expression()?;
                return Ok(Some(Stmt::Reassign {
                    name: name.clone(),
                    expr,
                    line: token.line,
                }));
            }
            if matches!(self.peek_kind(1), TokenKind::Assign) {
                return self.assignment(local, None).map(Some);
            }
            if matches!(self.peek_kind(1), TokenKind::LParen) {
                let expr = self.expression()?;
                return Ok(Some(Stmt::Expr {
                    expr,
                    line: token.line,
                }));
            }
        }

        Err(Diagnostic::new(
            "expected an assignment, if, var, indicator(), plot(), plotshape(), hline(), fill(), or bgcolor()",
            token.line,
            token.column,
        ))
    }

    fn var_statement(&mut self, local: bool) -> Result<Stmt> {
        let token = self.advance();
        let var_type = self.type_annotation();
        let TokenKind::Ident(name) = self.peek().kind.clone() else {
            return Err(self.error_here("expected a variable name after var"));
        };
        self.advance();
        self.expect(&TokenKind::Assign, "'=' after the variable name")?;
        let expr = self.expression()?;
        self.assignment_with(name, expr, true, local, var_type, token.line)
    }

    fn assignment(&mut self, local: bool, var_type: Option<VarType>) -> Result<Stmt> {
        let token = self.advance();
        let TokenKind::Ident(name) = token.kind else {
            return Err(Diagnostic::new(
                "expected a variable name",
                token.line,
                token.column,
            ));
        };
        self.expect(&TokenKind::Assign, "'=' after the variable name")?;
        let expr = self.expression()?;
        self.assignment_with(name, expr, false, local, var_type, token.line)
    }

    fn assignment_with(
        &mut self,
        name: String,
        expr: Expr,
        var: bool,
        local: bool,
        var_type: Option<VarType>,
        line: usize,
    ) -> Result<Stmt> {
        if RESERVED_SERIES.contains(&name.as_str()) {
            return Err(Diagnostic::new(
                format!("cannot assign to built-in series '{name}'"),
                line,
                1,
            ));
        }
        if !local && !self.assigned.insert(name.clone()) {
            return Err(Diagnostic::new(
                format!("variable '{name}' is already defined; use ':=' to reassign it"),
                line,
                1,
            ));
        }
        if let Expr::Call {
            name: function,
            args,
            line,
            column,
            ..
        } = &expr
        {
            if function.starts_with("input.") {
                if local {
                    return Err(Diagnostic::new(
                        "input.* declarations must be assigned at the top level",
                        *line,
                        *column,
                    ));
                }
                self.inputs += 1;
                if self.inputs > MAX_SCRIPT_INPUTS {
                    return Err(Diagnostic::new(
                        format!("at most {MAX_SCRIPT_INPUTS} input declarations are supported"),
                        *line,
                        *column,
                    ));
                }
                let def = input_definition(&name, function, args, *line, *column)?;
                return Ok(Stmt::Input { def, line: *line });
            }
        }
        if let Some((line, column)) = find_input_call(&expr) {
            return Err(Diagnostic::new(
                "input.* declarations must be assigned at the top level",
                line,
                column,
            ));
        }
        Ok(Stmt::Assign {
            name,
            expr,
            var,
            local,
            var_type,
            line,
        })
    }

    fn type_annotation(&mut self) -> Option<VarType> {
        let TokenKind::Ident(name) = &self.peek().kind else {
            return None;
        };
        let var_type = VarType::from_name(name)?;
        if !matches!(self.peek_kind(1), TokenKind::Ident(_)) {
            return None;
        }
        self.advance();
        Some(var_type)
    }

    fn if_statement(&mut self) -> Result<Stmt> {
        let token = self.advance();
        let condition = self.expression()?;
        let body = self.block("if")?;
        let mut branches = vec![(condition, body)];
        let mut otherwise = None;
        while let TokenKind::Ident(name) = &self.peek().kind {
            if name != "else" {
                break;
            }
            self.advance();
            if matches!(self.peek().kind, TokenKind::Ident(ref name) if name == "if") {
                self.advance();
                let condition = self.expression()?;
                let body = self.block("else if")?;
                branches.push((condition, body));
            } else {
                otherwise = Some(self.block("else")?);
                break;
            }
        }
        Ok(Stmt::If {
            branches,
            otherwise,
            line: token.line,
        })
    }

    fn block(&mut self, owner: &str) -> Result<Vec<Stmt>> {
        if !matches!(self.peek().kind, TokenKind::Newline) {
            return Err(self.error_here(format!("expected an indented block after {owner}")));
        }
        self.advance();
        self.skip_newlines();
        if !self.eat(&TokenKind::Indent) {
            return Err(self.error_here(format!("expected an indented block after {owner}")));
        }
        let mut statements = Vec::new();
        loop {
            self.skip_newlines();
            if self.eat(&TokenKind::Dedent) {
                break;
            }
            if matches!(self.peek().kind, TokenKind::Eof) {
                break;
            }
            if let Some(statement) = self.statement(true)? {
                statements.push(statement);
            }
            self.terminator()?;
        }
        self.line_closed = true;
        Ok(statements)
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
                Some("shorttitle") => {}
                Some(other) if IGNORED_INDICATOR_ARGS.contains(&other) => {}
                Some(other) => {
                    return Err(Diagnostic::new(
                        format!("indicator() does not support the '{other}' argument"),
                        token.line,
                        token.column,
                    ));
                }
                None => match positional {
                    0 => title = Some(string_arg(arg.value, token.line)?),
                    1 => {}
                    _ => {
                        return Err(Diagnostic::new(
                            "indicator() accepts only a title and a short title",
                            token.line,
                            token.column,
                        ));
                    }
                },
            }
            if arg.name.is_none() {
                positional += 1;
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

    fn terminator(&mut self) -> Result<()> {
        if self.line_closed {
            self.line_closed = false;
            return Ok(());
        }
        match self.peek().kind {
            TokenKind::Newline => {
                self.advance();
                Ok(())
            }
            TokenKind::Eof | TokenKind::Dedent => Ok(()),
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

    pub(super) fn drawing_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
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
        TokenKind::HexColor(_) => "a colour literal",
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
        TokenKind::ColonAssign => "':='",
        TokenKind::Arrow => "'=>'",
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
        TokenKind::Indent => "an indented block",
        TokenKind::Dedent => "the end of a block",
        TokenKind::Eof => "the end of the script",
    }
}
