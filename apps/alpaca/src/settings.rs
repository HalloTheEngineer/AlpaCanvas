//! The parts of ui.toml that the shell and the command line share.
//!
//! The desktop state file has many more fields than a CLI command needs, but
//! the two consumers must agree on the ones they do read. This module owns that
//! subset: the saved watchlists, which one was open, and the chart's data
//! source. The shell keeps the full schema; a contract test in
//! gui::state::file checks that the shell's output parses here.

use alpa_client::{Error, Paths, ResolveOptions};
use serde::Deserialize;

/// A saved watchlist as stored on disk.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct List {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub symbols: Vec<String>,
}

/// The layout keys the command line reads.
#[derive(Debug, Default, Deserialize)]
pub struct Layout {
    /// The list the app had open. Older files called it "watchlist".
    #[serde(default, alias = "watchlist")]
    pub selected_list: String,
}

/// The shared view of ui.toml.
#[derive(Debug, Default, Deserialize)]
pub struct Catalog {
    #[serde(default)]
    pub watchlists: Vec<List>,
    /// Legacy single list, promoted to "Main".
    #[serde(default)]
    pub watchlist: Vec<String>,
    #[serde(default)]
    pub layout: Layout,
    /// The chart's provider: "alpaca" or "tradingview".
    #[serde(default)]
    pub market_data: Option<String>,
}

impl Catalog {
    pub fn load(options: &ResolveOptions) -> Result<Self, Error> {
        let path = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone())
            .root()
            .join("ui.toml");
        let raw = std::fs::read_to_string(&path).map_err(|error| {
            Error::Config(format!(
                "no saved watchlists at {}: {error}; open the desktop app once",
                path.display()
            ))
        })?;
        Self::parse(&raw)
    }

    pub fn parse(raw: &str) -> Result<Self, Error> {
        toml::from_str::<Self>(raw)
            .map_err(|error| Error::Config(format!("ui.toml is invalid: {error}")))
    }

    /// The saved lists, with the legacy single list promoted to "Main".
    pub fn lists(&self) -> Vec<(String, Vec<String>)> {
        let mut lists = self
            .watchlists
            .iter()
            .map(|list| (list.name.clone(), list.symbols.clone()))
            .collect::<Vec<_>>();
        if lists.is_empty() && !self.watchlist.is_empty() {
            lists.push(("Main".to_string(), self.watchlist.clone()));
        }
        lists
    }

    /// The list name asks for; empty means the one the app last had open,
    /// and failing that the first saved list.
    pub fn select(&self, name: Option<&str>) -> Result<(String, Vec<String>), Error> {
        let lists = self.lists();
        if lists.is_empty() {
            return Err(Error::Config("the saved watchlists are empty".to_string()));
        }
        let wanted = name
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| self.layout.selected_list.trim());
        let found = if wanted.is_empty() {
            None
        } else {
            lists
                .iter()
                .find(|(list, _)| list.eq_ignore_ascii_case(wanted))
        };
        if let Some((list, symbols)) = found {
            return Ok((list.clone(), symbols.clone()));
        }
        if !wanted.is_empty() {
            let names = lists
                .iter()
                .map(|(list, _)| list.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            return Err(Error::Config(format!(
                "no watchlist named \"{wanted}\"; saved lists: {names}"
            )));
        }
        Ok(lists[0].clone())
    }

    /// Every symbol in every saved list, in saved order, without duplicates.
    pub fn all_symbols(&self) -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        self.lists()
            .into_iter()
            .flat_map(|(_, symbols)| symbols)
            .filter(|symbol| seen.insert(symbol.to_ascii_uppercase()))
            .collect()
    }

    /// The chart's provider, as saved by the shell.
    pub fn market_data(&self) -> &str {
        self.market_data.as_deref().unwrap_or("alpaca")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shells_selected_list_is_read() {
        let raw = r#"
            market_data = "tradingview"

            [layout]
            selected_list = "AI"
            watch_open = true
            watch_width = 300

            [[watchlists]]
            name = "Main"
            symbols = ["SPY", "AAPL"]

            [[watchlists]]
            name = "AI"
            symbols = ["NVDA", "AMD"]
        "#;
        let catalog = Catalog::parse(raw).expect("a catalog");
        let (name, symbols) = catalog.select(None).expect("the open list");
        assert_eq!(name, "AI");
        assert_eq!(symbols, ["NVDA", "AMD"]);
        assert_eq!(catalog.market_data(), "tradingview");
    }

    #[test]
    fn a_named_list_wins_over_the_open_one() {
        let raw = r#"
            [layout]
            selected_list = "AI"
            [[watchlists]]
            name = "Main"
            symbols = ["SPY"]
            [[watchlists]]
            name = "AI"
            symbols = ["NVDA"]
        "#;
        let catalog = Catalog::parse(raw).unwrap();
        assert_eq!(catalog.select(Some("main")).unwrap().0, "Main");
        let error = catalog.select(Some("Tech")).unwrap_err().to_string();
        assert!(error.contains("Main, AI"), "{error}");
    }

    #[test]
    fn the_legacy_single_list_is_promoted() {
        let catalog = Catalog::parse("watchlist = [\"AAPL\", \"MSFT\"]").unwrap();
        assert_eq!(
            catalog.select(None).unwrap(),
            (
                "Main".to_string(),
                vec!["AAPL".to_string(), "MSFT".to_string()]
            )
        );
        assert_eq!(catalog.all_symbols(), ["AAPL", "MSFT"]);
    }

    #[test]
    fn an_unknown_field_does_not_stop_the_reader() {
        let raw = r#"
            theme = "dark"
            [news]
            read = true
            [[watchlists]]
            name = "Main"
            symbols = ["SPY"]
        "#;
        assert_eq!(Catalog::parse(raw).unwrap().all_symbols(), ["SPY"]);
    }
}
