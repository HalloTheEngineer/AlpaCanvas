//! Sequential bar-by-bar evaluator for the supported Pine subset.

mod calls;
mod expr;
mod objects;
mod state;
mod value;

use crate::ast::{PlotOptions, Stmt, VarType};
use crate::builtins;
use crate::diagnostics::{Diagnostic, Result};
use crate::input::InputKind;
use crate::{Program, Series, MAX_OPERATIONS};
use alpa_domain::Bar;
use alpa_indicators::{
    FillValues, HLineStyle, LineRole, LineStyle, LineValues, MarkerLocation, Output, Pane,
    PlotColor, ScriptInputValue, ScriptObjects, ShapeStyle,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use value::{check_type, series_value, Value};

pub fn evaluate(program: &Program, bars: &[Bar]) -> Result<Output> {
    evaluate_with_inputs(program, bars, &BTreeMap::new())
}

pub fn evaluate_with_inputs(
    program: &Program,
    bars: &[Bar],
    inputs: &BTreeMap<String, ScriptInputValue>,
) -> Result<Output> {
    let mut context = Context::new(bars, inputs, program.meta.overlay);
    context.register_drawings(&program.statements);
    for bar in 0..bars.len() {
        context.bar = bar;
        context.begin_bar();
        for statement in &program.statements {
            context.execute(statement)?;
        }
    }
    context.finish()
}

#[derive(Clone)]
struct Variable {
    value: Value,
    history: Vec<Value>,
    var_type: Option<VarType>,
}

enum Drawing {
    Plot {
        options: PlotOptions,
        values: Series,
    },
    Shape {
        shape: ShapeStyle,
        location: MarkerLocation,
        color: PlotColor,
        offset: i32,
        values: Series,
    },
    Level {
        price: f64,
        style: HLineStyle,
        color: PlotColor,
        width: Option<f64>,
    },
    Fill {
        upper: Series,
        lower: Series,
        color: PlotColor,
    },
    Background {
        values: Series,
        color: PlotColor,
        offset: i32,
    },
}

pub(super) struct Context<'a> {
    bars: &'a [Bar],
    inputs: &'a BTreeMap<String, ScriptInputValue>,
    overlay: bool,
    bar: usize,
    variables: HashMap<String, Variable>,
    var_done: HashSet<String>,
    states: HashMap<u32, state::BuiltinState>,
    drawings: BTreeMap<u32, Drawing>,
    objects: BTreeMap<u32, objects::Object>,
    next_object: u32,
    operations: u64,
}

impl<'a> Context<'a> {
    fn new(bars: &'a [Bar], inputs: &'a BTreeMap<String, ScriptInputValue>, overlay: bool) -> Self {
        Self {
            bars,
            inputs,
            overlay,
            bar: 0,
            variables: HashMap::new(),
            var_done: HashSet::new(),
            states: HashMap::new(),
            drawings: BTreeMap::new(),
            objects: BTreeMap::new(),
            next_object: 0,
            operations: 0,
        }
    }

    fn register_drawings(&mut self, statements: &[Stmt]) {
        let length = self.bars.len();
        for statement in statements {
            match statement {
                Stmt::Plot { id, options, .. } => {
                    self.drawings.insert(
                        *id,
                        Drawing::Plot {
                            options: options.clone(),
                            values: vec![None; length],
                        },
                    );
                }
                Stmt::PlotShape {
                    id,
                    shape,
                    location,
                    color,
                    offset,
                    ..
                } => {
                    self.drawings.insert(
                        *id,
                        Drawing::Shape {
                            shape: *shape,
                            location: *location,
                            color: *color,
                            offset: *offset,
                            values: vec![None; length],
                        },
                    );
                }
                Stmt::HLine {
                    id,
                    price,
                    style,
                    color,
                    width,
                    ..
                } => {
                    self.drawings.insert(
                        *id,
                        Drawing::Level {
                            price: *price,
                            style: *style,
                            color: *color,
                            width: *width,
                        },
                    );
                }
                Stmt::Fill { id, color, .. } => {
                    self.drawings.insert(
                        *id,
                        Drawing::Fill {
                            upper: vec![None; length],
                            lower: vec![None; length],
                            color: *color,
                        },
                    );
                }
                Stmt::BgColor {
                    id, color, offset, ..
                } => {
                    self.drawings.insert(
                        *id,
                        Drawing::Background {
                            values: vec![None; length],
                            color: *color,
                            offset: *offset,
                        },
                    );
                }
                Stmt::If {
                    branches,
                    otherwise,
                    ..
                } => {
                    for (_, body) in branches {
                        self.register_drawings(body);
                    }
                    if let Some(body) = otherwise {
                        self.register_drawings(body);
                    }
                }
                _ => {}
            }
        }
    }

    fn begin_bar(&mut self) {
        let bar = self.bar;
        for variable in self.variables.values_mut() {
            while variable.history.len() < bar {
                variable.history.push(Value::Na);
            }
            variable.history.push(variable.value.clone());
        }
    }

    fn execute(&mut self, statement: &Stmt) -> Result<()> {
        match statement {
            Stmt::Indicator { .. } => Ok(()),
            Stmt::Input { def, line } => {
                let value = match def.resolve(self.inputs) {
                    ScriptInputValue::Int(value) => Value::Number(value as f64),
                    ScriptInputValue::Float(value) => Value::Number(value),
                    ScriptInputValue::Bool(value) => Value::Bool(value),
                    ScriptInputValue::Source(name) => self.identifier(&name, *line, 1)?,
                };
                let var_type = match def.kind {
                    InputKind::Int => Some(VarType::Int),
                    InputKind::Float | InputKind::Source => Some(VarType::Float),
                    InputKind::Bool => Some(VarType::Bool),
                };
                if self.variables.contains_key(&def.name) {
                    self.set_variable(&def.name, value, *line, var_type)
                } else {
                    self.declare(def.name.clone(), value, var_type, *line)
                }
            }
            Stmt::Assign {
                name,
                expr,
                var,
                var_type,
                line,
                ..
            } => {
                if *var && self.var_done.contains(name) {
                    return Ok(());
                }
                let value = self.eval(expr)?;
                if *var {
                    self.var_done.insert(name.clone());
                }
                if self.variables.contains_key(name) {
                    self.set_variable(name, value, *line, *var_type)
                } else {
                    self.declare(name.clone(), value, *var_type, *line)
                }
            }
            Stmt::Reassign { name, expr, line } => {
                let value = self.eval(expr)?;
                if !self.variables.contains_key(name) {
                    return Err(Diagnostic::new(
                        format!("unknown variable '{name}'; declare it with '='"),
                        *line,
                        1,
                    ));
                }
                self.set_variable(name, value, *line, None)
            }
            Stmt::If {
                branches,
                otherwise,
                ..
            } => {
                for (condition, body) in branches {
                    if self.eval(condition)?.truth().unwrap_or(false) {
                        return self.execute_block(body);
                    }
                }
                if let Some(body) = otherwise {
                    self.execute_block(body)?;
                }
                Ok(())
            }
            Stmt::Plot {
                id, series, line, ..
            } => {
                let value = self.eval(series)?;
                let number = series_value(value, "plot()", *line)?;
                self.set_drawing_value(*id, number, *line)
            }
            Stmt::PlotShape {
                id, series, line, ..
            } => {
                let value = self.eval(series)?;
                let number = series_value(value, "plotshape()", *line)?;
                self.set_drawing_value(*id, number, *line)
            }
            Stmt::HLine { .. } => Ok(()),
            Stmt::Fill {
                id,
                upper,
                lower,
                line,
                ..
            } => {
                let upper = series_value(self.eval(upper)?, "fill()", *line)?;
                let lower = series_value(self.eval(lower)?, "fill()", *line)?;
                let bar = self.bar;
                if let Some(Drawing::Fill {
                    upper: upper_values,
                    lower: lower_values,
                    ..
                }) = self.drawings.get_mut(id)
                {
                    upper_values[bar] = upper;
                    lower_values[bar] = lower;
                }
                Ok(())
            }
            Stmt::BgColor {
                id, series, line, ..
            } => {
                let value = self.eval(series)?;
                let number = series_value(value, "bgcolor()", *line)?;
                self.set_drawing_value(*id, number, *line)
            }
            Stmt::Expr { expr, .. } => {
                self.eval(expr)?;
                Ok(())
            }
        }
    }

    fn execute_block(&mut self, statements: &[Stmt]) -> Result<()> {
        for statement in statements {
            self.execute(statement)?;
        }
        Ok(())
    }

    fn set_drawing_value(&mut self, id: u32, value: Option<f64>, line: usize) -> Result<()> {
        let bar = self.bar;
        match self.drawings.get_mut(&id) {
            Some(Drawing::Plot { values, .. })
            | Some(Drawing::Shape { values, .. })
            | Some(Drawing::Background { values, .. }) => {
                values[bar] = value;
                Ok(())
            }
            _ => Err(Diagnostic::new(
                "internal error: drawing was not registered",
                line,
                1,
            )),
        }
    }

    fn declare(
        &mut self,
        name: String,
        value: Value,
        var_type: Option<VarType>,
        line: usize,
    ) -> Result<()> {
        check_type(var_type, &value, line)?;
        let bar = self.bar;
        let mut history = Vec::with_capacity(bar + 1);
        history.resize(bar, Value::Na);
        history.push(value.clone());
        self.variables.insert(
            name,
            Variable {
                value,
                history,
                var_type,
            },
        );
        Ok(())
    }

    fn set_variable(
        &mut self,
        name: &str,
        value: Value,
        line: usize,
        var_type: Option<VarType>,
    ) -> Result<()> {
        let bar = self.bar;
        let Some(variable) = self.variables.get_mut(name) else {
            return Err(Diagnostic::new(
                format!("unknown variable '{name}'; declare it with '='"),
                line,
                1,
            ));
        };
        check_type(var_type.or(variable.var_type), &value, line)?;
        variable.value = value.clone();
        while variable.history.len() < bar {
            variable.history.push(Value::Na);
        }
        if variable.history.len() == bar {
            variable.history.push(value);
        } else {
            variable.history[bar] = value;
        }
        if variable.var_type.is_none() {
            variable.var_type = var_type;
        }
        Ok(())
    }

    fn finish(self) -> Result<Output> {
        let mut plots = Vec::new();
        let mut shapes = Vec::new();
        let mut levels = Vec::new();
        let mut fills = Vec::new();
        let mut backgrounds = Vec::new();
        for (_, drawing) in self.drawings {
            match drawing {
                Drawing::Plot { options, values } => plots.push((values, options)),
                Drawing::Shape {
                    shape,
                    location,
                    color,
                    offset,
                    values,
                } => shapes.push((values, shape, location, color, offset)),
                Drawing::Level {
                    price,
                    style,
                    color,
                    width,
                } => levels.push((price, style, color, width)),
                Drawing::Fill {
                    upper,
                    lower,
                    color,
                } => fills.push(FillValues {
                    upper,
                    lower,
                    color,
                }),
                Drawing::Background {
                    values,
                    color,
                    offset,
                } => backgrounds.push((values, color, offset)),
            }
        }
        let mut objects_out = ScriptObjects::default();
        for object in self.objects.into_values() {
            match object {
                objects::Object::Line(line) => objects_out.lines.push(line),
                objects::Object::Label(label) => objects_out.labels.push(label),
                objects::Object::Box(box_object) => objects_out.boxes.push(box_object),
            }
        }
        if plots.is_empty()
            && shapes.is_empty()
            && levels.is_empty()
            && fills.is_empty()
            && backgrounds.is_empty()
            && objects_out.is_empty()
        {
            return Err(Diagnostic::new(
                "script must draw something: plot(), plotshape(), hline(), fill(), bgcolor(), line.new(), label.new(), or box.new()",
                1,
                1,
            ));
        }
        let length = self.bars.len();
        let mut lines = Vec::with_capacity(plots.len() + shapes.len() + levels.len());
        for (index, (values, options)) in plots.into_iter().enumerate() {
            lines.push(LineValues {
                role: LineRole::Plot(index as u8),
                values: shift_series(values, options.offset),
                style: LineStyle::Plot(options.style),
                color: options.color,
                width: options.width,
                location: MarkerLocation::AboveBar,
            });
        }
        for (index, (values, shape, location, color, offset)) in shapes.into_iter().enumerate() {
            lines.push(LineValues {
                role: LineRole::Shape(index as u8),
                values: shift_series(values, offset),
                style: LineStyle::Shape(shape),
                color,
                width: None,
                location,
            });
        }
        let mut backgrounds_out = Vec::new();
        for (values, color, offset) in backgrounds {
            let values = shift_series(values, offset);
            let lower = background_levels(values, self.bars);
            let upper = vec![Some(background_top(self.bars)); length];
            backgrounds_out.push(FillValues {
                upper,
                lower,
                color,
            });
        }
        for (index, (price, style, color, width)) in levels.into_iter().enumerate() {
            lines.push(LineValues {
                role: LineRole::Level(index as u8),
                values: vec![Some(price); length],
                style: LineStyle::Level(style),
                color,
                width,
                location: MarkerLocation::AboveBar,
            });
        }
        Ok(Output {
            pane: if self.overlay {
                Pane::Overlay
            } else {
                Pane::Separate
            },
            range: None,
            lines,
            fills: fills.into_iter().chain(backgrounds_out).collect(),
            objects: objects_out,
        })
    }

    pub(super) fn tick(&mut self, count: usize, line: usize, column: usize) -> Result<()> {
        self.operations = self.operations.saturating_add(count as u64);
        if self.operations > MAX_OPERATIONS {
            return Err(Diagnostic::new(
                "script evaluation is too expensive; simplify the script",
                line,
                column,
            ));
        }
        Ok(())
    }
}

/// Upper edge of a background band, just above the pane's highest price.
fn background_top(bars: &[Bar]) -> f64 {
    bars.iter()
        .filter_map(|bar| builtins::decimal(bar.high))
        .fold(f64::NEG_INFINITY, f64::max)
}

fn background_levels(values: Series, bars: &[Bar]) -> Series {
    let boolean = values
        .iter()
        .flatten()
        .all(|value| *value == 0.0 || *value == 1.0);
    if boolean {
        let floor = bars
            .iter()
            .filter_map(|bar| builtins::decimal(bar.low))
            .fold(f64::INFINITY, f64::min);
        let floor = if floor.is_finite() { floor } else { 0.0 };
        return values
            .into_iter()
            .map(|value| match value {
                Some(flag) if flag != 0.0 => Some(floor),
                _ => None,
            })
            .collect();
    }
    values
}

fn shift_series(values: Series, offset: i32) -> Series {
    if offset == 0 {
        return values;
    }
    let length = values.len();
    let mut shifted = vec![None; length];
    for (index, value) in values.into_iter().enumerate() {
        let target = index as i64 + i64::from(offset);
        if target >= 0 && target < length as i64 {
            shifted[target as usize] = value;
        }
    }
    shifted
}
