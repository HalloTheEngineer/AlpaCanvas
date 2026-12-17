//! Structured article bodies for the native news reader.
//!
//! Providers that expose a typed article document (TradingView does) and the
//! generic Readability extractor both normalize into these blocks. The GUI
//! renders them with native GTK widgets; the embedded browser remains a
//! fallback for pages that cannot be extracted.

use serde::{Deserialize, Serialize};

/// One parsed article body.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NewsBody {
    #[serde(default)]
    pub blocks: Vec<NewsBlock>,
}

impl NewsBody {
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    /// Flatten the body to plain text, used by tests and fallbacks.
    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        for block in &self.blocks {
            match block {
                NewsBlock::Paragraph { spans }
                | NewsBlock::Heading { spans, .. }
                | NewsBlock::Quote { spans }
                | NewsBlock::Disclaimer { spans } => push_spans(&mut out, spans),
                NewsBlock::List { items, .. } => {
                    for item in items {
                        push_spans(&mut out, item);
                    }
                }
                NewsBlock::Table { table } => {
                    for row in &table.rows {
                        for cell in row {
                            push_inline(&mut out, cell);
                            out.push(' ');
                        }
                        out.push('\n');
                    }
                }
                NewsBlock::Image { caption, .. } => {
                    if let Some(caption) = caption {
                        out.push_str(caption);
                        out.push('\n');
                    }
                }
            }
        }
        out.trim().to_string()
    }

    /// Build a simple paragraph body from a provider summary.
    pub fn from_text(text: &str) -> Self {
        let blocks = text
            .split('\n')
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| NewsBlock::Paragraph {
                spans: vec![NewsSpan::text(line)],
            })
            .collect();
        Self { blocks }
    }
}

fn push_spans(out: &mut String, spans: &[NewsSpan]) {
    push_inline(out, spans);
    out.push('\n');
}

fn push_inline(out: &mut String, spans: &[NewsSpan]) {
    for span in spans {
        out.push_str(&span.text);
    }
}

/// Block-level article content.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NewsBlock {
    Paragraph {
        spans: Vec<NewsSpan>,
    },
    Heading {
        level: u8,
        spans: Vec<NewsSpan>,
    },
    List {
        ordered: bool,
        items: Vec<Vec<NewsSpan>>,
    },
    Quote {
        spans: Vec<NewsSpan>,
    },
    Table {
        table: NewsTable,
    },
    Disclaimer {
        spans: Vec<NewsSpan>,
    },
    Image {
        url: String,
        caption: Option<String>,
    },
}

/// A table inside an article. The first row may be a header row.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NewsTable {
    #[serde(default)]
    pub header: bool,
    pub rows: Vec<Vec<Vec<NewsSpan>>>,
}

/// Inline text with optional emphasis, a link, or a ticker symbol.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NewsSpan {
    pub text: String,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub symbol: bool,
}

impl NewsSpan {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    pub fn link(text: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            url: Some(url.into()),
            ..Self::default()
        }
    }

    pub fn symbol(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            symbol: true,
            ..Self::default()
        }
    }

    pub fn with_bold(mut self, bold: bool) -> Self {
        self.bold = bold;
        self
    }

    pub fn with_italic(mut self, italic: bool) -> Self {
        self.italic = italic;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_keeps_paragraph_and_table_content() {
        let body = NewsBody {
            blocks: vec![
                NewsBlock::Paragraph {
                    spans: vec![NewsSpan::text("Hello "), NewsSpan::text("world")],
                },
                NewsBlock::Table {
                    table: NewsTable {
                        header: true,
                        rows: vec![vec![vec![NewsSpan::text("A")], vec![NewsSpan::text("B")]]],
                    },
                },
            ],
        };
        let text = body.plain_text();
        assert!(text.contains("Hello world"));
        assert!(text.contains("A B"));
    }

    #[test]
    fn from_text_splits_blank_lines() {
        let body = NewsBody::from_text("one\n\ntwo \n");
        assert_eq!(body.blocks.len(), 2);
        assert_eq!(body.plain_text(), "one\ntwo");
    }
}
