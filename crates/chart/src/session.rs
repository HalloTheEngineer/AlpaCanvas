//! US equity market-session classification and chart bands.

use alpa_domain::{Bar, Timeframe};
use chrono::{DateTime, Datelike, Timelike, Utc};
use chrono_tz::America::New_York;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarketSession {
    Closed,
    PreMarket,
    Regular,
    AfterHours,
}

impl MarketSession {
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Closed => "CLOSED",
            Self::PreMarket => "PRE",
            Self::Regular => "OPEN",
            Self::AfterHours => "POST",
        }
    }

    pub const fn is_extended(self) -> bool {
        matches!(self, Self::PreMarket | Self::AfterHours)
    }

    pub const fn is_tradeable(self) -> bool {
        matches!(self, Self::PreMarket | Self::Regular | Self::AfterHours)
    }
}

#[derive(Debug, Clone)]
pub struct SessionBand {
    pub session: MarketSession,
    pub start_index: usize,
    pub end_index: usize,
    pub rect: Rect,
}

#[derive(Debug, Clone)]
pub struct SessionMarker {
    pub x: f64,
    pub label: String,
}

use crate::Rect;

/// True for timeframes where intraday sessions are meaningful.
pub const fn is_intraday(timeframe: Timeframe) -> bool {
    matches!(
        timeframe,
        Timeframe::Min1
            | Timeframe::Min5
            | Timeframe::Min15
            | Timeframe::Min30
            | Timeframe::Hour1
            | Timeframe::Hour4
    )
}

pub fn session_at(time: DateTime<Utc>) -> MarketSession {
    let et = time.with_timezone(&New_York);
    if matches!(et.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun) {
        return MarketSession::Closed;
    }
    let minutes = et.hour() as i32 * 60 + et.minute() as i32;
    match minutes {
        240..=569 => MarketSession::PreMarket,
        570..=959 => MarketSession::Regular,
        960..=1199 => MarketSession::AfterHours,
        _ => MarketSession::Closed,
    }
}

pub fn session_date(time: DateTime<Utc>) -> chrono::NaiveDate {
    time.with_timezone(&New_York).date_naive()
}

pub fn sessions_for(bars: &[Bar]) -> Vec<MarketSession> {
    bars.iter().map(|bar| session_at(bar.time)).collect()
}

pub fn bands_for(
    bars: &[Bar],
    plot_x: f64,
    slot: f64,
    top: f64,
    bottom: f64,
) -> (Vec<SessionBand>, Vec<SessionMarker>) {
    let mut bands = Vec::new();
    let mut markers = Vec::new();
    let mut current: Option<(MarketSession, chrono::NaiveDate, usize)> = None;
    for (index, bar) in bars.iter().enumerate() {
        let session = session_at(bar.time);
        let date = session_date(bar.time);
        if session == MarketSession::Closed {
            if let Some((session, _, start)) = current.take() {
                bands.push(SessionBand {
                    session,
                    start_index: start,
                    end_index: index.saturating_sub(1),
                    rect: band_rect(plot_x, slot, start, index, top, bottom),
                });
            }
            continue;
        }
        match current {
            Some((session_now, date_now, start)) if session_now == session && date_now == date => {
                let _ = start;
            }
            Some((session_now, date_now, start)) => {
                bands.push(SessionBand {
                    session: session_now,
                    start_index: start,
                    end_index: index.saturating_sub(1),
                    rect: band_rect(plot_x, slot, start, index, top, bottom),
                });
                let new_day = date != date_now;
                markers.push(SessionMarker {
                    x: plot_x + index as f64 * slot,
                    label: if new_day {
                        date.format("%b %d").to_string()
                    } else {
                        session.short_label().to_string()
                    },
                });
                current = Some((session, date, index));
            }
            None => {
                markers.push(SessionMarker {
                    x: plot_x + index as f64 * slot,
                    label: date.format("%b %d").to_string(),
                });
                current = Some((session, date, index));
            }
        }
    }
    if let Some((session, _, start)) = current {
        bands.push(SessionBand {
            session,
            start_index: start,
            end_index: bars.len().saturating_sub(1),
            rect: band_rect(plot_x, slot, start, bars.len(), top, bottom),
        });
    }
    (bands, markers)
}

fn band_rect(plot_x: f64, slot: f64, start: usize, end: usize, top: f64, bottom: f64) -> Rect {
    Rect {
        x: plot_x + start as f64 * slot,
        y: top,
        w: ((end - start) as f64 * slot).max(1.0),
        h: (bottom - top).max(1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(hour: u32, minute: u32) -> DateTime<Utc> {
        New_York
            .with_ymd_and_hms(2026, 12, 1, hour, minute, 0)
            .single()
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn classifies_new_york_sessions() {
        assert_eq!(session_at(at(3, 59)), MarketSession::Closed);
        assert_eq!(session_at(at(4, 0)), MarketSession::PreMarket);
        assert_eq!(session_at(at(9, 29)), MarketSession::PreMarket);
        assert_eq!(session_at(at(9, 30)), MarketSession::Regular);
        assert_eq!(session_at(at(15, 59)), MarketSession::Regular);
        assert_eq!(session_at(at(16, 0)), MarketSession::AfterHours);
        assert_eq!(session_at(at(19, 59)), MarketSession::AfterHours);
        assert_eq!(session_at(at(20, 0)), MarketSession::Closed);
    }

    #[test]
    fn weekends_are_closed() {
        let saturday = New_York
            .with_ymd_and_hms(2026, 12, 5, 10, 0, 0)
            .single()
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(session_at(saturday), MarketSession::Closed);
    }

    #[test]
    fn dst_boundaries_use_eastern_local_time() {
        let winter = New_York
            .with_ymd_and_hms(2026, 1, 5, 9, 30, 0)
            .single()
            .unwrap()
            .with_timezone(&Utc);
        let summer = New_York
            .with_ymd_and_hms(2026, 7, 6, 9, 30, 0)
            .single()
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(session_at(winter), MarketSession::Regular);
        assert_eq!(session_at(summer), MarketSession::Regular);
    }
}
