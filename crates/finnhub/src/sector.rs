//! Map Finnhub industry labels onto the screener's sector vocabulary.

use alpa_domain::SECTORS;

/// Turn a Finnhub industry into one of the screener sectors.
///
/// Known labels are normalized so a saved sector filter keeps working when
/// the fundamentals source changes. Unknown labels pass through untouched so
/// the UI can still show them; blank labels return `None`.
pub fn canonical(industry: Option<&str>) -> Option<String> {
    let raw = industry?.trim();
    if raw.is_empty() {
        return None;
    }
    if let Some(exact) = SECTORS.iter().find(|sector| {
        !sector.eq_ignore_ascii_case("Any sector") && sector.eq_ignore_ascii_case(raw)
    }) {
        return Some((*exact).to_string());
    }
    let needle = raw.to_ascii_lowercase();
    let target = KEYWORDS
        .iter()
        .find(|(keyword, _)| needle.contains(keyword))
        .map(|(_, target)| *target);
    Some(target.unwrap_or(raw).to_string())
}

/// Longest and most specific matches come first.
const KEYWORDS: [(&str, &str); 48] = [
    ("semiconductor", "Electronic Technology"),
    ("electronic", "Electronic Technology"),
    ("software", "Technology Services"),
    ("technology", "Technology Services"),
    ("communication", "Communications"),
    ("telecom", "Communications"),
    ("media", "Communications"),
    ("bank", "Finance"),
    ("financial", "Finance"),
    ("insurance", "Finance"),
    ("real estate", "Finance"),
    ("pharmaceutic", "Health Technology"),
    ("biotech", "Health Technology"),
    ("medical device", "Health Technology"),
    ("health care", "Health Technology"),
    ("healthcare", "Health Technology"),
    ("health service", "Health Services"),
    ("retail", "Retail Trade"),
    ("energy", "Energy Minerals"),
    ("utilit", "Utilities"),
    ("chemical", "Process Industries"),
    ("material", "Process Industries"),
    ("packaging", "Process Industries"),
    ("paper", "Process Industries"),
    ("machinery", "Producer Manufacturing"),
    ("industrial service", "Industrial Services"),
    ("industrial", "Producer Manufacturing"),
    ("aerospace", "Producer Manufacturing"),
    ("defense", "Producer Manufacturing"),
    ("automobile", "Consumer Durables"),
    ("auto", "Consumer Durables"),
    ("food", "Consumer Non-Durables"),
    ("beverage", "Consumer Non-Durables"),
    ("tobacco", "Consumer Non-Durables"),
    ("household", "Consumer Non-Durables"),
    ("consumer product", "Consumer Non-Durables"),
    ("consumer service", "Consumer Services"),
    ("leisure", "Consumer Services"),
    ("hotel", "Consumer Services"),
    ("restaurant", "Consumer Services"),
    ("metal", "Non-Energy Minerals"),
    ("mining", "Non-Energy Minerals"),
    ("gold", "Non-Energy Minerals"),
    ("transport", "Transportation"),
    ("airline", "Transportation"),
    ("railroad", "Transportation"),
    ("truck", "Transportation"),
    ("misc", "Miscellaneous"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observed_finnhub_industries_map_to_screener_sectors() {
        for (industry, expected) in [
            ("Technology", "Technology Services"),
            ("Semiconductors", "Electronic Technology"),
            ("Banking", "Finance"),
            ("Financial Services", "Finance"),
            ("Energy", "Energy Minerals"),
            ("Pharmaceuticals", "Health Technology"),
            ("Retail", "Retail Trade"),
            ("Machinery", "Producer Manufacturing"),
            ("Utilities", "Utilities"),
            ("Chemicals", "Process Industries"),
            ("Automobiles", "Consumer Durables"),
            ("Transportation", "Transportation"),
            ("Commercial Services", "Commercial Services"),
            ("Insurance", "Finance"),
            ("Real Estate", "Finance"),
            ("Beverages", "Consumer Non-Durables"),
            ("Media", "Communications"),
            ("Metals & Mining", "Non-Energy Minerals"),
        ] {
            assert_eq!(
                canonical(Some(industry)).as_deref(),
                Some(expected),
                "{industry}"
            );
        }
    }

    #[test]
    fn canonical_sectors_round_trip_and_unknown_labels_pass_through() {
        for sector in SECTORS.iter().skip(1) {
            assert_eq!(
                canonical(Some(sector)).as_deref(),
                Some(*sector),
                "{sector}"
            );
        }
        assert_eq!(
            canonical(Some("Conglomerates")).as_deref(),
            Some("Conglomerates")
        );
        assert_eq!(canonical(Some("   ")), None);
        assert_eq!(canonical(None), None);
    }

    #[test]
    fn mapping_is_case_insensitive() {
        assert_eq!(
            canonical(Some("TECHNOLOGY")).as_deref(),
            Some("Technology Services")
        );
        assert_eq!(canonical(Some("banking")).as_deref(), Some("Finance"));
        assert_eq!(canonical(Some("finance")).as_deref(), Some("Finance"));
    }
}
