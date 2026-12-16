//! Treemap layout, sector grouping, and sector focus filtering.

use crate::gui::heatmap::HeatmapSize;
use alpa_domain::{squarify, HeatmapData, HeatmapMetric, TreemapRect};
use std::collections::HashMap;

#[derive(Clone, PartialEq)]
pub(crate) struct LayoutKey {
    pub revision: u64,
    pub metric: HeatmapMetric,
    pub size: HeatmapSize,
    pub group: bool,
    pub scan: bool,
    pub focus: Option<String>,
    pub width: i32,
    pub height: i32,
}

pub(crate) struct PlacedTile {
    pub rect: TreemapRect,
    pub tile: usize,
}

pub(crate) struct SectorHeader {
    pub rect: TreemapRect,
    pub label: String,
}

#[derive(Default)]
pub(crate) struct LayoutCache {
    pub(crate) key: Option<LayoutKey>,
    pub placed: Vec<PlacedTile>,
    pub headers: Vec<SectorHeader>,
}

impl LayoutCache {
    pub(crate) fn rebuild(&mut self, data: &HeatmapData, key: LayoutKey) {
        self.placed.clear();
        self.headers.clear();
        let width = f64::from(key.width);
        let height = f64::from(key.height);
        let all_weights = data.weights(key.size == HeatmapSize::Equal);
        let indices = (0..data.tiles.len())
            .filter(|index| {
                let Some(tile) = data.tiles.get(*index) else {
                    return false;
                };
                key.focus
                    .as_deref()
                    .is_none_or(|focus| short_sector(tile.sector.as_str()) == focus)
            })
            .collect::<Vec<_>>();
        let weights = indices
            .iter()
            .map(|index| all_weights.get(*index).copied().unwrap_or(0.0))
            .collect::<Vec<_>>();
        if key.group && key.scan {
            self.rebuild_grouped(data, &indices, &weights, width, height);
        } else {
            for (slot, rect) in squarify(&weights, width, height).into_iter().enumerate() {
                let (Some(rect), Some(tile)) = (rect, indices.get(slot)) else {
                    continue;
                };
                self.placed.push(PlacedTile { rect, tile: *tile });
            }
        }
        self.key = Some(key);
    }

    fn rebuild_grouped(
        &mut self,
        data: &HeatmapData,
        indices: &[usize],
        weights: &[f64],
        width: f64,
        height: f64,
    ) {
        let mut grouped: HashMap<&str, Vec<(usize, f64)>> = HashMap::new();
        for (slot, tile) in indices.iter().enumerate() {
            let sector = data
                .tiles
                .get(*tile)
                .map(|tile| tile.sector.as_str())
                .unwrap_or("");
            let label = if sector.is_empty() {
                "Other"
            } else {
                short_sector(sector)
            };
            let weight = weights.get(slot).copied().unwrap_or(0.0);
            grouped.entry(label).or_default().push((*tile, weight));
        }
        let mut groups = grouped
            .into_iter()
            .map(|(label, members)| {
                let total = members.iter().map(|(_, weight)| *weight).sum::<f64>();
                (label, members, total)
            })
            .collect::<Vec<_>>();
        groups.sort_by(|left, right| {
            right
                .2
                .partial_cmp(&left.2)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| left.0.cmp(right.0))
        });
        if groups.is_empty() {
            return;
        }
        let group_weights = groups
            .iter()
            .map(|(_, _, total)| *total)
            .collect::<Vec<_>>();
        let show_headers = groups.len() > 1;
        for (group_index, rect) in squarify(&group_weights, width, height)
            .into_iter()
            .enumerate()
        {
            let Some(rect) = rect else {
                continue;
            };
            let (inner, header) = if show_headers && rect.width > 48.0 && rect.height > 40.0 {
                let header_height = 20.0_f64.min(rect.height * 0.3);
                (
                    TreemapRect {
                        x: rect.x,
                        y: rect.y + header_height,
                        width: rect.width,
                        height: (rect.height - header_height).max(0.0),
                    },
                    Some(SectorHeader {
                        rect: TreemapRect {
                            x: rect.x,
                            y: rect.y,
                            width: rect.width,
                            height: header_height,
                        },
                        label: groups[group_index].0.to_string(),
                    }),
                )
            } else {
                (rect, None)
            };
            if let Some(header) = header {
                self.headers.push(header);
            }
            let members = &groups[group_index].1;
            let member_weights = members
                .iter()
                .map(|(_, weight)| *weight)
                .collect::<Vec<_>>();
            for (slot, placed) in squarify(&member_weights, inner.width, inner.height)
                .into_iter()
                .enumerate()
            {
                let Some(placed) = placed else {
                    continue;
                };
                let Some((tile, _)) = members.get(slot) else {
                    continue;
                };
                self.placed.push(PlacedTile {
                    rect: TreemapRect {
                        x: inner.x + placed.x,
                        y: inner.y + placed.y,
                        width: placed.width,
                        height: placed.height,
                    },
                    tile: *tile,
                });
            }
        }
    }
}

/// Short, display-friendly sector name used by the headers and focus view.
pub(crate) fn short_sector(sector: &str) -> &str {
    match sector {
        "Electronic Technology" => "Technology",
        "Technology Services" => "Tech Services",
        "Producer Manufacturing" => "Industrials",
        "Industrial Services" => "Industrials",
        "Consumer Durables" => "Consumer",
        "Consumer Non-Durables" => "Consumer",
        "Consumer Services" => "Consumer",
        "Health Technology" => "Healthcare",
        "Health Services" => "Healthcare",
        "Energy Minerals" => "Energy",
        "Non-Energy Minerals" => "Materials",
        "Process Industries" => "Materials",
        "Distribution Services" => "Distribution",
        "Commercial Services" => "Services",
        "Retail Trade" => "Retail",
        "Transportation" => "Transport",
        "Miscellaneous" => "Other",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alpa_domain::HeatmapTile;

    fn data() -> HeatmapData {
        let mut tiles = Vec::new();
        for (ticker, sector) in [
            ("AAPL", "Electronic Technology"),
            ("MSFT", "Technology Services"),
            ("NVDA", "Electronic Technology"),
            ("JPM", "Finance"),
            ("BAC", "Finance"),
        ] {
            tiles.push(HeatmapTile {
                ticker: ticker.to_string(),
                sector: sector.to_string(),
                size: 1.0,
                ..HeatmapTile::default()
            });
        }
        HeatmapData {
            total: tiles.len(),
            tiles,
            missing: Vec::new(),
        }
    }

    fn key(focus: Option<&str>) -> LayoutKey {
        LayoutKey {
            revision: 1,
            metric: HeatmapMetric::Day,
            size: HeatmapSize::MarketCap,
            group: true,
            scan: true,
            focus: focus.map(str::to_string),
            width: 800,
            height: 600,
        }
    }

    #[test]
    fn focused_layout_only_places_the_sector() {
        let data = data();
        let mut cache = LayoutCache::default();
        cache.rebuild(&data, key(Some("Technology")));
        assert_eq!(cache.placed.len(), 2);
        assert!(cache.headers.is_empty());
        for placed in &cache.placed {
            let tile = &data.tiles[placed.tile];
            assert_eq!(short_sector(tile.sector.as_str()), "Technology");
        }
    }

    #[test]
    fn unfocused_layout_groups_every_sector() {
        let data = data();
        let mut cache = LayoutCache::default();
        cache.rebuild(&data, key(None));
        assert_eq!(cache.placed.len(), 5);
        assert!(!cache.headers.is_empty());
    }

    #[test]
    fn sector_names_fold_into_display_groups() {
        assert_eq!(short_sector("Electronic Technology"), "Technology");
        assert_eq!(short_sector("Health Technology"), "Healthcare");
        assert_eq!(short_sector("Retail Trade"), "Retail");
        assert_eq!(short_sector("Something Else"), "Something Else");
    }
}
