//! Factor engine unit tests.

use super::*;

fn peer(symbol: &str, pe: f64, margin: f64) -> PeerSnapshot {
    PeerSnapshot {
        symbol: symbol.to_string(),
        metrics: std::collections::BTreeMap::from([
            ("peTTM".to_string(), pe),
            ("netProfitMarginTTM".to_string(), margin),
        ]),
    }
}

fn market() -> MarketSnapshot {
    let mut market = MarketSnapshot::empty("AAPL");
    market.price = Some(100.0);
    market.metrics = std::collections::BTreeMap::from([
        ("peTTM".to_string(), 25.0),
        ("netProfitMarginTTM".to_string(), 20.0),
        ("13WeekPriceReturnDaily".to_string(), 10.0),
        ("52WeekHigh".to_string(), 120.0),
    ]);
    market.peers = vec![
        peer("A", 10.0, 5.0),
        peer("B", 15.0, 10.0),
        peer("C", 20.0, 15.0),
        peer("D", 30.0, 25.0),
        peer("E", 40.0, 30.0),
    ];
    market
}

#[test]
fn peer_standardization_uses_the_cross_section() {
    let pillars = compute_pillars(&market(), &[], 63);
    let valuation = pillars
        .iter()
        .find(|pillar| pillar.name == VALUATION)
        .unwrap();
    // Higher P/E is worse, so the most expensive peer maps positive before
    // orientation and negative afterwards.
    assert!(valuation.z.unwrap() < 1.5);
    assert_eq!(valuation.confidence, 0.2);
}

#[test]
fn missing_peers_fall_back_to_priors() {
    let mut market = MarketSnapshot::empty("AAPL");
    market.metrics.insert("peTTM".to_string(), 20.0);
    let pillars = compute_pillars(&market, &[], 63);
    let valuation = pillars
        .iter()
        .find(|pillar| pillar.name == VALUATION)
        .unwrap();
    let metric = &valuation.metrics[0];
    assert!(metric.z.abs() < 0.01);
}

#[test]
fn signals_build_the_event_and_moat_pillars() {
    let signals = vec![
        LlmSignal {
            pillar: LLM_EVENT.to_string(),
            score_raw: 1.5,
            confidence: 0.8,
            evidence: vec!["web:1".to_string()],
            ..LlmSignal::default()
        },
        LlmSignal {
            pillar: LLM_MOAT.to_string(),
            score_raw: -0.5,
            confidence: 0.5,
            ..LlmSignal::default()
        },
    ];
    let pillars = compute_pillars(&market(), &signals, 63);
    let event = pillars
        .iter()
        .find(|pillar| pillar.name == LLM_EVENT)
        .unwrap();
    let moat = pillars
        .iter()
        .find(|pillar| pillar.name == LLM_MOAT)
        .unwrap();
    assert!((event.z.unwrap() - 1.5).abs() < 0.001);
    assert!((moat.z.unwrap() + 0.5).abs() < 0.001);
    assert_eq!(event.evidence_ids, vec!["web:1"]);
}

#[test]
fn insider_balance_is_directional() {
    let mut market = market();
    market.insiders = Some(crate::InsiderBalance {
        buys: 7,
        sells: 1,
        ..crate::InsiderBalance::default()
    });
    let pillars = compute_pillars(&market, &[], 63);
    let structured = pillars
        .iter()
        .find(|pillar| pillar.name == STRUCTURED)
        .unwrap();
    assert!(structured.z.unwrap() > 0.0);
}

#[test]
fn distant_horizon_signals_are_downweighted() {
    let signals = vec![
        LlmSignal {
            pillar: LLM_EVENT.to_string(),
            score_raw: 3.0,
            confidence: 1.0,
            horizon_trading_days: Some(252),
            ..LlmSignal::default()
        },
        LlmSignal {
            pillar: LLM_EVENT.to_string(),
            score_raw: -3.0,
            confidence: 1.0,
            horizon_trading_days: Some(5),
            ..LlmSignal::default()
        },
    ];
    let short = compute_pillars(&market(), &signals, 5);
    let long = compute_pillars(&market(), &signals, 252);
    let short_event = short
        .iter()
        .find(|pillar| pillar.name == LLM_EVENT)
        .unwrap();
    let long_event = long.iter().find(|pillar| pillar.name == LLM_EVENT).unwrap();
    assert!(short_event.z.unwrap() < 0.0);
    assert!(long_event.z.unwrap() > 0.0);
}
