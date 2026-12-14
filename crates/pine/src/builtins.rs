//! Small numeric helpers shared by the evaluator.

use rust_decimal::prelude::ToPrimitive;

pub(crate) fn decimal(value: rust_decimal::Decimal) -> Option<f64> {
    value.to_f64().filter(|value| value.is_finite())
}

pub(crate) fn finite(value: Option<f64>) -> Option<f64> {
    value.filter(|value| value.is_finite())
}
