//! Lazy page builders for non-chart tabs.

use super::launcher::{self, Launcher};
use super::model::{Tab, TabKind};
use crate::gui::calendar_ui;
use crate::gui::heatmap;
use crate::gui::movers_ui;
use crate::gui::news_ui;
use crate::gui::overview;
use crate::gui::research::ResearchPanel;
use crate::gui::screener_actions;
use crate::gui::screener_ui;
use crate::gui::watchlist::WatchCtx;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Stack};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Default)]
struct OverviewGenerations {
    next: u64,
    current: HashMap<u64, u64>,
}

impl OverviewGenerations {
    fn advance(&mut self, id: u64) -> u64 {
        self.next = self.next.wrapping_add(1);
        self.current.insert(id, self.next);
        self.next
    }

    fn is_current(&self, id: u64, generation: u64) -> bool {
        self.current.get(&id) == Some(&generation)
    }

    fn retire(&mut self, id: u64) {
        self.advance(id);
        self.current.remove(&id);
    }
}

/// Pages are built the first time their tab is shown and kept until it closes,
/// so hidden tabs cost nothing beyond their saved state.
pub(crate) struct TabPages {
    stack: Stack,
    ctx: WatchCtx,
    launcher: RefCell<Option<Launcher>>,
    heatmap: RefCell<Option<Rc<heatmap::HeatmapWindow>>>,
    screener: RefCell<Option<GtkBox>>,
    movers: RefCell<Option<GtkBox>>,
    calendar: RefCell<Option<GtkBox>>,
    news: RefCell<Option<GtkBox>>,
    research: RefCell<Option<Rc<ResearchPanel>>>,
    overviews: RefCell<HashMap<u64, GtkBox>>,
    overview_generations: Rc<RefCell<OverviewGenerations>>,
}

impl TabPages {
    pub(crate) fn new(stack: Stack, ctx: WatchCtx) -> Self {
        Self {
            stack,
            ctx,
            launcher: RefCell::new(None),
            heatmap: RefCell::new(None),
            screener: RefCell::new(None),
            movers: RefCell::new(None),
            calendar: RefCell::new(None),
            news: RefCell::new(None),
            research: RefCell::new(None),
            overviews: RefCell::new(HashMap::new()),
            overview_generations: Rc::new(RefCell::new(OverviewGenerations::default())),
        }
    }

    pub(crate) fn launcher_page(&self, recents: &[String]) -> GtkBox {
        if let Some(launcher) = self.launcher.borrow().as_ref() {
            return launcher.root.clone();
        }
        let view = launcher::build(&self.ctx, recents);
        self.stack.add_named(&view.root, Some("launcher"));
        let root = view.root.clone();
        *self.launcher.borrow_mut() = Some(view);
        root
    }

    pub(crate) fn focus_launcher(&self) {
        if let Some(launcher) = self.launcher.borrow().as_ref() {
            launcher.entry.grab_focus();
        }
    }

    pub(crate) fn heatmap_page(&self, active: bool) -> GtkBox {
        if let Some(view) = self.heatmap.borrow().as_ref() {
            return view.page.clone();
        }
        let view = heatmap::build_tab(&self.ctx);
        let page = view.page.clone();
        self.stack.add_named(&page, Some("heatmap"));
        view.set_active(active);
        *self.heatmap.borrow_mut() = Some(view);
        page
    }

    pub(crate) fn heatmap_view(&self) -> Option<Rc<heatmap::HeatmapWindow>> {
        self.heatmap.borrow().clone()
    }

    pub(crate) fn screener_page(&self) -> GtkBox {
        if let Some(page) = self.screener.borrow().as_ref() {
            return page.clone();
        }
        let activation = super::search_activation(&self.ctx);
        let page = screener_ui::build_panel(&self.ctx.state, &activation, &self.ctx.options);
        self.stack.add_named(&page, Some("screener"));
        *self.screener.borrow_mut() = Some(page.clone());
        page
    }

    pub(crate) fn movers_page(&self) -> GtkBox {
        if let Some(page) = self.movers.borrow().as_ref() {
            return page.clone();
        }
        let activation = super::search_activation(&self.ctx);
        let page = movers_ui::build_panel(&self.ctx.state, &activation, &self.ctx.options);
        self.stack.add_named(&page, Some("movers"));
        *self.movers.borrow_mut() = Some(page.clone());
        page
    }

    pub(crate) fn calendar_page(&self) -> GtkBox {
        if let Some(page) = self.calendar.borrow().as_ref() {
            return page.clone();
        }
        let activation = super::search_activation(&self.ctx);
        let page = calendar_ui::build_panel(&self.ctx.state, &activation);
        self.stack.add_named(&page, Some("calendar"));
        *self.calendar.borrow_mut() = Some(page.clone());
        page
    }

    pub(crate) fn news_page(&self) -> GtkBox {
        if let Some(page) = self.news.borrow().as_ref() {
            return page.clone();
        }
        let page = news_ui::build_panel(&self.ctx);
        self.stack.add_named(&page, Some("news"));
        *self.news.borrow_mut() = Some(page.clone());
        page
    }

    pub(crate) fn research_page(&self) -> GtkBox {
        if let Some(panel) = self.research.borrow().as_ref() {
            panel.refresh_engine_summary();
            return panel.root.clone();
        }
        let symbol = self.ctx.state.borrow().selection.symbol.clone();
        let watchlist: Rc<dyn Fn() -> Vec<String>> = {
            let state = self.ctx.state.clone();
            Rc::new(move || {
                state
                    .borrow()
                    .watchlist
                    .lists
                    .iter()
                    .flat_map(|list| list.symbols.iter().cloned())
                    .collect()
            })
        };
        let panel = ResearchPanel::build(self.ctx.options.clone(), symbol, watchlist);
        {
            let state = self.ctx.state.clone();
            let options = self.ctx.options.clone();
            let window = self.ctx.window.clone();
            let open: crate::gui::settings::EngineOpener = Rc::new(move |on_close| {
                crate::gui::settings::open_ai_settings(&window, &state, &options, on_close);
            });
            panel.wire_engine_action(open);
        }
        let root = panel.root.clone();
        self.stack.add_named(&root, Some("research"));
        *self.research.borrow_mut() = Some(panel);
        root
    }

    pub(crate) fn overview_page(
        &self,
        id: u64,
        symbol: &str,
        on_symbol: &Rc<dyn Fn(&str)>,
        on_symbol_new: &Rc<dyn Fn(&str)>,
    ) -> GtkBox {
        if let Some(page) = self.overviews.borrow().get(&id) {
            return page.clone();
        }
        let generation = self.overview_generations.borrow_mut().advance(id);
        let generations = self.overview_generations.clone();
        let is_current: Rc<dyn Fn() -> bool> =
            Rc::new(move || generations.borrow().is_current(id, generation));
        let page = overview::build_panel(&self.ctx, symbol, on_symbol, on_symbol_new, is_current);
        let name = format!("overview:{id}");
        self.stack.add_named(&page, Some(&name));
        self.overviews.borrow_mut().insert(id, page.clone());
        page
    }

    /// Drop a cached overview page so the next activation rebuilds it for a
    /// new symbol.
    pub(crate) fn drop_overview(&self, id: u64) {
        self.overview_generations.borrow_mut().advance(id);
        if let Some(page) = self.overviews.borrow_mut().remove(&id) {
            self.stack.remove(&page);
        }
    }

    pub(crate) fn remove(&self, tab: &Tab) {
        match tab.kind {
            TabKind::Heatmap => {
                if let Some(view) = self.heatmap.borrow_mut().take() {
                    view.set_active(false);
                    self.stack.remove(&view.page);
                }
            }
            TabKind::Screener => {
                if let Some(page) = self.screener.borrow_mut().take() {
                    self.stack.remove(&page);
                    screener_actions::close_panel(&self.ctx.state);
                }
            }
            TabKind::Movers => {
                if let Some(page) = self.movers.borrow_mut().take() {
                    self.stack.remove(&page);
                    movers_ui::close_panel();
                }
            }
            TabKind::Calendar => {
                if let Some(page) = self.calendar.borrow_mut().take() {
                    self.stack.remove(&page);
                    calendar_ui::close_panel();
                }
            }
            TabKind::News => {
                if let Some(page) = self.news.borrow_mut().take() {
                    self.stack.remove(&page);
                    news_ui::close_panel(&self.ctx.state);
                }
            }
            TabKind::Research => {
                if let Some(panel) = self.research.borrow_mut().take() {
                    panel.close();
                    self.stack.remove(&panel.root);
                }
            }
            TabKind::Overview => {
                self.overview_generations.borrow_mut().retire(tab.id);
                if let Some(page) = self.overviews.borrow_mut().remove(&tab.id) {
                    self.stack.remove(&page);
                }
            }
            TabKind::Launcher => {
                if let Some(launcher) = self.launcher.borrow_mut().take() {
                    self.stack.remove(&launcher.root);
                }
            }
            TabKind::Chart | TabKind::Account => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::OverviewGenerations;

    #[test]
    fn overview_rebind_invalidates_the_previous_generation() {
        let mut generations = OverviewGenerations::default();
        let stale = generations.advance(7);
        let latest = generations.advance(7);
        assert!(!generations.is_current(7, stale));
        assert!(generations.is_current(7, latest));
        assert!(!generations.is_current(8, latest));
    }

    #[test]
    fn retiring_a_tab_cannot_revive_an_old_worker() {
        let mut generations = OverviewGenerations::default();
        let stale = generations.advance(7);
        generations.retire(7);
        assert!(!generations.is_current(7, stale));
        let latest = generations.advance(7);
        assert!(latest > stale);
        assert!(!generations.is_current(7, stale));
        assert!(generations.is_current(7, latest));
    }
}
