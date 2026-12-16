//! Stock heatmap data from TradingView's public scanner.
//!
//! Index maps use the scanner's `symbolset` selector, which returns the
//! constituents of a TradingView index symbol. Custom maps use explicit
//! exchange-qualified tickers; plain tickers are resolved in one extra
//! request, preferring US major exchanges.
//!
//! The scanner is unofficial: index symbol sets and columns can change
//! without notice. The curated table below was verified against the live
//! endpoint and is intentionally small enough to review quickly.

use crate::error::Result;
use alpa_domain::{HeatmapData, HeatmapTile};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};

/// Global scanner endpoint. Index constituents are not limited to America.
pub const HEATMAP_URL: &str = "https://scanner.tradingview.com/global/scan";
/// Most rows one index request asks for. The largest curated index reports
/// about 3,400 members.
pub const INDEX_LIMIT: usize = 4_000;
/// Symbols per custom-map request. The scanner rejects very long ticker lists.
pub const TICKERS_CHUNK: usize = 100;
const MAX_HEATMAP_BYTES: usize = 4 * 1024 * 1024;
const US_EXCHANGES: [&str; 6] = ["NASDAQ", "NYSE", "AMEX", "ARCA", "BATS", "CBOE"];

/// Scanner columns, in response order.
const COLUMNS: [&str; 10] = [
    "name",
    "description",
    "close",
    "change",
    "market_cap_basic",
    "sector",
    "exchange",
    "Perf.W",
    "Perf.1M",
    "Perf.YTD",
];

/// A region in the heatmap sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeatmapRegion {
    UnitedStates,
    Americas,
    Europe,
    AsiaPacific,
    MiddleEastAfrica,
}

impl HeatmapRegion {
    pub const ALL: [Self; 5] = [
        Self::UnitedStates,
        Self::Americas,
        Self::Europe,
        Self::AsiaPacific,
        Self::MiddleEastAfrica,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::UnitedStates => "United States",
            Self::Americas => "Americas",
            Self::Europe => "Europe",
            Self::AsiaPacific => "Asia-Pacific",
            Self::MiddleEastAfrica => "Middle East & Africa",
        }
    }
}

/// A curated index the heatmap can load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeatmapIndex {
    pub id: &'static str,
    pub label: &'static str,
    pub region: HeatmapRegion,
    /// TradingView scanner symbol-set selector, for example `SYML:SP;SPX`.
    pub symbolset: &'static str,
}

/// Curated indices, grouped by region. Counts in the UI come from the live
/// response, not this table.
pub const INDICES: [HeatmapIndex; 61] = [
    HeatmapIndex {
        id: "us-spx",
        label: "S&P 500",
        region: HeatmapRegion::UnitedStates,
        symbolset: "SYML:SP;SPX",
    },
    HeatmapIndex {
        id: "us-ndx",
        label: "NASDAQ 100",
        region: HeatmapRegion::UnitedStates,
        symbolset: "SYML:NASDAQ;NDX",
    },
    HeatmapIndex {
        id: "us-ixic",
        label: "NASDAQ Composite",
        region: HeatmapRegion::UnitedStates,
        symbolset: "SYML:NASDAQ;IXIC",
    },
    HeatmapIndex {
        id: "us-dji",
        label: "Dow Jones 30",
        region: HeatmapRegion::UnitedStates,
        symbolset: "SYML:DJ;DJI",
    },
    HeatmapIndex {
        id: "us-rut",
        label: "Russell 2000",
        region: HeatmapRegion::UnitedStates,
        symbolset: "SYML:TVC;RUT",
    },
    HeatmapIndex {
        id: "us-rui",
        label: "Russell 1000",
        region: HeatmapRegion::UnitedStates,
        symbolset: "SYML:TVC;RUI",
    },
    HeatmapIndex {
        id: "us-rua",
        label: "Russell 3000",
        region: HeatmapRegion::UnitedStates,
        symbolset: "SYML:TVC;RUA",
    },
    HeatmapIndex {
        id: "us-ndxt",
        label: "NASDAQ-100 Technology",
        region: HeatmapRegion::UnitedStates,
        symbolset: "SYML:NASDAQ;NDXT",
    },
    HeatmapIndex {
        id: "us-djt",
        label: "Dow Jones Transportation",
        region: HeatmapRegion::UnitedStates,
        symbolset: "SYML:DJ;DJT",
    },
    HeatmapIndex {
        id: "us-dju",
        label: "Dow Jones Utility",
        region: HeatmapRegion::UnitedStates,
        symbolset: "SYML:DJ;DJU",
    },
    HeatmapIndex {
        id: "us-nasdaq-bank",
        label: "NASDAQ Bank",
        region: HeatmapRegion::UnitedStates,
        symbolset: "SYML:NASDAQ;BANK",
    },
    HeatmapIndex {
        id: "us-nasdaq-biotech",
        label: "NASDAQ Biotech",
        region: HeatmapRegion::UnitedStates,
        symbolset: "SYML:NASDAQ;NBI",
    },
    HeatmapIndex {
        id: "us-nasdaq-computer",
        label: "NASDAQ Computer",
        region: HeatmapRegion::UnitedStates,
        symbolset: "SYML:NASDAQ;IXCO",
    },
    HeatmapIndex {
        id: "us-nasdaq-industrial",
        label: "NASDAQ Industrial",
        region: HeatmapRegion::UnitedStates,
        symbolset: "SYML:NASDAQ;INDS",
    },
    HeatmapIndex {
        id: "us-nasdaq-transport",
        label: "NASDAQ Transportation",
        region: HeatmapRegion::UnitedStates,
        symbolset: "SYML:NASDAQ;TRAN",
    },
    HeatmapIndex {
        id: "us-nasdaq-telecom",
        label: "NASDAQ Telecommunications",
        region: HeatmapRegion::UnitedStates,
        symbolset: "SYML:NASDAQ;IXTC",
    },
    HeatmapIndex {
        id: "br-ibov",
        label: "Brazil Ibovespa",
        region: HeatmapRegion::Americas,
        symbolset: "SYML:BMFBOVESPA;IBOV",
    },
    HeatmapIndex {
        id: "mx-ipc",
        label: "Mexico S&P/BMV IPC",
        region: HeatmapRegion::Americas,
        symbolset: "SYML:BMV;ME",
    },
    HeatmapIndex {
        id: "de-dax",
        label: "Germany DAX 40",
        region: HeatmapRegion::Europe,
        symbolset: "SYML:XETR;DAX",
    },
    HeatmapIndex {
        id: "de-mdax",
        label: "Germany MDAX",
        region: HeatmapRegion::Europe,
        symbolset: "SYML:XETR;MDAX",
    },
    HeatmapIndex {
        id: "de-tecdax",
        label: "Germany TecDAX",
        region: HeatmapRegion::Europe,
        symbolset: "SYML:XETR;TDXP",
    },
    HeatmapIndex {
        id: "fr-cac40",
        label: "France CAC 40",
        region: HeatmapRegion::Europe,
        symbolset: "SYML:EURONEXT;PX1",
    },
    HeatmapIndex {
        id: "gb-ftse100",
        label: "UK FTSE 100",
        region: HeatmapRegion::Europe,
        symbolset: "SYML:TVC;UKX",
    },
    HeatmapIndex {
        id: "eu-sx5e",
        label: "Euro Stoxx 50",
        region: HeatmapRegion::Europe,
        symbolset: "SYML:TVC;SX5E",
    },
    HeatmapIndex {
        id: "eu-sxxp",
        label: "Stoxx Europe 600",
        region: HeatmapRegion::Europe,
        symbolset: "SYML:TVC;SXXP",
    },
    HeatmapIndex {
        id: "nl-aex",
        label: "Netherlands AEX",
        region: HeatmapRegion::Europe,
        symbolset: "SYML:EURONEXT;AEX",
    },
    HeatmapIndex {
        id: "be-bel20",
        label: "Belgium BEL 20",
        region: HeatmapRegion::Europe,
        symbolset: "SYML:EURONEXT;BEL20",
    },
    HeatmapIndex {
        id: "pt-psi20",
        label: "Portugal PSI 20",
        region: HeatmapRegion::Europe,
        symbolset: "SYML:EURONEXT;PSI20",
    },
    HeatmapIndex {
        id: "es-ibex35",
        label: "Spain IBEX 35",
        region: HeatmapRegion::Europe,
        symbolset: "SYML:BME;IBC",
    },
    HeatmapIndex {
        id: "ch-smi",
        label: "Switzerland SMI",
        region: HeatmapRegion::Europe,
        symbolset: "SYML:SIX;SMI",
    },
    HeatmapIndex {
        id: "se-omxs30",
        label: "Sweden OMXS30",
        region: HeatmapRegion::Europe,
        symbolset: "SYML:OMXSTO;OMXS30",
    },
    HeatmapIndex {
        id: "dk-omxc25",
        label: "Denmark OMXC25",
        region: HeatmapRegion::Europe,
        symbolset: "SYML:OMXCOP;OMXC25",
    },
    HeatmapIndex {
        id: "fi-omxh25",
        label: "Finland OMXH25",
        region: HeatmapRegion::Europe,
        symbolset: "SYML:OMXHEX;OMXH25",
    },
    HeatmapIndex {
        id: "pl-wig20",
        label: "Poland WIG20",
        region: HeatmapRegion::Europe,
        symbolset: "SYML:GPW;WIG20",
    },
    HeatmapIndex {
        id: "at-atx",
        label: "Austria ATX",
        region: HeatmapRegion::Europe,
        symbolset: "SYML:VIE;ATX",
    },
    HeatmapIndex {
        id: "ie-iseq20",
        label: "Ireland ISEQ 20",
        region: HeatmapRegion::Europe,
        symbolset: "SYML:EURONEXT;ISEQ",
    },
    HeatmapIndex {
        id: "tr-bist100",
        label: "Turkey BIST 100",
        region: HeatmapRegion::Europe,
        symbolset: "SYML:BIST;XU100",
    },
    HeatmapIndex {
        id: "jp-nikkei225",
        label: "Japan Nikkei 225",
        region: HeatmapRegion::AsiaPacific,
        symbolset: "SYML:TVC;NI225",
    },
    HeatmapIndex {
        id: "jp-topix",
        label: "Japan TOPIX",
        region: HeatmapRegion::AsiaPacific,
        symbolset: "SYML:TSE;TOPIX",
    },
    HeatmapIndex {
        id: "hk-hsi",
        label: "Hong Kong Hang Seng",
        region: HeatmapRegion::AsiaPacific,
        symbolset: "SYML:HSI;HSI",
    },
    HeatmapIndex {
        id: "cn-sse",
        label: "China Shanghai Composite",
        region: HeatmapRegion::AsiaPacific,
        symbolset: "SYML:SSE;000001",
    },
    HeatmapIndex {
        id: "cn-szse",
        label: "China Shenzhen Component",
        region: HeatmapRegion::AsiaPacific,
        symbolset: "SYML:SZSE;399001",
    },
    HeatmapIndex {
        id: "cn-csi300",
        label: "China CSI 300",
        region: HeatmapRegion::AsiaPacific,
        symbolset: "SYML:SSE;000300",
    },
    HeatmapIndex {
        id: "kr-kospi",
        label: "South Korea KOSPI",
        region: HeatmapRegion::AsiaPacific,
        symbolset: "SYML:KRX;KOSPI",
    },
    HeatmapIndex {
        id: "kr-kospi200",
        label: "South Korea KOSPI 200",
        region: HeatmapRegion::AsiaPacific,
        symbolset: "SYML:KRX;KOSPI200",
    },
    HeatmapIndex {
        id: "in-nifty50",
        label: "India NIFTY 50",
        region: HeatmapRegion::AsiaPacific,
        symbolset: "SYML:NSE;NIFTY",
    },
    HeatmapIndex {
        id: "in-sensex",
        label: "India BSE Sensex",
        region: HeatmapRegion::AsiaPacific,
        symbolset: "SYML:BSE;SENSEX",
    },
    HeatmapIndex {
        id: "in-nifty-bank",
        label: "India NIFTY Bank",
        region: HeatmapRegion::AsiaPacific,
        symbolset: "SYML:NSE;BANKNIFTY",
    },
    HeatmapIndex {
        id: "au-asx200",
        label: "Australia ASX 200",
        region: HeatmapRegion::AsiaPacific,
        symbolset: "SYML:ASX;XJO",
    },
    HeatmapIndex {
        id: "au-xao",
        label: "Australia All Ordinaries",
        region: HeatmapRegion::AsiaPacific,
        symbolset: "SYML:ASX;XAO",
    },
    HeatmapIndex {
        id: "sg-sti",
        label: "Singapore STI",
        region: HeatmapRegion::AsiaPacific,
        symbolset: "SYML:TVC;STI",
    },
    HeatmapIndex {
        id: "th-set50",
        label: "Thailand SET 50",
        region: HeatmapRegion::AsiaPacific,
        symbolset: "SYML:SET;SET50",
    },
    HeatmapIndex {
        id: "id-idx",
        label: "Indonesia IDX Composite",
        region: HeatmapRegion::AsiaPacific,
        symbolset: "SYML:IDX;COMPOSITE",
    },
    HeatmapIndex {
        id: "ph-psei",
        label: "Philippines PSEi",
        region: HeatmapRegion::AsiaPacific,
        symbolset: "SYML:PSE;PSEI",
    },
    HeatmapIndex {
        id: "vn-vnindex",
        label: "Vietnam VNINDEX",
        region: HeatmapRegion::AsiaPacific,
        symbolset: "SYML:HOSE;VNINDEX",
    },
    HeatmapIndex {
        id: "vn-hnx",
        label: "Vietnam HNX Index",
        region: HeatmapRegion::AsiaPacific,
        symbolset: "SYML:HNX;HNXINDEX",
    },
    HeatmapIndex {
        id: "sa-tasi",
        label: "Saudi Tadawul All Share",
        region: HeatmapRegion::MiddleEastAfrica,
        symbolset: "SYML:TADAWUL;TASI",
    },
    HeatmapIndex {
        id: "ae-dfm",
        label: "UAE Dubai DFM General",
        region: HeatmapRegion::MiddleEastAfrica,
        symbolset: "SYML:DFM;DFMGI",
    },
    HeatmapIndex {
        id: "ae-adx",
        label: "UAE Abu Dhabi FTSE ADX General",
        region: HeatmapRegion::MiddleEastAfrica,
        symbolset: "SYML:ADX;FADGI",
    },
    HeatmapIndex {
        id: "eg-egx30",
        label: "Egypt EGX 30",
        region: HeatmapRegion::MiddleEastAfrica,
        symbolset: "SYML:EGX;EGX30",
    },
    HeatmapIndex {
        id: "il-ta35",
        label: "Israel TA-35",
        region: HeatmapRegion::MiddleEastAfrica,
        symbolset: "SYML:TASE;TA35",
    },
];

pub fn index_by_id(id: &str) -> Option<&'static HeatmapIndex> {
    INDICES.iter().find(|index| index.id == id)
}

/// A heatmap response plus transport metadata for the developer network
/// panel.
#[derive(Debug, Clone)]
pub struct HeatmapResponse {
    pub data: HeatmapData,
    pub url: String,
    pub status: u16,
    pub bytes: usize,
    pub elapsed_ms: u64,
}

/// Load one curated index.
pub async fn index_heatmap(index: &HeatmapIndex) -> Result<HeatmapResponse> {
    index_heatmap_url(HEATMAP_URL, index).await
}

/// Load one curated index from an explicit URL. Used by tests.
pub async fn index_heatmap_url(url: &str, index: &HeatmapIndex) -> Result<HeatmapResponse> {
    let body = index_request(index);
    let posted = crate::scanner::post(url, &body, MAX_HEATMAP_BYTES).await?;
    let data = parse_heatmap(&posted.value);
    Ok(HeatmapResponse {
        data,
        url: url.to_string(),
        status: posted.status,
        bytes: posted.bytes,
        elapsed_ms: posted.elapsed_ms,
    })
}

/// Load a custom map. Plain tickers resolve to their primary US listing;
/// exchange-qualified tickers keep the requested exchange.
pub async fn symbols_heatmap(symbols: &[String]) -> Result<HeatmapResponse> {
    symbols_heatmap_url(HEATMAP_URL, symbols).await
}

/// Load a custom map from an explicit URL. Used by tests.
pub async fn symbols_heatmap_url(url: &str, symbols: &[String]) -> Result<HeatmapResponse> {
    let requested = requested_symbols(symbols);
    if requested.is_empty() {
        return Ok(HeatmapResponse {
            data: HeatmapData::default(),
            url: url.to_string(),
            status: 200,
            bytes: 0,
            elapsed_ms: 0,
        });
    }

    let (qualified, plain): (Vec<String>, Vec<String>) = requested
        .into_iter()
        .partition(|symbol| symbol.contains(':'));
    let mut resolved = Vec::new();
    let mut missing = Vec::new();
    let mut status = 200;
    let mut bytes = 0;
    let mut elapsed_ms = 0;

    if !plain.is_empty() {
        let posted = crate::scanner::post(url, &resolve_request(&plain), MAX_HEATMAP_BYTES).await?;
        status = posted.status;
        bytes += posted.bytes;
        elapsed_ms += posted.elapsed_ms;
        let mapping = resolve_plain(&posted.value, &plain);
        for symbol in plain {
            match mapping.get(&symbol) {
                Some(found) => resolved.push(found.clone()),
                None => missing.push(symbol),
            }
        }
    }
    let mut seen = HashSet::new();
    resolved.extend(qualified);
    resolved.retain(|symbol| seen.insert(symbol.clone()));

    let mut tiles = Vec::new();
    let mut seen_symbols = HashSet::new();
    for chunk in resolved.chunks(TICKERS_CHUNK) {
        let posted = crate::scanner::post(url, &tickers_request(chunk), MAX_HEATMAP_BYTES).await?;
        status = posted.status;
        bytes += posted.bytes;
        elapsed_ms += posted.elapsed_ms;
        for tile in parse_heatmap(&posted.value).tiles {
            if seen_symbols.insert(tile.symbol.clone()) {
                tiles.push(tile);
            }
        }
    }

    let total = tiles.len();
    Ok(HeatmapResponse {
        data: HeatmapData {
            tiles,
            total,
            missing,
        },
        url: url.to_string(),
        status,
        bytes,
        elapsed_ms,
    })
}

fn requested_symbols(symbols: &[String]) -> Vec<String> {
    let mut output = Vec::new();
    let mut seen = HashSet::new();
    for raw in symbols {
        let symbol = raw.trim().to_ascii_uppercase();
        if symbol.is_empty()
            || !symbol.chars().all(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '/' | ':')
            })
            || !seen.insert(symbol.clone())
        {
            continue;
        }
        output.push(symbol);
    }
    output
}

/// Build the scanner request for one index symbol set.
pub fn index_request(index: &HeatmapIndex) -> Value {
    json!({
        "filter": [],
        "options": { "lang": "en" },
        "markets": [],
        "symbols": {
            "symbolset": [index.symbolset],
            "query": { "types": [] },
            "tickers": [],
        },
        "columns": COLUMNS,
        "sort": { "sortBy": "market_cap_basic", "sortOrder": "desc" },
        "range": [0, INDEX_LIMIT],
    })
}

/// Build the scanner request for explicit, exchange-qualified tickers.
pub fn tickers_request(tickers: &[String]) -> Value {
    json!({
        "filter": [],
        "options": { "lang": "en" },
        "markets": [],
        "symbols": {
            "symbolset": [],
            "query": { "types": [] },
            "tickers": tickers,
        },
        "columns": COLUMNS,
        "sort": { "sortBy": "market_cap_basic", "sortOrder": "desc" },
        "range": [0, tickers.len().max(1)],
    })
}

/// Build the lookup that resolves plain tickers to exchange-qualified ones.
pub fn resolve_request(tickers: &[String]) -> Value {
    let range = tickers.len().saturating_mul(8).clamp(8, INDEX_LIMIT);
    json!({
        "filter": [
            { "left": "name", "operation": "in_range", "right": tickers },
            {
                "left": "type",
                "operation": "in_range",
                "right": ["stock", "dr", "fund", "etf"],
            },
        ],
        "options": { "lang": "en" },
        "markets": [],
        "columns": ["name", "market_cap_basic", "exchange"],
        "sort": { "sortBy": "market_cap_basic", "sortOrder": "desc" },
        "range": [0, range],
    })
}

/// Choose one exchange-qualified listing for each requested plain ticker.
/// US major exchanges win over foreign listings; ties break on market cap.
pub fn resolve_plain(value: &Value, requested: &[String]) -> BTreeMap<String, String> {
    let wanted: HashSet<&str> = requested.iter().map(String::as_str).collect();
    let mut best: BTreeMap<String, (usize, f64, String)> = BTreeMap::new();
    let Some(rows) = value.get("data").and_then(Value::as_array) else {
        return BTreeMap::new();
    };
    for row in rows {
        let Some(symbol) = row.get("s").and_then(Value::as_str) else {
            continue;
        };
        let data = row.get("d").and_then(Value::as_array);
        let cell = |index: usize| data.and_then(|data| data.get(index));
        let ticker = cell(0)
            .and_then(Value::as_str)
            .map(str::to_ascii_uppercase)
            .unwrap_or_else(|| tail(symbol).to_ascii_uppercase());
        if !wanted.contains(ticker.as_str()) {
            continue;
        }
        let exchange = cell(2)
            .and_then(Value::as_str)
            .map(str::to_ascii_uppercase)
            .unwrap_or_default();
        let rank = US_EXCHANGES
            .iter()
            .position(|candidate| *candidate == exchange)
            .unwrap_or(US_EXCHANGES.len());
        let cap = cell(1).and_then(number_value).unwrap_or(0.0);
        let candidate = (rank, -cap, symbol.to_string());
        match best.get(&ticker) {
            Some(current) if current <= &candidate => {}
            _ => {
                best.insert(ticker, candidate);
            }
        }
    }
    best.into_iter()
        .map(|(ticker, (_, _, symbol))| (ticker, symbol))
        .collect()
}

/// Parse scanner rows into heatmap tiles.
pub fn parse_heatmap(value: &Value) -> HeatmapData {
    let reported = value.get("totalCount").and_then(Value::as_u64).unwrap_or(0) as usize;
    let mut tiles = Vec::new();
    if let Some(rows) = value.get("data").and_then(Value::as_array) {
        for row in rows {
            let Some(symbol) = row
                .get("s")
                .and_then(Value::as_str)
                .filter(|symbol| !symbol.is_empty())
            else {
                continue;
            };
            let data = row.get("d").and_then(Value::as_array);
            let cell = |index: usize| data.and_then(|data| data.get(index));
            let market_cap = cell(4).and_then(number_value);
            let ticker = cell(0)
                .and_then(text_value)
                .unwrap_or_else(|| tail(symbol).to_string());
            let exchange = cell(6).and_then(text_value).unwrap_or_else(|| {
                symbol
                    .split_once(':')
                    .map(|(exchange, _)| exchange.to_string())
                    .unwrap_or_default()
            });
            tiles.push(HeatmapTile {
                symbol: symbol.to_string(),
                ticker,
                name: cell(1).and_then(text_value).unwrap_or_default(),
                exchange,
                price: cell(2).and_then(number_value),
                change: cell(3).and_then(number_value),
                change_week: cell(7).and_then(number_value),
                change_month: cell(8).and_then(number_value),
                change_ytd: cell(9).and_then(number_value),
                market_cap,
                sector: cell(5).and_then(text_value).unwrap_or_default(),
                size: market_cap.unwrap_or(0.0),
                pnl_pct: None,
            });
        }
    }
    let total = if reported == 0 { tiles.len() } else { reported };
    HeatmapData {
        tiles,
        total,
        missing: Vec::new(),
    }
}

fn tail(symbol: &str) -> &str {
    symbol.rsplit(':').next().unwrap_or(symbol)
}

fn number_value(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|value| value.parse().ok()))
        .filter(|value| value.is_finite())
}

fn text_value(value: &Value) -> Option<String> {
    value.as_str().map(str::to_string)
}

#[cfg(test)]
mod tests;
