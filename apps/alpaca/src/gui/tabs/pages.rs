//! Lazy page builders for non-chart tabs.

use super::launcher::{self, Launcher};
use super::model::{Tab, TabKind};
use crate::gui::heatmap;
use crate::gui::news_ui;
use crate::gui::overview;
use crate::gui::screener_ui;
use crate::gui::watchlist::WatchCtx;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Stack};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Pages are built the first time their tab is shown and kept until it closes,
/// so hidden tabs cost nothing beyond their saved state.
pub(crate) struct TabPages {
    stack: Stack,
    ctx: WatchCtx,
    launcher: RefCell<Option<Launcher>>,
    heatmap: RefCell<Option<Rc<heatmap::HeatmapWindow>>>,
    screener: RefCell<Option<GtkBox>>,
    news: RefCell<Option<GtkBox>>,
    overviews: RefCell<HashMap<u64, GtkBox>>,
}

impl TabPages {
    pub(crate) fn new(stack: Stack, ctx: WatchCtx) -> Self {
        Self {
            stack,
            ctx,
            launcher: RefCell::new(None),
            heatmap: RefCell::new(None),
            screener: RefCell::new(None),
            news: RefCell::new(None),
            overviews: RefCell::new(HashMap::new()),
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

    pub(crate) fn news_page(&self) -> GtkBox {
        if let Some(page) = self.news.borrow().as_ref() {
            return page.clone();
        }
        let page = news_ui::build_panel(&self.ctx);
        self.stack.add_named(&page, Some("news"));
        *self.news.borrow_mut() = Some(page.clone());
        page
    }

    pub(crate) fn overview_page(
        &self,
        id: u64,
        symbol: &str,
        on_symbol: &Rc<dyn Fn(&str)>,
    ) -> GtkBox {
        if let Some(page) = self.overviews.borrow().get(&id) {
            return page.clone();
        }
        let page = overview::build_panel(&self.ctx, symbol, on_symbol);
        let name = format!("overview:{id}");
        self.stack.add_named(&page, Some(&name));
        self.overviews.borrow_mut().insert(id, page.clone());
        page
    }

    /// Drop a cached overview page so the next activation rebuilds it for a
    /// new symbol.
    pub(crate) fn drop_overview(&self, id: u64) {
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
                    screener_ui::close_panel();
                }
            }
            TabKind::News => {
                if let Some(page) = self.news.borrow_mut().take() {
                    self.stack.remove(&page);
                    news_ui::close_panel();
                }
            }
            TabKind::Overview => {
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
