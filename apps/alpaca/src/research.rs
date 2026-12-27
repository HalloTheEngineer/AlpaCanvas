//! Shared CLI/GUI composition for cloud-backed research.

use crate::ai::AiSettings;
use alpa_client::{Error, ResolveOptions};
use alpa_llm::{LlmProvider, OpenAiProvider};
use alpa_research::{
    CuratedSources, FinnhubMarketData, HttpSourceReader, ResearchService, RunStore, ScoringPolicy,
    SourcePolicy, SourceReader, UnavailableWeb, WebSearchProvider,
};
use std::sync::Arc;

pub struct ConfiguredResearch {
    pub service: ResearchService,
    pub model: String,
    pub notices: Vec<String>,
}

pub fn configure(
    options: &ResolveOptions,
    model: Option<String>,
    store: RunStore,
) -> Result<ConfiguredResearch, Error> {
    configure_with_ai(options, model, store, None)
}

pub fn configure_with_ai(
    options: &ResolveOptions,
    model: Option<String>,
    store: RunStore,
    settings: Option<AiSettings>,
) -> Result<ConfiguredResearch, Error> {
    configure_cloud(options, model, store, settings)
}

fn configure_cloud(
    options: &ResolveOptions,
    model: Option<String>,
    store: RunStore,
    settings: Option<AiSettings>,
) -> Result<ConfiguredResearch, Error> {
    let resolved = crate::ai::resolve_research(options, settings, model)?.ok_or_else(|| {
        Error::Config(
            "cloud research is not configured; choose Settings → AI or set ALPA_LLM_BASE_URL, ALPA_LLM_MODEL, and ALPA_LLM_API_KEY"
                .to_string(),
        )
    })?;
    let provider_label = resolved.provider.label();
    let model = resolved.model.clone();
    let config = resolved.openai_config()?;
    let provider: Arc<dyn LlmProvider> =
        Arc::new(OpenAiProvider::new(config).map_err(config_error)?);
    let key = crate::fundamentals::load_key(options)?.ok_or_else(|| {
        Error::Config(
            "Finnhub API key is not set; add it in Settings → Screener fundamentals or set FINNHUB_API_KEY"
                .to_string(),
        )
    })?;
    let finnhub = alpa_finnhub::Service::discover(key).map_err(config_error)?;
    let market = Arc::new(FinnhubMarketData::new(finnhub));
    let sources = sources_from_env()?;
    let configured_search = crate::web_search::provider(options)?;
    let search_enabled = configured_search.is_some();
    let search: Arc<dyn WebSearchProvider> = configured_search.unwrap_or_else(|| {
        Arc::new(UnavailableWeb::new(
            "web search backend is not configured; curated source reading remains available",
        ))
    });
    let reader: Arc<dyn SourceReader> = Arc::new(HttpSourceReader::new(sources.clone()));
    let service = ResearchService::new(
        provider,
        market,
        search,
        reader,
        sources.clone(),
        store,
        ScoringPolicy::default(),
    )
    .map_err(config_error)?
    .with_valuation(std::sync::Arc::new(
        alpa_research::SecFredValuation::discover(),
    ));
    let service = if webull_enabled() {
        service.with_earnings(std::sync::Arc::new(
            alpa_research::WebullEarnings::discover(),
        ))
    } else {
        service
    };
    let service = service.with_debate(true);
    let web_notice = match (search_enabled, sources.is_empty()) {
        (true, false) => "Brave Search is available for runs that enable web search; curated source reading is enabled".to_string(),
        (true, true) => "Brave Search is available for runs that enable web search; curated source reading needs ALPA_RESEARCH_SOURCES".to_string(),
        (false, false) => "Web search backend is not configured; curated source reading is enabled and search is unavailable".to_string(),
        (false, true) => "Web tools are disabled; set ALPA_RESEARCH_SOURCES to enable curated source reading".to_string(),
    };
    Ok(ConfiguredResearch {
        service,
        model: model.clone(),
        notices: vec![
            format!("Public research data is sent to {provider_label} using model {model}"),
            web_notice,
            "Runs use a 1–30 minute deadline; runs are saved locally and never resumed automatically"
                .to_string(),
        ],
    })
}

/// Webull guest data is opt-in: the undocumented endpoints stay idle unless
/// ALPA_WEBULL is set to on, true, 1, or a comma-separated capability list that
/// includes "earnings" (for example ALPA_WEBULL=earnings). Every other value,
/// including an unset variable, keeps research independent of Webull.
pub(crate) fn webull_enabled() -> bool {
    webull_capability("earnings")
}

/// The Next earnings column and its reminders are visible when Webull earnings
/// is on. Developer actions keep the column reachable so offline smokes can
/// inject dates without any network access.
#[cfg(feature = "gui")]
pub(crate) fn webull_earnings_visible() -> bool {
    webull_enabled() || crate::gui::dev_actions_enabled()
}

/// One Webull capability switch. Without a capability list, "on" enables all
/// of them; a list enables only the names it contains.
pub(crate) fn webull_capability(name: &str) -> bool {
    parse_webull(std::env::var("ALPA_WEBULL").ok().as_deref(), name)
}

fn parse_webull(raw: Option<&str>, name: &str) -> bool {
    let Some(raw) = raw else {
        return false;
    };
    let value = raw.trim().to_ascii_lowercase();
    match value.as_str() {
        "" | "off" | "0" | "false" | "no" => false,
        "on" | "true" | "1" | "yes" | "all" => true,
        list => list
            .split(',')
            .map(str::trim)
            .any(|entry| entry == name || entry == "all"),
    }
}

pub fn sources_from_env() -> Result<CuratedSources, Error> {
    let raw = std::env::var("ALPA_RESEARCH_SOURCES").unwrap_or_default();
    parse_sources(&raw)
}

fn parse_sources(raw: &str) -> Result<CuratedSources, Error> {
    let policies = raw
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            let (domain, label) = entry
                .split_once('=')
                .map(|(domain, label)| (domain.trim(), label.trim()))
                .unwrap_or((entry, entry));
            SourcePolicy::new(domain, label).map_err(config_error)
        })
        .collect::<Result<Vec<_>, _>>()?;
    CuratedSources::new(policies).map_err(config_error)
}

fn config_error(error: impl std::fmt::Display) -> Error {
    Error::Config(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_configuration_is_validated() {
        let sources = parse_sources("sec.gov=SEC, example.test=Example").unwrap();
        assert_eq!(sources.domains(), vec!["sec.gov", "example.test"]);
        assert!(sources.guidance().contains("SEC"));
        assert!(parse_sources("https://sec.gov=SEC").is_err());
        assert!(parse_sources("sec.gov,sec.gov").is_err());
        assert!(parse_sources("").unwrap().is_empty());
    }

    #[test]
    fn webull_is_opt_in_per_capability() {
        assert!(!parse_webull(None, "earnings"));
        for off in ["", "off", "0", "false", "no", " "] {
            assert!(!parse_webull(Some(off), "earnings"), "{off:?}");
        }
        for on in ["on", "true", "1", "yes", "all", "ON"] {
            assert!(parse_webull(Some(on), "earnings"), "{on:?}");
            assert!(parse_webull(Some(on), "quotes"), "{on:?}");
        }
        assert!(parse_webull(Some("earnings"), "earnings"));
        assert!(!parse_webull(Some("earnings"), "quotes"));
        assert!(parse_webull(Some("search"), "search"));
        assert!(!parse_webull(Some("search"), "earnings"));
        assert!(parse_webull(Some("earnings, quotes"), "quotes"));
        assert!(!parse_webull(Some("quotes"), "earnings"));
    }
}
