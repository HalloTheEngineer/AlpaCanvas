//! Shared CLI/GUI composition for offline and cloud-backed research.

use crate::ai::AiSettings;
use alpa_client::{Error, ResolveOptions};
use alpa_llm::{LlmProvider, OpenAiProvider};
use alpa_research::{
    fixture_service, CuratedSources, FinnhubMarketData, HttpSourceReader, ResearchService,
    RunStore, ScoringPolicy, SourcePolicy, SourceReader, UnavailableWeb, WebSearchProvider,
    FIXTURE_MODEL,
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResearchMode {
    Fixture,
    Cloud,
}

impl ResearchMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Fixture => "Offline fixture",
            Self::Cloud => "Cloud + Finnhub",
        }
    }
}

pub struct ConfiguredResearch {
    pub service: ResearchService,
    pub model: String,
    pub notices: Vec<String>,
}

pub fn configure(
    options: &ResolveOptions,
    mode: ResearchMode,
    model: Option<String>,
    store: RunStore,
) -> Result<ConfiguredResearch, Error> {
    configure_with_ai(options, mode, model, store, None)
}

pub fn configure_with_ai(
    options: &ResolveOptions,
    mode: ResearchMode,
    model: Option<String>,
    store: RunStore,
    settings: Option<AiSettings>,
) -> Result<ConfiguredResearch, Error> {
    match mode {
        ResearchMode::Fixture => {
            if model.is_some() {
                return Err(Error::Config(
                    "--model is only valid with cloud research mode".to_string(),
                ));
            }
            Ok(ConfiguredResearch {
                service: fixture_service(store).map_err(config_error)?,
                model: FIXTURE_MODEL.to_string(),
                notices: vec![
                    "Offline fixture data only — not real market evidence or investment advice"
                        .to_string(),
                    "Runs are saved locally and are never resumed automatically".to_string(),
                ],
            })
        }
        ResearchMode::Cloud => configure_cloud(options, model, store, settings),
    }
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
    .map_err(config_error)?;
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
        let sources = parse_sources("sec.gov=SEC, example.test=Fixture").unwrap();
        assert_eq!(sources.domains(), vec!["sec.gov", "example.test"]);
        assert!(sources.guidance().contains("SEC"));
        assert!(parse_sources("https://sec.gov=SEC").is_err());
        assert!(parse_sources("sec.gov,sec.gov").is_err());
        assert!(parse_sources("").unwrap().is_empty());
    }

    #[test]
    fn fixture_mode_is_explicit_and_does_not_need_credentials() {
        let directory = tempfile::tempdir().unwrap();
        let store = RunStore::new(directory.path()).unwrap();
        let configured = configure(
            &ResolveOptions::from_env(),
            ResearchMode::Fixture,
            None,
            store,
        )
        .unwrap();
        assert_eq!(configured.model, FIXTURE_MODEL);
        assert!(configured.notices[0].contains("not real market evidence"));
    }
}
