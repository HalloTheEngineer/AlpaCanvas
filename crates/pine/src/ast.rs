//! Abstract syntax tree for the supported Pine subset.

use crate::input::InputDef;
use alpa_indicators::{HLineStyle, MarkerLocation, PlotColor, PlotStyle, ShapeStyle};

#[derive(Clone, Debug, PartialEq)]
pub struct Meta {
    pub title: Option<String>,
    pub overlay: bool,
}

impl Default for Meta {
    fn default() -> Self {
        Self {
            title: None,
            overlay: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    Indicator {
        title: Option<String>,
        overlay: bool,
        line: usize,
    },
    Assign {
        name: String,
        expr: Expr,
        line: usize,
    },
    Input {
        def: InputDef,
        line: usize,
    },
    Plot {
        series: Expr,
        title: Option<String>,
        options: PlotOptions,
        line: usize,
    },
    PlotShape {
        series: Expr,
        title: Option<String>,
        shape: ShapeStyle,
        location: MarkerLocation,
        color: PlotColor,
        offset: i32,
        line: usize,
    },
    HLine {
        price: f64,
        title: Option<String>,
        style: HLineStyle,
        color: PlotColor,
        width: Option<f64>,
        line: usize,
    },
    Fill {
        upper: Expr,
        lower: Expr,
        color: PlotColor,
        line: usize,
    },
    BgColor {
        series: Expr,
        color: PlotColor,
        offset: i32,
        line: usize,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlotOptions {
    pub style: PlotStyle,
    pub color: PlotColor,
    pub width: Option<f64>,
    pub offset: i32,
}

impl Default for PlotOptions {
    fn default() -> Self {
        Self {
            style: PlotStyle::Line,
            color: PlotColor::Theme,
            width: None,
            offset: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOp {
    Negate,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    And,
    Or,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Number(f64),
    String {
        value: String,
        line: usize,
        column: usize,
    },
    Bool(bool),
    Na,
    Ident {
        name: String,
        line: usize,
        column: usize,
    },
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
        line: usize,
        column: usize,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
        line: usize,
        column: usize,
    },
    Ternary {
        condition: Box<Expr>,
        when_true: Box<Expr>,
        when_false: Box<Expr>,
        line: usize,
        column: usize,
    },
    Call {
        name: String,
        args: Vec<Arg>,
        line: usize,
        column: usize,
    },
    Index {
        series: Box<Expr>,
        offset: Box<Expr>,
        line: usize,
        column: usize,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arg {
    pub name: Option<String>,
    pub value: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Script {
    pub meta: Meta,
    pub statements: Vec<Stmt>,
}
