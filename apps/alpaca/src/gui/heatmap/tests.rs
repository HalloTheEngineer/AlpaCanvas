use super::*;
use alpa_domain::{Position, Symbol};
use rust_decimal::Decimal;
use std::str::FromStr;

fn decimal(value: &str) -> Decimal {
    Decimal::from_str(value).unwrap()
}

fn position(symbol: &str, qty: &str, value: &str, price: &str, previous: &str) -> Position {
    Position {
        asset_id: None,
        symbol: Symbol::new(symbol),
        exchange: None,
        asset_class: Some("us_equity".to_string()),
        qty: decimal(qty),
        qty_available: None,
        avg_entry_price: Some(decimal("100")),
        side: Some("long".to_string()),
        market_value: Some(decimal(value)),
        cost_basis: None,
        unrealized_pl: Some(decimal("10")),
        unrealized_plpc: Some(decimal("0.10")),
        current_price: Some(decimal(price)),
        lastday_price: Some(decimal(previous)),
        change_today: Some(decimal("0.02")),
    }
}

fn asset(symbol: &str, exchange: &str) -> Asset {
    Asset {
        symbol: symbol.to_string(),
        name: format!("{symbol} Inc."),
        asset_class: "us_equity".to_string(),
        exchange: exchange.to_string(),
        status: "active".to_string(),
        tradable: true,
        fractionable: true,
    }
}

#[test]
fn portfolio_tiles_use_market_value_and_day_move() {
    let position = position("AAPL", "10", "1000", "110", "100");
    let asset = asset("AAPL", "NASDAQ");
    let data = portfolio_tiles(&[position], &HashMap::new(), &[asset]);
    assert_eq!(data.tiles.len(), 1);
    let tile = &data.tiles[0];
    assert_eq!(tile.symbol, "AAPL");
    assert_eq!(tile.exchange, "NASDAQ");
    assert_eq!(tile.size, 1000.0);
    assert!((tile.change.unwrap() - 10.0).abs() < 1e-9);
    assert!((tile.pnl_pct.unwrap() - 10.0).abs() < 1e-9);
    assert_eq!(tile_chart_symbol(tile), "AAPL");
}

#[test]
fn portfolio_shorts_keep_the_instrument_move() {
    let mut position = position("TSLA", "-5", "-500", "100", "105");
    position.side = Some("short".to_string());
    let data = portfolio_tiles(&[position], &HashMap::new(), &[]);
    let tile = &data.tiles[0];
    assert_eq!(tile.size, 500.0);
    let change = tile.change.unwrap();
    assert!((change + 4.761_904_761_904_76).abs() < 1e-9, "{change}");
}

#[test]
fn portfolio_skips_zero_values() {
    let position = position("AAPL", "0", "0", "100", "100");
    let data = portfolio_tiles(&[position], &HashMap::new(), &[]);
    assert!(data.tiles.is_empty());
}

#[test]
fn portfolio_falls_back_to_quantity_times_price() {
    let mut position = position("XETR:SAP", "2", "0", "179", "180");
    position.market_value = None;
    let data = portfolio_tiles(&[position], &HashMap::new(), &[]);
    assert_eq!(data.tiles[0].size, 358.0);
    assert_eq!(tile_chart_symbol(&data.tiles[0]), "XETR:SAP");
}

#[test]
fn source_round_trips_through_ids() {
    let mut store = HeatmapStore::default();
    store.upsert("Tech", &["AAPL".to_string()]).unwrap();
    let portfolio = HeatmapSource::Portfolio;
    assert_eq!(
        HeatmapSource::parse(&portfolio.id(), &store),
        Some(portfolio)
    );
    let index = HeatmapSource::Index("us-spx");
    assert_eq!(HeatmapSource::parse(&index.id(), &store), Some(index));
    let custom = HeatmapSource::Custom("Tech".to_string());
    assert_eq!(HeatmapSource::parse(&custom.id(), &store), Some(custom));
    assert!(HeatmapSource::parse("index:nope", &store).is_none());
    assert!(HeatmapSource::parse("custom:Nope", &store).is_none());
}

#[test]
fn stored_scale_parses_only_dropdown_values() {
    assert_eq!(ColorScaleMode::parse(None), ColorScaleMode::Auto);
    assert_eq!(ColorScaleMode::parse(Some("auto")), ColorScaleMode::Auto);
    assert_eq!(ColorScaleMode::parse(Some("3")), ColorScaleMode::Fixed(3.0));
    assert_eq!(
        ColorScaleMode::parse(Some(" 10 ")),
        ColorScaleMode::Fixed(10.0)
    );
    assert_eq!(ColorScaleMode::parse(Some("4")), ColorScaleMode::Auto);
    assert_eq!(ColorScaleMode::parse(Some("-2")), ColorScaleMode::Auto);
}

#[test]
fn auto_scale_tracks_the_stored_metric() {
    let mut state = HeatmapState {
        metric: HeatmapMetric::YearToDate,
        scale_mode: ColorScaleMode::Auto,
        ..HeatmapState::default()
    };
    state.data = Some(HeatmapData {
        tiles: (1..=80)
            .map(|value| HeatmapTile {
                change_ytd: Some(f64::from(value)),
                ..HeatmapTile::default()
            })
            .collect(),
        total: 80,
        missing: Vec::new(),
    });
    refresh_scale(&mut state);
    assert_eq!(state.scale.centers(), [13.0, 38.0, 63.0]);

    state.scale_mode = ColorScaleMode::Fixed(3.0);
    refresh_scale(&mut state);
    assert_eq!(state.scale.centers(), [1.0, 2.0, 3.0]);
}

#[test]
fn metrics_fit_the_source() {
    let scan = HeatmapSource::Index("us-spx");
    assert_eq!(
        fit_metric(&scan, HeatmapMetric::Month),
        HeatmapMetric::Month
    );
    assert_eq!(
        fit_metric(&scan, HeatmapMetric::OpenPnl),
        HeatmapMetric::Day
    );
    let portfolio = HeatmapSource::Portfolio;
    assert_eq!(
        fit_metric(&portfolio, HeatmapMetric::OpenPnl),
        HeatmapMetric::OpenPnl
    );
    assert_eq!(
        fit_metric(&portfolio, HeatmapMetric::Week),
        HeatmapMetric::Day
    );
}
