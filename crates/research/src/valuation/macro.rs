//! Macro snapshot and discount-rate policy for fair value.

use alpa_fred::MacroData;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MacroRegime {
    #[default]
    Neutral,
    RiskOff,
    HighRates,
    Disinflation,
}

impl MacroRegime {
    pub fn label(self) -> &'static str {
        match self {
            Self::Neutral => "Neutral",
            Self::RiskOff => "Risk-off",
            Self::HighRates => "High rates",
            Self::Disinflation => "Disinflation",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MacroSnapshot {
    pub as_of: Option<DateTime<Utc>>,
    pub risk_free: Option<f64>,
    pub equity_risk_premium: f64,
    pub breakeven_inflation: Option<f64>,
    pub credit_spread: Option<f64>,
    pub cpi_yoy: Option<f64>,
    pub gdp_growth: Option<f64>,
    pub unemployment: Option<f64>,
    pub vix: Option<f64>,
    pub regime: MacroRegime,
    /// The newest observation date every input that was found agrees on, so a
    /// report can say how current the inputs are instead of implying today.
    #[serde(default)]
    pub inputs_through: Option<chrono::NaiveDate>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

impl MacroSnapshot {
    pub fn from_fred(data: &MacroData) -> Self {
        let risk_free = data.risk_free;
        let credit_spread = data.credit_spread;
        let vix = data.vix;
        let erp = (0.050
            + (credit_spread.unwrap_or(0.015) - 0.015).max(0.0) * 0.50
            + (vix.unwrap_or(18.0) - 18.0).max(0.0) * 0.001)
            .clamp(0.035, 0.075);
        let regime = if credit_spread.is_some_and(|spread| spread > 0.025)
            || vix.is_some_and(|value| value > 28.0)
        {
            MacroRegime::RiskOff
        } else if risk_free.is_some_and(|rate| rate > 0.045)
            && data.breakeven_inflation.is_some_and(|rate| rate > 0.025)
        {
            MacroRegime::HighRates
        } else if data.cpi_yoy.is_some_and(|rate| rate < 0.025) {
            MacroRegime::Disinflation
        } else {
            MacroRegime::Neutral
        };
        let mut warnings = data.warnings.clone();
        if risk_free.is_none() {
            warnings.push("10-year Treasury is unavailable; WACC uses a 4% fallback".to_string());
        }
        // The oldest of the newest dates: the date all present inputs cover.
        let inputs_through = data.latest.values().min().copied();
        Self {
            as_of: data.as_of,
            inputs_through,
            risk_free,
            equity_risk_premium: erp,
            breakeven_inflation: data.breakeven_inflation,
            credit_spread,
            cpi_yoy: data.cpi_yoy,
            gdp_growth: data.gdp_growth,
            unemployment: data.unemployment,
            vix,
            regime,
            warnings,
        }
    }

    pub fn risk_free_or_default(&self) -> f64 {
        self.risk_free.unwrap_or(0.04)
    }

    /// Nominal growth: breakeven inflation plus real GDP growth, clamped to a
    /// 1.5%–4.5% band. The valuation layer still requires a 2-point spread to
    /// WACC.
    pub fn terminal_growth(&self) -> f64 {
        let inflation = self
            .breakeven_inflation
            .or(self.cpi_yoy)
            .unwrap_or(0.025)
            .clamp(0.0, 0.04);
        let real = self.gdp_growth.unwrap_or(0.02).clamp(0.0, 0.03);
        (inflation + real).clamp(0.015, 0.045)
    }

    pub fn scenario_probabilities(&self) -> (f64, f64, f64) {
        let mut bear: f64 = 0.25;
        match self.regime {
            MacroRegime::RiskOff => bear += 0.08,
            MacroRegime::HighRates => bear += 0.04,
            MacroRegime::Disinflation => bear -= 0.03,
            MacroRegime::Neutral => {}
        }
        let bear: f64 = bear.clamp(0.15, 0.40);
        let bull: f64 = (0.25 + (0.25 - bear) * 0.5).clamp(0.15, 0.35);
        (bear, 1.0 - bear - bull, bull)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macro_inputs_report_the_oldest_newest_observation() {
        let day = |month: u32, day: u32| chrono::NaiveDate::from_ymd_opt(2026, month, day).unwrap();
        let mut data = MacroData {
            risk_free: Some(0.042),
            ..MacroData::default()
        };
        data.latest.insert("DGS10".to_string(), day(12, 24));
        data.latest.insert("CPIAUCSL".to_string(), day(11, 1));
        let snapshot = MacroSnapshot::from_fred(&data);
        // The date every present input covers, not today's run time.
        assert_eq!(snapshot.inputs_through, Some(day(11, 1)));
        assert_eq!(
            MacroSnapshot::from_fred(&MacroData::default()).inputs_through,
            None
        );
    }

    #[test]
    fn high_rates_and_spreads_change_the_regime_and_probabilities() {
        let mut data = MacroData {
            risk_free: Some(0.05),
            breakeven_inflation: Some(0.03),
            ..MacroData::default()
        };
        let macro_snapshot = MacroSnapshot::from_fred(&data);
        assert_eq!(macro_snapshot.regime, MacroRegime::HighRates);
        let (bear, base, bull) = macro_snapshot.scenario_probabilities();
        assert!((bear + base + bull - 1.0).abs() < 1e-9);
        assert!(bear > bull);

        data.credit_spread = Some(0.04);
        let macro_snapshot = MacroSnapshot::from_fred(&data);
        assert_eq!(macro_snapshot.regime, MacroRegime::RiskOff);
    }

    #[test]
    fn terminal_growth_adds_real_growth_and_stays_in_band() {
        let mut data = MacroData {
            breakeven_inflation: Some(0.025),
            gdp_growth: Some(0.02),
            ..MacroData::default()
        };
        let macro_snapshot = MacroSnapshot::from_fred(&data);
        assert!((macro_snapshot.terminal_growth() - 0.045).abs() < 1e-9);

        data.breakeven_inflation = Some(0.0);
        data.gdp_growth = Some(0.0);
        let macro_snapshot = MacroSnapshot::from_fred(&data);
        assert!((macro_snapshot.terminal_growth() - 0.015).abs() < 1e-9);
    }

    #[test]
    fn missing_macro_uses_a_warned_fallback() {
        let macro_snapshot = MacroSnapshot::from_fred(&MacroData::default());
        assert_eq!(macro_snapshot.risk_free_or_default(), 0.04);
        assert!(macro_snapshot
            .warnings
            .iter()
            .any(|warning| warning.contains("fallback")));
    }
}
