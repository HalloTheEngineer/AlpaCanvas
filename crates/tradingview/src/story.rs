//! TradingView story bodies rendered from the page's embedded article AST.
//!
//! Story pages ship a typed `ast_description` document inside their init data.
//! TradingView's own clients render those nodes natively; this module turns the
//! same public payload into the provider-neutral blocks used by AlpaCanvas.

use crate::auth::USER_AGENT;
use crate::error::{Result, TvError};
use alpa_domain::{NewsBlock, NewsBody, NewsSpan, NewsTable};
use serde_json::Value;
use std::time::Duration;

const STORY_TIMEOUT: Duration = Duration::from_secs(20);
const STORY_LIMIT: usize = 4 * 1024 * 1024;

/// A parsed TradingView story page.
#[derive(Clone, Debug)]
pub struct NewsStory {
    pub body: NewsBody,
    pub image_url: Option<String>,
    pub paywall: bool,
}

/// Fetch and parse a TradingView story page.
pub async fn story(url: &str) -> Result<NewsStory> {
    let client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(STORY_TIMEOUT)
        .build()?;
    let response = client
        .get(url)
        .header(reqwest::header::ORIGIN, "https://www.tradingview.com")
        .header(
            reqwest::header::REFERER,
            "https://www.tradingview.com/news/",
        )
        .header(reqwest::header::ACCEPT, "text/html")
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(TvError::Protocol(format!(
            "story HTTP {}",
            response.status().as_u16()
        )));
    }
    let bytes = response.bytes().await?;
    if bytes.len() > STORY_LIMIT {
        return Err(TvError::Protocol("story response too large".to_string()));
    }
    let html = String::from_utf8_lossy(&bytes);
    parse_story(&html).ok_or_else(|| TvError::Protocol("story body not found".to_string()))
}

/// Parse a story page already held in memory.
pub fn parse_story(html: &str) -> Option<NewsStory> {
    let story = init_story(html)?;
    let body = parse_body(story.get("ast_description")?);
    if body.is_empty() {
        return None;
    }
    let image_url = story
        .get("image")
        .or_else(|| story.get("image_url"))
        .and_then(Value::as_str)
        .filter(|url| usable_image(url))
        .map(str::to_string)
        .or_else(|| meta_image(html));
    let paywall = story
        .get("paywall")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Some(NewsStory {
        body,
        image_url,
        paywall,
    })
}

fn init_story(html: &str) -> Option<Value> {
    // The page embeds several init-data scripts; the article lives in the one
    // whose payload contains a `story` object with `ast_description`.
    let marker = "<script type=\"application/prs.init-data+json\">";
    let mut rest = html;
    while let Some(start) = rest.find(marker) {
        rest = &rest[start + marker.len()..];
        let Some(end) = rest.find("</script>") else {
            break;
        };
        let payload = &rest[..end];
        rest = &rest[end + 9..];
        let Ok(value) = serde_json::from_str::<Value>(payload) else {
            continue;
        };
        if let Some(story) = find_story(&value) {
            return Some(story.clone());
        }
    }
    None
}

fn find_story(value: &Value) -> Option<&Value> {
    if let Some(story) = value.get("story") {
        if story.get("ast_description").is_some() {
            return Some(story);
        }
    }
    match value {
        Value::Object(map) => map.values().find_map(find_story),
        Value::Array(items) => items.iter().find_map(find_story),
        _ => None,
    }
}

fn usable_image(url: &str) -> bool {
    url.starts_with("http") && !url.contains("/illustrations/news-story")
}

fn meta_image(html: &str) -> Option<String> {
    let marker = "property=\"og:image\"";
    let start = html.find(marker)?;
    let rest = &html[start..];
    let content = rest.find("content=\"")?;
    let rest = &rest[content + 9..];
    let end = rest.find('"')?;
    let url = rest[..end].replace("&amp;", "&");
    usable_image(&url).then_some(url)
}

fn parse_body(value: &Value) -> NewsBody {
    let nodes = value
        .get("children")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    NewsBody {
        blocks: parse_blocks(nodes),
    }
}

fn parse_blocks(nodes: &[Value]) -> Vec<NewsBlock> {
    let mut blocks = Vec::new();
    for node in nodes {
        if let Some(block) = parse_block(node) {
            blocks.push(block);
        }
    }
    blocks
}

fn parse_block(node: &Value) -> Option<NewsBlock> {
    let kind = node.get("type").and_then(Value::as_str).unwrap_or_default();
    match kind {
        "p" => Some(NewsBlock::Paragraph {
            spans: spans(node, Style::default()),
        }),
        "b" | "i" | "url" | "symbol" => {
            let spans = spans(node, Style::default());
            (!spans.is_empty()).then_some(NewsBlock::Paragraph { spans })
        }
        "disclaimer" => Some(NewsBlock::Disclaimer {
            spans: spans(node, Style::default()),
        }),
        "table" => parse_table(node),
        "table-body" => {
            let rows: Vec<Vec<Vec<NewsSpan>>> = node
                .get("children")
                .and_then(Value::as_array)
                .map(|rows| {
                    rows.iter()
                        .filter_map(|row| parse_row(row).map(|(cells, _)| cells))
                        .collect()
                })
                .unwrap_or_default();
            (!rows.is_empty()).then_some(NewsBlock::Table {
                table: NewsTable {
                    header: false,
                    rows,
                },
            })
        }
        "root" => {
            let blocks = parse_blocks(
                node.get("children")
                    .and_then(Value::as_array)
                    .map(Vec::as_slice)
                    .unwrap_or_default(),
            );
            // A nested root is flattened by the caller. Returning the first
            // block keeps unknown roots from disappearing altogether.
            blocks.into_iter().next()
        }
        _ => {
            let nodes = node.get("children").and_then(Value::as_array);
            if let Some(nodes) = nodes {
                let spans = spans_from_nodes(nodes, Style::default());
                return (!spans.is_empty()).then_some(NewsBlock::Paragraph { spans });
            }
            let text = node.as_str()?.trim();
            (!text.is_empty()).then_some(NewsBlock::Paragraph {
                spans: vec![NewsSpan::text(text)],
            })
        }
    }
}

fn parse_table(node: &Value) -> Option<NewsBlock> {
    let mut rows = Vec::new();
    let mut header = false;
    let children = node.get("children").and_then(Value::as_array)?;
    for child in children {
        let kind = child
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if kind == "table-body" {
            if let Some(body) = child.get("children").and_then(Value::as_array) {
                for row in body {
                    if let Some((cells, is_header)) = parse_row(row) {
                        header |= is_header;
                        rows.push(cells);
                    }
                }
            }
        } else if let Some((cells, is_header)) = parse_row(child) {
            header |= is_header;
            rows.push(cells);
        }
    }
    (!rows.is_empty()).then_some(NewsBlock::Table {
        table: NewsTable { header, rows },
    })
}

fn parse_row(node: &Value) -> Option<(Vec<Vec<NewsSpan>>, bool)> {
    let cells = node.get("children").and_then(Value::as_array)?;
    let mut out = Vec::new();
    let mut header = false;
    for cell in cells {
        let kind = cell.get("type").and_then(Value::as_str).unwrap_or_default();
        if kind != "table-data-cell" && kind != "table-header-cell" {
            continue;
        }
        header |= kind == "table-header-cell";
        out.push(spans(cell, Style::default()));
    }
    (!out.is_empty()).then_some((out, header))
}

#[derive(Clone, Copy, Default)]
struct Style {
    bold: bool,
    italic: bool,
}

fn spans(node: &Value, style: Style) -> Vec<NewsSpan> {
    node.get("children")
        .and_then(Value::as_array)
        .map(|nodes| spans_from_nodes(nodes, style))
        .unwrap_or_default()
}

fn spans_from_nodes(nodes: &[Value], style: Style) -> Vec<NewsSpan> {
    let mut out = Vec::new();
    for node in nodes {
        match node {
            Value::String(text) => push_text(&mut out, text, style),
            Value::Number(number) => push_text(&mut out, &number.to_string(), style),
            Value::Object(_) => {
                let kind = node.get("type").and_then(Value::as_str).unwrap_or_default();
                let mut nested = style;
                match kind {
                    "b" => nested.bold = true,
                    "i" => nested.italic = true,
                    "url" => {
                        let params = node.get("params").and_then(Value::as_object);
                        let url = params
                            .and_then(|params| params.get("url"))
                            .and_then(Value::as_str)
                            .unwrap_or_default();
                        let text = params
                            .and_then(|params| params.get("linkText"))
                            .and_then(Value::as_str)
                            .unwrap_or(url);
                        if !text.is_empty() {
                            out.push(
                                NewsSpan::link(text, url)
                                    .with_bold(style.bold)
                                    .with_italic(style.italic),
                            );
                        }
                        continue;
                    }
                    "symbol" => {
                        let params = node.get("params").and_then(Value::as_object);
                        let text = params
                            .and_then(|params| params.get("text"))
                            .or_else(|| params.and_then(|params| params.get("symbol")))
                            .and_then(Value::as_str)
                            .unwrap_or_default();
                        if !text.is_empty() {
                            out.push(NewsSpan::symbol(text));
                        }
                        continue;
                    }
                    _ => {}
                }
                let children = node.get("children").and_then(Value::as_array);
                if let Some(children) = children {
                    out.extend(spans_from_nodes(children, nested));
                }
            }
            _ => {}
        }
    }
    out
}

fn push_text(out: &mut Vec<NewsSpan>, text: &str, style: Style) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = out.last_mut() {
        if last.url.is_none()
            && !last.symbol
            && last.bold == style.bold
            && last.italic == style.italic
        {
            last.text.push_str(text);
            return;
        }
    }
    out.push(
        NewsSpan::text(text)
            .with_bold(style.bold)
            .with_italic(style.italic),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(ast: Value) -> String {
        let story = serde_json::json!({
            "XX": {"story": {
                "paywall": false,
                "ast_description": ast,
            }}
        });
        format!(
            "<html><script type=\"application/prs.init-data+json\">{{}}</script>\
             <script type=\"application/prs.init-data+json\">{story}</script></html>"
        )
    }

    #[test]
    fn parses_paragraphs_links_symbols_and_tables() {
        let html = page(serde_json::json!({
            "type": "root",
            "children": [
                {"type": "p", "children": [
                    "Hello ",
                    {"type": "b", "children": ["bold"]},
                    {"type": "url", "params": {"url": "https://example.com", "linkText": "link"}},
                    {"type": "symbol", "params": {"symbol": "NASDAQ:AAPL", "text": "AAPL"}}
                ]},
                {"type": "table", "children": [
                    {"type": "table-row", "children": [
                        {"type": "table-header-cell", "children": ["A"]},
                        {"type": "table-header-cell", "children": ["B"]}
                    ]},
                    {"type": "table-row", "children": [
                        {"type": "table-data-cell", "children": ["1"]},
                        {"type": "table-data-cell", "children": ["2"]}
                    ]}
                ]}
            ]
        }));
        let story = parse_story(&html).expect("story");
        assert_eq!(story.body.blocks.len(), 2);
        let NewsBlock::Paragraph { spans } = &story.body.blocks[0] else {
            panic!("paragraph");
        };
        assert!(spans.iter().any(|span| span.bold && span.text == "bold"));
        assert!(spans
            .iter()
            .any(|span| span.url.as_deref() == Some("https://example.com")));
        assert!(spans.iter().any(|span| span.symbol && span.text == "AAPL"));
        let NewsBlock::Table { table } = &story.body.blocks[1] else {
            panic!("table");
        };
        assert!(table.header);
        assert_eq!(table.rows.len(), 2);
    }

    #[test]
    fn ignores_pages_without_an_article_ast() {
        assert!(parse_story("<html>no story</html>").is_none());
    }
}
