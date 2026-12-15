//! Drawing-object calls: line.new(), label.new(), box.new(), and setters.

use super::{Context, Value};
use crate::ast::{Arg, Expr};
use crate::diagnostics::{Diagnostic, Result};
use crate::MAX_SCRIPT_OBJECTS;
use alpa_indicators::{HLineStyle, LabelStyle, ScriptBox, ScriptLabel, ScriptLine};

pub(super) enum Object {
    Line(ScriptLine),
    Label(ScriptLabel),
    Box(ScriptBox),
}

impl<'a> Context<'a> {
    pub(super) fn object_call(
        &mut self,
        name: &str,
        args: &[Arg],
        line: usize,
        column: usize,
    ) -> Option<Result<Value>> {
        let result = if name.starts_with("line.") {
            self.line_call(name, args, line, column)
        } else if name.starts_with("label.") {
            self.label_call(name, args, line, column)
        } else if name.starts_with("box.") {
            self.box_call(name, args, line, column)
        } else {
            return None;
        };
        Some(result)
    }

    fn line_call(&mut self, name: &str, args: &[Arg], line: usize, column: usize) -> Result<Value> {
        match name {
            "line.new" => {
                reject(
                    args,
                    &["x1", "y1", "x2", "y2", "color", "width", "style"],
                    name,
                    line,
                    column,
                )?;
                let start = (
                    self.bar_arg(args, 0, "x1", name, line, column)?,
                    self.price_arg(args, 1, "y1", name, line, column)?,
                );
                let end = (
                    self.bar_arg(args, 2, "x2", name, line, column)?,
                    self.price_arg(args, 3, "y2", name, line, column)?,
                );
                let color = self.optional_color(args, 4, "color", name, line, column)?;
                let width = self
                    .optional_width(args, 5, "width", name, line, column)?
                    .unwrap_or(1.0);
                let style = self.optional_line_style(args, 6, "style", name, line, column)?;
                let id = self.add_object(
                    Object::Line(ScriptLine {
                        start,
                        end,
                        color,
                        width,
                        style,
                    }),
                    line,
                    column,
                )?;
                Ok(Value::Line(id))
            }
            "line.set_xy1" | "line.set_xy2" | "line.set_color" | "line.set_width"
            | "line.set_style" => {
                let id = self.first_handle(args, name, line, column, HandleKind::Line)?;
                match name {
                    "line.set_xy1" | "line.set_xy2" => {
                        let x = self.bar_arg(args, 1, "x", name, line, column)?;
                        let y = self.price_arg(args, 2, "y", name, line, column)?;
                        self.line_mut(id, name, line, column, |object| {
                            if name == "line.set_xy1" {
                                object.start = (x, y);
                            } else {
                                object.end = (x, y);
                            }
                        })
                    }
                    "line.set_color" => {
                        let color = self.color_arg(args, 1, "color", name, line, column)?;
                        self.line_mut(id, name, line, column, |object| object.color = color)
                    }
                    "line.set_width" => {
                        let width = self.required_width(args, 1, "width", name, line, column)?;
                        self.line_mut(id, name, line, column, |object| object.width = width)
                    }
                    _ => {
                        let style = self.required_line_style(args, 1, "style", name, line, column)?;
                        self.line_mut(id, name, line, column, |object| object.style = style)
                    }
                }
            }
            "line.delete" => self.delete_object(args, name, line, column, HandleKind::Line),
            _ => Err(unknown(name, "line.new(), line.set_xy1(), line.set_xy2(), line.set_color(), line.set_width(), line.set_style(), or line.delete()", line, column)),
        }
    }

    fn label_call(
        &mut self,
        name: &str,
        args: &[Arg],
        line: usize,
        column: usize,
    ) -> Result<Value> {
        match name {
            "label.new" => {
                reject(
                    args,
                    &["x", "y", "text", "color", "textcolor", "style"],
                    name,
                    line,
                    column,
                )?;
                let point = (
                    self.bar_arg(args, 0, "x", name, line, column)?,
                    self.price_arg(args, 1, "y", name, line, column)?,
                );
                let text = self.text_arg(args, 2, "text", name, line, column)?;
                let color = self.optional_color(args, 3, "color", name, line, column)?;
                let text_color =
                    self.optional_color(args, 4, "textcolor", name, line, column)?;
                let style = self.optional_label_style(args, 5, "style", name, line, column)?;
                let id = self.add_object(
                    Object::Label(ScriptLabel {
                        point,
                        text,
                        color,
                        text_color,
                        style,
                    }),
                    line,
                    column,
                )?;
                Ok(Value::Label(id))
            }
            "label.set_xy" | "label.set_text" | "label.set_color" | "label.set_textcolor"
            | "label.set_style" => {
                let id = self.first_handle(args, name, line, column, HandleKind::Label)?;
                match name {
                    "label.set_xy" => {
                        let x = self.bar_arg(args, 1, "x", name, line, column)?;
                        let y = self.price_arg(args, 2, "y", name, line, column)?;
                        self.label_mut(id, name, line, column, |object| object.point = (x, y))
                    }
                    "label.set_text" => {
                        let text = self.text_arg(args, 1, "text", name, line, column)?;
                        self.label_mut(id, name, line, column, |object| object.text = text)
                    }
                    "label.set_color" => {
                        let color = self.color_arg(args, 1, "color", name, line, column)?;
                        self.label_mut(id, name, line, column, |object| object.color = color)
                    }
                    "label.set_textcolor" => {
                        let color = self.color_arg(args, 1, "color", name, line, column)?;
                        self.label_mut(id, name, line, column, |object| object.text_color = color)
                    }
                    _ => {
                        let style =
                            self.required_label_style(args, 1, "style", name, line, column)?;
                        self.label_mut(id, name, line, column, |object| object.style = style)
                    }
                }
            }
            "label.delete" => self.delete_object(args, name, line, column, HandleKind::Label),
            _ => Err(unknown(name, "label.new(), label.set_xy(), label.set_text(), label.set_color(), label.set_textcolor(), label.set_style(), or label.delete()", line, column)),
        }
    }

    fn box_call(&mut self, name: &str, args: &[Arg], line: usize, column: usize) -> Result<Value> {
        match name {
            "box.new" => {
                reject(
                    args,
                    &[
                        "left",
                        "top",
                        "right",
                        "bottom",
                        "border_color",
                        "border_width",
                        "border_style",
                        "bgcolor",
                    ],
                    name,
                    line,
                    column,
                )?;
                let start = (
                    self.bar_arg(args, 0, "left", name, line, column)?,
                    self.price_arg(args, 1, "top", name, line, column)?,
                );
                let end = (
                    self.bar_arg(args, 2, "right", name, line, column)?,
                    self.price_arg(args, 3, "bottom", name, line, column)?,
                );
                let border_color =
                    self.optional_color(args, 4, "border_color", name, line, column)?;
                let border_width = self
                    .optional_width(args, 5, "border_width", name, line, column)?
                    .unwrap_or(1.0);
                let border_style =
                    self.optional_line_style(args, 6, "border_style", name, line, column)?;
                let fill_color = self.optional_color(args, 7, "bgcolor", name, line, column)?;
                let id = self.add_object(
                    Object::Box(ScriptBox {
                        start,
                        end,
                        border_color,
                        border_width,
                        border_style,
                        fill_color,
                    }),
                    line,
                    column,
                )?;
                Ok(Value::Box(id))
            }
            "box.set_left"
            | "box.set_top"
            | "box.set_right"
            | "box.set_bottom"
            | "box.set_border_color"
            | "box.set_bgcolor"
            | "box.set_border_width"
            | "box.set_border_style" => {
                let id = self.first_handle(args, name, line, column, HandleKind::Box)?;
                match name {
                    "box.set_left" | "box.set_right" => {
                        let x = self.bar_arg(args, 1, "x", name, line, column)?;
                        self.box_mut(id, name, line, column, |object| {
                            if name == "box.set_left" {
                                object.start.0 = x;
                            } else {
                                object.end.0 = x;
                            }
                        })
                    }
                    "box.set_top" | "box.set_bottom" => {
                        let y = self.price_arg(args, 1, "y", name, line, column)?;
                        self.box_mut(id, name, line, column, |object| {
                            if name == "box.set_top" {
                                object.start.1 = y;
                            } else {
                                object.end.1 = y;
                            }
                        })
                    }
                    "box.set_border_color" | "box.set_bgcolor" => {
                        let color = self.color_arg(args, 1, "color", name, line, column)?;
                        self.box_mut(id, name, line, column, |object| {
                            if name == "box.set_border_color" {
                                object.border_color = color;
                            } else {
                                object.fill_color = color;
                            }
                        })
                    }
                    "box.set_border_width" => {
                        let width = self.required_width(args, 1, "width", name, line, column)?;
                        self.box_mut(id, name, line, column, |object| object.border_width = width)
                    }
                    _ => {
                        let style =
                            self.required_line_style(args, 1, "style", name, line, column)?;
                        self.box_mut(id, name, line, column, |object| object.border_style = style)
                    }
                }
            }
            "box.delete" => self.delete_object(args, name, line, column, HandleKind::Box),
            _ => Err(unknown(
                name,
                "box.new(), the box.set_*() setters, or box.delete()",
                line,
                column,
            )),
        }
    }

    fn add_object(&mut self, object: Object, line: usize, column: usize) -> Result<u32> {
        if self.objects.len() >= MAX_SCRIPT_OBJECTS {
            return Err(Diagnostic::new(
                format!(
                    "at most {MAX_SCRIPT_OBJECTS} lines, labels, and boxes can exist at once; delete unused objects or create them on the last bar"
                ),
                line,
                column,
            ));
        }
        self.next_object = self.next_object.saturating_add(1);
        let id = self.next_object;
        self.objects.insert(id, object);
        Ok(id)
    }

    fn line_mut(
        &mut self,
        id: u32,
        function: &str,
        line: usize,
        column: usize,
        change: impl FnOnce(&mut ScriptLine),
    ) -> Result<Value> {
        match self.objects.get_mut(&id) {
            Some(Object::Line(object)) => change(object),
            _ => {
                return Err(Diagnostic::new(
                    format!("{function}() received a line that no longer exists"),
                    line,
                    column,
                ));
            }
        }
        Ok(Value::Na)
    }

    fn label_mut(
        &mut self,
        id: u32,
        function: &str,
        line: usize,
        column: usize,
        change: impl FnOnce(&mut ScriptLabel),
    ) -> Result<Value> {
        match self.objects.get_mut(&id) {
            Some(Object::Label(object)) => change(object),
            _ => {
                return Err(Diagnostic::new(
                    format!("{function}() received a label that no longer exists"),
                    line,
                    column,
                ));
            }
        }
        Ok(Value::Na)
    }

    fn box_mut(
        &mut self,
        id: u32,
        function: &str,
        line: usize,
        column: usize,
        change: impl FnOnce(&mut ScriptBox),
    ) -> Result<Value> {
        match self.objects.get_mut(&id) {
            Some(Object::Box(object)) => change(object),
            _ => {
                return Err(Diagnostic::new(
                    format!("{function}() received a box that no longer exists"),
                    line,
                    column,
                ));
            }
        }
        Ok(Value::Na)
    }

    fn delete_object(
        &mut self,
        args: &[Arg],
        function: &str,
        line: usize,
        column: usize,
        kind: HandleKind,
    ) -> Result<Value> {
        let id = self.first_handle(args, function, line, column, kind)?;
        if self.objects.remove(&id).is_none() {
            return Err(Diagnostic::new(
                format!("{function}() received an object that no longer exists"),
                line,
                column,
            ));
        }
        Ok(Value::Na)
    }

    fn first_handle(
        &mut self,
        args: &[Arg],
        function: &str,
        line: usize,
        column: usize,
        kind: HandleKind,
    ) -> Result<u32> {
        let value = self.object_arg(args, 0, kind.arg_name(), function, line, column)?;
        match (kind, value) {
            (HandleKind::Line, Value::Line(id))
            | (HandleKind::Label, Value::Label(id))
            | (HandleKind::Box, Value::Box(id)) => Ok(id),
            (_, Value::Na) => Err(Diagnostic::new(
                format!("{function}() needs a {} object", kind.arg_name()),
                line,
                column,
            )),
            (_, other) => Err(Diagnostic::new(
                format!(
                    "{function}() needs a {} object, found {}",
                    kind.arg_name(),
                    other.describe()
                ),
                line,
                column,
            )),
        }
    }

    fn object_arg(
        &mut self,
        args: &[Arg],
        index: usize,
        name: &str,
        function: &str,
        line: usize,
        column: usize,
    ) -> Result<Value> {
        let Some(expr) = arg(args, index, name) else {
            return Err(Diagnostic::new(
                format!("{function}() needs a {name} argument"),
                line,
                column,
            ));
        };
        self.eval(expr)
    }

    fn bar_arg(
        &mut self,
        args: &[Arg],
        index: usize,
        name: &str,
        function: &str,
        line: usize,
        column: usize,
    ) -> Result<f64> {
        let value = self.object_arg(args, index, name, function, line, column)?;
        let number = value.number().filter(|value| value.is_finite());
        let Some(number) = number else {
            return Err(Diagnostic::new(
                format!("{function}() needs a whole bar index for {name}"),
                line,
                column,
            ));
        };
        if number.fract().abs() > 1e-9 || !(0.0..=1_000_000.0).contains(&number) {
            return Err(Diagnostic::new(
                format!("{function}() needs a whole bar index for {name}"),
                line,
                column,
            ));
        }
        Ok(number)
    }

    fn price_arg(
        &mut self,
        args: &[Arg],
        index: usize,
        name: &str,
        function: &str,
        line: usize,
        column: usize,
    ) -> Result<f64> {
        let value = self.object_arg(args, index, name, function, line, column)?;
        match value.number().filter(|value| value.is_finite()) {
            Some(number) => Ok(number),
            None => Err(Diagnostic::new(
                format!("{function}() needs a price for {name}"),
                line,
                column,
            )),
        }
    }

    fn text_arg(
        &mut self,
        args: &[Arg],
        index: usize,
        name: &str,
        function: &str,
        line: usize,
        column: usize,
    ) -> Result<String> {
        match self.object_arg(args, index, name, function, line, column)? {
            Value::String(text) => Ok(text),
            Value::Na => Ok(String::new()),
            other => Err(Diagnostic::new(
                format!(
                    "{function}() needs a string for {name}, found {}",
                    other.describe()
                ),
                line,
                column,
            )),
        }
    }

    fn optional_color(
        &mut self,
        args: &[Arg],
        index: usize,
        name: &str,
        function: &str,
        line: usize,
        column: usize,
    ) -> Result<Option<u32>> {
        if arg(args, index, name).is_none() {
            return Ok(None);
        }
        self.color_arg(args, index, name, function, line, column)
    }

    fn color_arg(
        &mut self,
        args: &[Arg],
        index: usize,
        name: &str,
        function: &str,
        line: usize,
        column: usize,
    ) -> Result<Option<u32>> {
        match self.object_arg(args, index, name, function, line, column)? {
            Value::Color(color) => Ok(Some(color)),
            Value::Na => Ok(None),
            other => Err(Diagnostic::new(
                format!(
                    "{function}() needs a colour for {name}, found {}",
                    other.describe()
                ),
                line,
                column,
            )),
        }
    }

    fn optional_width(
        &mut self,
        args: &[Arg],
        index: usize,
        name: &str,
        function: &str,
        line: usize,
        column: usize,
    ) -> Result<Option<f64>> {
        if arg(args, index, name).is_none() {
            return Ok(None);
        }
        let value = self
            .object_arg(args, index, name, function, line, column)?
            .number();
        let Some(value) = value.filter(|value| (0.5..=4.0).contains(value)) else {
            return Err(Diagnostic::new(
                format!("{function}() width must be from 0.5 to 4.0"),
                line,
                column,
            ));
        };
        Ok(Some(value))
    }

    fn required_width(
        &mut self,
        args: &[Arg],
        index: usize,
        name: &str,
        function: &str,
        line: usize,
        column: usize,
    ) -> Result<f64> {
        if arg(args, index, name).is_none() {
            return Err(Diagnostic::new(
                format!("{function}() needs a {name} argument"),
                line,
                column,
            ));
        }
        Ok(self
            .optional_width(args, index, name, function, line, column)?
            .unwrap_or(1.0))
    }

    fn required_line_style(
        &mut self,
        args: &[Arg],
        index: usize,
        name: &str,
        function: &str,
        line: usize,
        column: usize,
    ) -> Result<HLineStyle> {
        let Some(expr) = arg(args, index, name) else {
            return Err(Diagnostic::new(
                format!("{function}() needs a {name} argument"),
                line,
                column,
            ));
        };
        crate::parser::plot_args::line_style_expr(expr, function, line, column)
    }

    fn optional_line_style(
        &mut self,
        args: &[Arg],
        index: usize,
        name: &str,
        function: &str,
        line: usize,
        column: usize,
    ) -> Result<HLineStyle> {
        let Some(expr) = arg(args, index, name) else {
            return Ok(HLineStyle::Solid);
        };
        crate::parser::plot_args::line_style_expr(expr, function, line, column)
    }

    fn required_label_style(
        &mut self,
        args: &[Arg],
        index: usize,
        name: &str,
        function: &str,
        line: usize,
        column: usize,
    ) -> Result<LabelStyle> {
        let Some(expr) = arg(args, index, name) else {
            return Err(Diagnostic::new(
                format!("{function}() needs a {name} argument"),
                line,
                column,
            ));
        };
        crate::parser::plot_args::label_style_expr(expr, function, line, column)
    }

    fn optional_label_style(
        &mut self,
        args: &[Arg],
        index: usize,
        name: &str,
        function: &str,
        line: usize,
        column: usize,
    ) -> Result<LabelStyle> {
        let Some(expr) = arg(args, index, name) else {
            return Ok(LabelStyle::None);
        };
        crate::parser::plot_args::label_style_expr(expr, function, line, column)
    }
}

#[derive(Clone, Copy)]
enum HandleKind {
    Line,
    Label,
    Box,
}

impl HandleKind {
    const fn arg_name(self) -> &'static str {
        match self {
            Self::Line => "line",
            Self::Label => "label",
            Self::Box => "box",
        }
    }
}

fn arg<'a>(args: &'a [Arg], index: usize, name: &str) -> Option<&'a Expr> {
    args.iter()
        .find(|arg| arg.name.as_deref() == Some(name))
        .map(|arg| &arg.value)
        .or_else(|| {
            args.iter()
                .filter(|arg| arg.name.is_none())
                .nth(index)
                .map(|arg| &arg.value)
        })
}

fn reject(
    args: &[Arg],
    allowed: &[&str],
    function: &str,
    line: usize,
    column: usize,
) -> Result<()> {
    for argument in args {
        if let Some(name) = &argument.name {
            if !allowed.contains(&name.as_str()) {
                return Err(Diagnostic::new(
                    format!("{function}() does not support the '{name}' argument"),
                    line,
                    column,
                ));
            }
        }
    }
    Ok(())
}

fn unknown(name: &str, supported: &str, line: usize, column: usize) -> Diagnostic {
    Diagnostic::new(
        format!("unknown function '{name}'; supported calls are {supported}"),
        line,
        column,
    )
}
