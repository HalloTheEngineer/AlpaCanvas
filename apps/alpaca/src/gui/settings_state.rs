//! Settings mirrored from `ui.toml`: appearance, keybinds, refresh cadence,
//! the market-data source, and the indicator set. The shell updates these in
//! place; `persist` writes them back through the same schema.

use crate::gui::keybinds::Keybinds;
use crate::gui::motion::MotionPrefs;
use crate::gui::state::{
    FontPreset, FundamentalsSource, LogoProvider, Look, MarketDataSource, NumericFont, WatchColumns,
};
use crate::gui::ui_state::LayoutPrefs;
use alpa_domain::Feed;

pub struct SettingsState {
    pub theme: String,
    pub look: Look,
    pub layout: LayoutPrefs,
    pub motion: MotionPrefs,
    pub feed: Feed,
    pub market_data: MarketDataSource,
    pub local_fundamentals: FundamentalsSource,
    pub indicators: Vec<alpa_indicators::IndicatorConfig>,
    pub keybinds: Keybinds,
    pub text_scale: u16,
    pub font_apply_all: bool,
    pub ui_scale: u16,
    pub font: FontPreset,
    pub numeric_font: NumericFont,
    pub logo_provider: LogoProvider,
    pub watch_columns: WatchColumns,
    pub watch_flash: bool,
    pub refresh_secs: u64,
    pub account_refresh_secs: u64,
    pub quote_refresh_secs: u64,
    pub recent_tab_switching: bool,
}
