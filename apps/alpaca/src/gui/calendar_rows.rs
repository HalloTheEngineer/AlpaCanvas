//! Provider-neutral rows for the Calendar tab's U.S. tables.
//!
//! The tables show earnings windows, split ratios, and cash amounts. Which
//! provider answered is a fact about the row, so each one carries its source
//! and the listing it belongs to, when the provider names one.

use alpa_webull::Instrument;
use chrono::{DateTime, Datelike, NaiveDate, Utc};

/// A day as a reader needs it: the weekday and date, with the year whenever it
/// is not the year in view. Without the year, "Mon 08 Nov" reads as this
/// month's — or last November's — when it is eleven months away.
pub(crate) fn day_label(date: NaiveDate) -> String {
    let today = alpa_chart::et_date(Utc::now());
    if date.year() == today.year() {
        date.format("%a %d %b").to_string()
    } else {
        date.format("%a %d %b %Y").to_string()
    }
}

/// One scheduled report.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct UsRow {
    pub symbol: String,
    pub name: String,
    pub exchange: String,
    /// The provider's listing id, when it names one.
    pub listing: Option<u64>,
    pub release_date: NaiveDate,
    /// The end of the provider's window, when it gave a range instead of a day.
    pub release_end: Option<NaiveDate>,
    pub quarter: String,
    pub eps_estimate: Option<f64>,
    pub source: &'static str,
}

impl UsRow {
    pub(crate) fn instrument(&self) -> Option<Instrument> {
        let listing = self.listing?;
        Some(Instrument {
            ticker_id: listing,
            symbol: self.symbol.replace(' ', "."),
            name: self.name.clone(),
            exchange: self.exchange.clone(),
            region: "US".to_string(),
            currency: "USD".to_string(),
            security_type: None,
        })
    }

    /// True when the provider gave a window rather than one day, so the date is
    /// an estimate and not a confirmed report date.
    pub(crate) fn tentative(&self) -> bool {
        self.release_end.is_some()
    }

    /// The quarter, labelled the way the watchlist labels it.
    pub(crate) fn label(&self) -> String {
        self.quarter.clone()
    }

    /// The date as a viewer reads it: one day, or the provider's window. A
    /// window is shown as an estimate, never as one confirmed day.
    pub(crate) fn date_label(&self) -> String {
        match self.release_end {
            Some(end) if end != self.release_date => format!(
                "~{} – {}",
                self.release_date.format("%d %b"),
                day_label(end)
            ),
            _ => day_label(self.release_date),
        }
    }

    pub(crate) fn from_webull(event: &alpa_webull::CalendarEvent) -> Self {
        Self {
            symbol: event.symbol.clone(),
            name: event.name.clone(),
            exchange: event.exchange.clone(),
            listing: Some(event.ticker_id),
            release_date: event.event.release_date,
            release_end: event
                .report_end
                .filter(|end| *end != event.event.release_date),
            quarter: format!(
                "FY{} Q{}",
                event.event.fiscal_year, event.event.fiscal_quarter
            ),
            eps_estimate: event.event.estimated_eps,
            source: "Webull guest calendar",
        }
    }
}

/// A whole U.S. earnings window and how much of it the provider answered.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct UsWindow {
    pub rows: Vec<UsRow>,
    pub fetched_at: DateTime<Utc>,
    pub pages: usize,
    pub complete: bool,
    /// Why the window is short, when it is.
    pub stop: Option<String>,
    pub skipped: usize,
    pub source: &'static str,
}

impl UsWindow {
    pub(crate) fn from_webull(window: alpa_webull::CalendarWindow) -> Self {
        let complete = window.complete();
        Self {
            rows: window.events.iter().map(UsRow::from_webull).collect(),
            fetched_at: window.fetched_at,
            pages: window.pages,
            complete,
            stop: (!complete).then(|| window.stopped.label()),
            skipped: window.skipped,
            source: "Webull guest calendar",
        }
    }
}

/// One announced split.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SplitRow {
    pub symbol: String,
    pub name: String,
    pub exchange: String,
    pub listing: Option<u64>,
    pub effective_date: NaiveDate,
    pub ratio_new: Option<f64>,
    pub ratio_old: Option<f64>,
    /// The provider's own wording, such as `1 for 100`.
    pub plan: Option<String>,
    pub source: &'static str,
}

impl SplitRow {
    pub(crate) fn instrument(&self) -> Option<Instrument> {
        let listing = self.listing?;
        Some(Instrument {
            ticker_id: listing,
            symbol: self.symbol.replace(' ', "."),
            name: self.name.clone(),
            exchange: self.exchange.clone(),
            region: "US".to_string(),
            currency: "USD".to_string(),
            security_type: None,
        })
    }

    /// How a holder reads it: the ratio, and the direction the provider named.
    /// `1:100` alone does not say which side of a reverse split it is.
    pub(crate) fn ratio_label(&self) -> String {
        let plan = self
            .plan
            .as_deref()
            .map(str::trim)
            .filter(|plan| !plan.is_empty());
        match (self.ratio_new, self.ratio_old) {
            (Some(new), Some(old)) if old != 0.0 => match plan {
                // Alpaca names the direction; a phrase such as "1 for 100"
                // already says both, so it is not repeated beside the ratio.
                Some(plan) if plan.to_ascii_lowercase().contains("split") => {
                    format!("{new}:{old} · {plan}")
                }
                Some(plan) => plan.to_string(),
                None => format!("{new}:{old}"),
            },
            // The provider's own wording is better than nothing when it gave no
            // rates, but it must not stand in for a ratio it did give.
            _ => plan.map_or_else(|| "ratio n/a".to_string(), str::to_string),
        }
    }

    pub(crate) fn from_webull(event: &alpa_webull::SplitEvent) -> Self {
        Self {
            symbol: event.symbol.clone(),
            name: event.name.clone(),
            exchange: event.exchange.clone(),
            listing: Some(event.ticker_id),
            effective_date: event.effective_date,
            ratio_new: event.ratio_new,
            ratio_old: event.ratio_old,
            plan: event.plan.clone(),
            source: "Webull guest calendar",
        }
    }

    /// A split Alpaca declared. Its type carries the direction: a reverse split
    /// has a larger old rate.
    pub(crate) fn from_alpaca(action: &alpa_client::CorporateAction) -> Self {
        let plan = match action.action_type.as_str() {
            "forward_split" => Some("forward split".to_string()),
            "reverse_split" => Some("reverse split".to_string()),
            "unit_split" => Some("unit split".to_string()),
            _ => None,
        };
        Self {
            symbol: action.symbol.clone(),
            name: String::new(),
            exchange: String::new(),
            listing: None,
            effective_date: action.ex_date,
            ratio_new: action.new_rate,
            ratio_old: action.old_rate,
            plan,
            source: "Alpaca corporate actions",
        }
    }
}

/// A whole split window.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SplitRows {
    pub rows: Vec<SplitRow>,
    pub fetched_at: DateTime<Utc>,
    pub pages: usize,
    pub complete: bool,
    pub stop: Option<String>,
    pub skipped: usize,
}

impl SplitRows {
    pub(crate) fn from_webull(window: alpa_webull::SplitWindow) -> Self {
        let complete = window.complete();
        Self {
            rows: window.splits.iter().map(SplitRow::from_webull).collect(),
            fetched_at: window.fetched_at,
            pages: window.pages,
            complete,
            stop: (!complete).then(|| window.stopped.label()),
            skipped: window.skipped,
        }
    }
}

/// One cash distribution.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DividendRow {
    pub symbol: String,
    pub name: String,
    pub exchange: String,
    pub listing: Option<u64>,
    /// The provider's own id for this distribution, so two distributions for
    /// one listing stay distinct.
    pub id: String,
    pub ex_date: NaiveDate,
    pub pay_date: Option<NaiveDate>,
    pub amount: Option<f64>,
    pub currency: Option<String>,
    pub source: &'static str,
}

impl DividendRow {
    pub(crate) fn instrument(&self) -> Option<Instrument> {
        let listing = self.listing?;
        Some(Instrument {
            ticker_id: listing,
            symbol: self.symbol.replace(' ', "."),
            name: self.name.clone(),
            exchange: self.exchange.clone(),
            region: "US".to_string(),
            currency: self.currency.clone().unwrap_or_else(|| "USD".to_string()),
            security_type: None,
        })
    }

    /// The cash amount as declared, with the currency it is paid in.
    pub(crate) fn amount_label(&self) -> String {
        let Some(amount) = self.amount else {
            return "amount n/a".to_string();
        };
        match self.currency.as_deref() {
            Some(currency) => format!("{amount} {currency}"),
            None => format!("{amount}"),
        }
    }

    /// When the cash is paid, if the provider said so.
    pub(crate) fn pay_label(&self) -> String {
        self.pay_date.map_or_else(|| "—".to_string(), day_label)
    }

    pub(crate) fn from_webull(event: &alpa_webull::DividendEvent) -> Self {
        Self {
            symbol: event.symbol.clone(),
            name: event.name.clone(),
            exchange: event.exchange.clone(),
            listing: Some(event.ticker_id),
            id: event.id.clone(),
            ex_date: event.ex_date,
            pay_date: event.pay_date,
            amount: event.amount,
            currency: event.currency.clone(),
            source: "Webull guest calendar",
        }
    }
}

/// One exchange-local ex-date.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DividendRows {
    pub rows: Vec<DividendRow>,
    pub date: NaiveDate,
    pub fetched_at: DateTime<Utc>,
    pub pages: usize,
    pub complete: bool,
    pub stop: Option<String>,
    pub skipped: usize,
}

impl DividendRows {
    pub(crate) fn from_webull(window: alpa_webull::DividendWindow) -> Self {
        let complete = window.complete();
        Self {
            rows: window
                .dividends
                .iter()
                .map(DividendRow::from_webull)
                .collect(),
            date: window.date,
            fetched_at: window.fetched_at,
            pages: window.pages,
            complete,
            stop: (!complete).then(|| window.stopped.label()),
            skipped: window.skipped,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_in_another_year_names_the_year() {
        let today = alpa_chart::et_date(Utc::now());
        let this_year = NaiveDate::from_ymd_opt(today.year(), 11, 8).unwrap();
        let next_year = NaiveDate::from_ymd_opt(today.year() + 1, 11, 8).unwrap();
        if this_year >= today {
            assert!(!day_label(this_year).contains(&(today.year().to_string())));
        }
        // A November a year out must not read as this November.
        assert!(day_label(next_year).ends_with(&(today.year() + 1).to_string()));
    }

    #[test]
    fn a_window_is_labelled_as_an_estimate() {
        let row = UsRow {
            symbol: "AAPL".to_string(),
            name: String::new(),
            exchange: "NASDAQ".to_string(),
            listing: None,
            release_date: NaiveDate::from_ymd_opt(2027, 1, 27).unwrap(),
            release_end: Some(NaiveDate::from_ymd_opt(2027, 1, 29).unwrap()),
            quarter: "FY2027 Q1".to_string(),
            eps_estimate: None,
            source: "Finnhub earnings calendar",
        };
        assert!(row.date_label().starts_with('~'));
        assert_eq!(row.label(), "FY2027 Q1");
        assert!(row.instrument().is_none());
    }

    #[test]
    fn a_reverse_split_keeps_its_direction() {
        let action = alpa_client::CorporateAction {
            id: "s".to_string(),
            symbol: "ADBT".to_string(),
            kind: alpa_client::ActionKind::Split,
            action_type: "reverse_split".to_string(),
            process_date: NaiveDate::from_ymd_opt(2026, 12, 28).unwrap(),
            ex_date: NaiveDate::from_ymd_opt(2026, 12, 28).unwrap(),
            pay_date: None,
            rate: None,
            new_rate: Some(1.0),
            old_rate: Some(100.0),
        };
        let row = SplitRow::from_alpaca(&action);
        assert_eq!(row.ratio_label(), "1:100 · reverse split");
        assert_eq!(row.ratio_new, Some(1.0));
        assert_eq!(row.source, "Alpaca corporate actions");
        assert!(row.instrument().is_none());
    }

    #[test]
    fn a_missing_amount_reads_as_missing() {
        let row = DividendRow {
            symbol: "MU".to_string(),
            name: String::new(),
            exchange: String::new(),
            listing: None,
            id: "d".to_string(),
            ex_date: NaiveDate::from_ymd_opt(2026, 12, 28).unwrap(),
            pay_date: None,
            amount: None,
            currency: Some("USD".to_string()),
            source: "Alpaca corporate actions",
        };
        assert_eq!(row.amount_label(), "amount n/a");
        assert_eq!(row.pay_label(), "—");
    }
}
