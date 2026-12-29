//! Script drawing objects: lines, labels, and boxes on price overlays and in
//! separate panes.

use crate::gui::theme;
use alpa_indicators::{HLineStyle, LabelStyle, ScriptObjects};
use alpa_theme::Token;
use gtk4::cairo;

use super::{Align, Canvas, Painter, SeriesView};

/// Every anchor a script object uses, for pane auto-scaling.
pub(super) fn object_points(objects: &ScriptObjects) -> impl Iterator<Item = (f64, f64)> + '_ {
    let lines = objects.lines.iter().flat_map(|line| [line.start, line.end]);
    let boxes = objects
        .boxes
        .iter()
        .flat_map(|box_object| [box_object.start, box_object.end]);
    let labels = objects.labels.iter().map(|label| label.point);
    lines.chain(boxes).chain(labels)
}

/// Draw script lines, boxes, and labels. Boxes sit behind lines, and labels
/// sit on top, like TradingView's drawing z-order.
pub(super) fn draw_objects(
    canvas: Canvas<'_>,
    view: SeriesView<'_>,
    objects: &ScriptObjects,
    map: impl Fn(f64) -> f64,
    base: (f64, f64, f64),
) {
    if objects.is_empty() {
        return;
    }
    let cr = canvas.cr;
    for box_object in &objects.boxes {
        let left = view.xf(box_object.start.0.min(box_object.end.0));
        let right = view.xf(box_object.start.0.max(box_object.end.0));
        let top = map(box_object.start.1.max(box_object.end.1));
        let bottom = map(box_object.start.1.min(box_object.end.1));
        if let Some(fill) = box_object.fill_color {
            let ((red, green, blue), alpha) = rgba(fill);
            cr.set_source_rgba(red, green, blue, alpha);
            cr.rectangle(left, top, (right - left).max(1.0), (bottom - top).max(1.0));
            let _ = cr.fill();
        }
        let (red, green, blue) = box_object.border_color.map(rgba_rgb).unwrap_or(base);
        set_object_dash(cr, box_object.border_style);
        cr.set_source_rgba(red, green, blue, 1.0);
        cr.set_line_width(box_object.border_width.clamp(0.5, 4.0));
        cr.rectangle(left, top, (right - left).max(1.0), (bottom - top).max(1.0));
        let _ = cr.stroke();
        cr.set_dash(&[], 0.0);
    }
    for line in &objects.lines {
        let (red, green, blue) = line.color.map(rgba_rgb).unwrap_or(base);
        set_object_dash(cr, line.style);
        cr.set_source_rgba(red, green, blue, 1.0);
        cr.set_line_width(line.width.clamp(0.5, 4.0));
        cr.move_to(view.xf(line.start.0), map(line.start.1));
        cr.line_to(view.xf(line.end.0), map(line.end.1));
        let _ = cr.stroke();
        cr.set_dash(&[], 0.0);
    }
    for label in &objects.labels {
        draw_object_label(canvas.painter, cr, view, label, map(label.point.1), base);
    }
}

fn draw_object_label(
    painter: &Painter,
    cr: &cairo::Context,
    view: SeriesView<'_>,
    label: &alpa_indicators::ScriptLabel,
    y: f64,
    base: (f64, f64, f64),
) {
    let x = view.xf(label.point.0);
    let (red, green, blue) = label.color.map(rgba_rgb).unwrap_or(base);
    let text_color = label
        .text_color
        .map(rgba_rgb)
        .unwrap_or_else(|| theme::rgb(Token::Bg));
    if label.style == LabelStyle::None {
        painter.text(cr, x, y, &label.text, (red, green, blue), 10, Align::Left);
        return;
    }
    let (text_width, text_height) = painter.measure(&label.text, 10);
    let width = f64::from(text_width) + 12.0;
    let height = f64::from(text_height) + 8.0;
    let (left, top) = match label.style {
        LabelStyle::LabelUp => (x - width / 2.0, y - height - 4.0),
        LabelStyle::LabelDown => (x - width / 2.0, y + 4.0),
        LabelStyle::LabelLeft => (x - width - 4.0, y - height / 2.0),
        LabelStyle::LabelRight => (x + 4.0, y - height / 2.0),
        LabelStyle::LabelCenter => (x - width / 2.0, y - height / 2.0),
        LabelStyle::None => unreachable!(),
    };
    rounded_rect(cr, left, top, width, height, 3.0);
    cr.set_source_rgba(red, green, blue, 0.92);
    let _ = cr.fill();
    painter.text(
        cr,
        left + 6.0,
        top + height / 2.0,
        &label.text,
        text_color,
        10,
        Align::Left,
    );
}

fn rounded_rect(cr: &cairo::Context, x: f64, y: f64, width: f64, height: f64, radius: f64) {
    let radius = radius.min(width / 2.0).min(height / 2.0);
    cr.new_sub_path();
    cr.arc(
        x + width - radius,
        y + radius,
        radius,
        -std::f64::consts::FRAC_PI_2,
        0.0,
    );
    cr.arc(
        x + width - radius,
        y + height - radius,
        radius,
        0.0,
        std::f64::consts::FRAC_PI_2,
    );
    cr.arc(
        x + radius,
        y + height - radius,
        radius,
        std::f64::consts::FRAC_PI_2,
        std::f64::consts::PI,
    );
    cr.arc(
        x + radius,
        y + radius,
        radius,
        std::f64::consts::PI,
        3.0 * std::f64::consts::FRAC_PI_2,
    );
    cr.close_path();
}

fn set_object_dash(cr: &cairo::Context, style: HLineStyle) {
    match style {
        HLineStyle::Solid => cr.set_dash(&[], 0.0),
        HLineStyle::Dashed => cr.set_dash(&[5.0, 4.0], 0.0),
        HLineStyle::Dotted => cr.set_dash(&[1.0, 3.0], 0.0),
    }
}

fn rgba(value: u32) -> ((f64, f64, f64), f64) {
    let (red, green, blue) = rgba_rgb(value);
    let alpha = f64::from(value & 0xff) / 255.0;
    ((red, green, blue), alpha)
}

fn rgba_rgb(value: u32) -> (f64, f64, f64) {
    (
        f64::from((value >> 24) & 0xff) / 255.0,
        f64::from((value >> 16) & 0xff) / 255.0,
        f64::from((value >> 8) & 0xff) / 255.0,
    )
}
