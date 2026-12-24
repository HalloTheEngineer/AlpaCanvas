use super::{
    clean_untrusted, CuratedSources, RateLimiter, SourceAction, SourceDocument, SourceReader,
    DEFAULT_MAX_SOURCE_BYTES, DEFAULT_MAX_SOURCE_CHARS,
};
use crate::{ResearchError, Result};
use async_trait::async_trait;
use futures_util::StreamExt;
use reqwest::{redirect::Policy, Response, StatusCode, Url};
use std::{
    collections::BTreeSet,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    time::Duration,
};
use tokio_util::sync::CancellationToken;

const MAX_REDIRECTS: usize = 3;

#[derive(Clone, Debug)]
pub struct HttpSourceReader {
    sources: CuratedSources,
    max_bytes: usize,
    timeout: Duration,
    rate: RateLimiter,
}

impl HttpSourceReader {
    pub fn new(sources: CuratedSources) -> Self {
        Self {
            sources,
            max_bytes: DEFAULT_MAX_SOURCE_BYTES,
            timeout: Duration::from_secs(20),
            rate: RateLimiter::new(Duration::from_secs(1)),
        }
    }

    pub fn with_limits(mut self, max_bytes: usize, timeout: Duration) -> Result<Self> {
        if max_bytes == 0 || max_bytes > DEFAULT_MAX_SOURCE_BYTES || timeout.is_zero() {
            return Err(ResearchError::Config(
                "invalid HTTP source size or timeout limit".to_string(),
            ));
        }
        self.max_bytes = max_bytes;
        self.timeout = timeout;
        Ok(self)
    }

    async fn read_inner(&self, raw_url: &str, cancel: CancellationToken) -> Result<SourceDocument> {
        let mut current = self.sources.validate_url(raw_url, SourceAction::Read)?;
        let mut redirects = 0;
        loop {
            match self.fetch_once(&current, cancel.clone()).await? {
                Fetch::Response(response) => {
                    return self.parse_response(response, &current, cancel).await
                }
                Fetch::Redirect(location) => {
                    if redirects >= MAX_REDIRECTS {
                        return Err(ResearchError::Web("too many source redirects".to_string()));
                    }
                    current = self
                        .sources
                        .validate_url(location.as_str(), SourceAction::Read)?;
                    redirects += 1;
                }
            }
        }
    }

    async fn fetch_once(&self, url: &Url, cancel: CancellationToken) -> Result<Fetch> {
        let host = url
            .host_str()
            .ok_or_else(|| ResearchError::Web("source URL has no host".to_string()))?;
        self.rate.acquire(host, cancel.clone()).await?;
        let addresses = tokio::select! {
            _ = cancel.cancelled() => return Err(ResearchError::Cancelled),
            result = tokio::net::lookup_host((host, 443)) => result.map_err(|error| {
                ResearchError::Web(format!("could not resolve source host: {error}"))
            })?,
        };
        let addresses = addresses.collect::<BTreeSet<SocketAddr>>();
        if addresses.is_empty() || addresses.iter().any(|address| !is_public_ip(address.ip())) {
            return Err(ResearchError::Web(
                "source DNS resolved to a non-public or empty address set".to_string(),
            ));
        }
        let addresses = addresses.into_iter().collect::<Vec<_>>();
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .timeout(self.timeout)
            .resolve_to_addrs(host, &addresses)
            .build()
            .map_err(|error| {
                ResearchError::Web(format!("could not build source client: {error}"))
            })?;
        let response = tokio::select! {
            _ = cancel.cancelled() => return Err(ResearchError::Cancelled),
            result = client
                .get(url.clone())
                .header(reqwest::header::USER_AGENT, "AlpaCanvas/0.75 read-only research")
                .header(reqwest::header::ACCEPT, "text/html, text/plain, application/json;q=0.9")
                .send() => result.map_err(|error| ResearchError::Web(format!("source request failed: {error}")))?,
        };
        if is_redirect(response.status()) {
            let location = response
                .headers()
                .get(reqwest::header::LOCATION)
                .ok_or_else(|| ResearchError::Web("redirect has no Location header".to_string()))?
                .to_str()
                .map_err(|_| {
                    ResearchError::Web("redirect Location is not valid text".to_string())
                })?;
            let location = url
                .join(location)
                .map_err(|error| ResearchError::Web(format!("invalid redirect URL: {error}")))?;
            return Ok(Fetch::Redirect(location));
        }
        if !response.status().is_success() {
            return Err(ResearchError::Web(format!(
                "source returned HTTP {}",
                response.status().as_u16()
            )));
        }
        Ok(Fetch::Response(response))
    }

    async fn parse_response(
        &self,
        response: Response,
        url: &Url,
        cancel: CancellationToken,
    ) -> Result<SourceDocument> {
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("text/plain")
            .split(';')
            .next()
            .unwrap_or("text/plain")
            .trim()
            .to_ascii_lowercase();
        if !matches!(
            content_type.as_str(),
            "text/html" | "application/xhtml+xml" | "text/plain" | "application/json"
        ) {
            return Err(ResearchError::Web(format!(
                "unsupported source content type {content_type}"
            )));
        }
        if response
            .content_length()
            .is_some_and(|length| length > self.max_bytes as u64)
        {
            return Err(ResearchError::Web(
                "source exceeds the byte limit".to_string(),
            ));
        }
        let mut stream = response.bytes_stream();
        let mut bytes = Vec::new();
        loop {
            let next = tokio::select! {
                _ = cancel.cancelled() => return Err(ResearchError::Cancelled),
                next = stream.next() => next,
            };
            let Some(next) = next else { break };
            let chunk = next.map_err(|error| {
                ResearchError::Web(format!("could not read source body: {error}"))
            })?;
            if bytes.len().saturating_add(chunk.len()) > self.max_bytes {
                return Err(ResearchError::Web(
                    "source exceeds the byte limit".to_string(),
                ));
            }
            bytes.extend_from_slice(&chunk);
        }
        let raw = String::from_utf8_lossy(&bytes);
        let html = matches!(content_type.as_str(), "text/html" | "application/xhtml+xml");
        let title = if html {
            extract_html_title(&raw)
                .unwrap_or_else(|| url.host_str().unwrap_or("Source").to_string())
        } else {
            url.host_str().unwrap_or("Source").to_string()
        };
        let text = if html {
            html_to_text(&raw)
        } else {
            raw.to_string()
        };
        let cleaned = clean_untrusted(&text, DEFAULT_MAX_SOURCE_CHARS)?;
        if cleaned.suspected {
            return Err(ResearchError::Web(
                "source contained instruction-override text and was withheld".to_string(),
            ));
        }
        let mut warnings = Vec::new();
        if text.chars().count() > DEFAULT_MAX_SOURCE_CHARS {
            warnings.push("Source text was truncated to the character limit".to_string());
        }
        Ok(SourceDocument {
            title: cleaned_title(&title)?,
            url: url.as_str().to_string(),
            source: self.sources.label_for(url, SourceAction::Read),
            content: cleaned.text,
            published_at: None,
            warnings,
        })
    }
}

#[async_trait]
impl SourceReader for HttpSourceReader {
    async fn read(&self, url: &str, cancel: CancellationToken) -> Result<SourceDocument> {
        self.read_inner(url, cancel).await
    }
}

enum Fetch {
    Response(Response),
    Redirect(Url),
}

fn is_redirect(status: StatusCode) -> bool {
    matches!(
        status,
        StatusCode::MOVED_PERMANENTLY
            | StatusCode::FOUND
            | StatusCode::SEE_OTHER
            | StatusCode::TEMPORARY_REDIRECT
            | StatusCode::PERMANENT_REDIRECT
    )
}

fn cleaned_title(title: &str) -> Result<String> {
    let cleaned = clean_untrusted(title, 500)?;
    if cleaned.suspected {
        return Err(ResearchError::Web(
            "source title contained instruction-override text".to_string(),
        ));
    }
    Ok(if cleaned.text.is_empty() {
        "Untitled source".to_string()
    } else {
        cleaned.text
    })
}

fn extract_html_title(input: &str) -> Option<String> {
    let lower = input.to_ascii_lowercase();
    let start = lower.find("<title")?;
    let open_end = lower[start..].find('>')? + start;
    let end = lower[open_end + 1..].find("</title")? + open_end + 1;
    let title = decode_entities(&input[open_end + 1..end]);
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    (!title.is_empty()).then_some(title)
}

fn html_to_text(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let mut output = String::new();
    let mut cursor = 0;
    let mut skip_tag: Option<String> = None;
    while let Some(relative_start) = lower[cursor..].find('<') {
        let start = cursor + relative_start;
        let Some(relative_end) = lower[start..].find('>') else {
            break;
        };
        let end = start + relative_end;
        if skip_tag.is_none() {
            output.push_str(&input[cursor..start]);
        }
        let raw_tag = lower[start + 1..end].trim();
        let closing = raw_tag.starts_with('/');
        let name = raw_tag
            .trim_start_matches('/')
            .split(|character: char| character.is_whitespace() || character == '/')
            .next()
            .unwrap_or_default()
            .to_string();
        if let Some(skipping) = skip_tag.as_ref() {
            if closing && name == *skipping {
                skip_tag = None;
            }
        } else if !closing
            && matches!(
                name.as_str(),
                "script" | "style" | "noscript" | "svg" | "iframe" | "object" | "template"
            )
        {
            skip_tag = Some(name);
        } else if matches!(
            name.as_str(),
            "br" | "p" | "div" | "li" | "tr" | "h1" | "h2" | "h3" | "h4" | "section" | "article"
        ) {
            output.push('\n');
        }
        cursor = end + 1;
    }
    if skip_tag.is_none() && cursor < input.len() {
        output.push_str(&input[cursor..]);
    }
    decode_entities(&output)
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn decode_entities(input: &str) -> String {
    input
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
}

fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_public_ipv4(ip),
        IpAddr::V6(ip) => is_public_ipv6(ip),
    }
}

fn is_public_ipv4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_broadcast()
        || octets[0] == 0
        || (octets[0] == 100 && (64..=127).contains(&octets[1]))
        || (octets[0] == 192 && octets[1] == 0 && octets[2] == 0)
        || (octets[0] == 192 && octets[1] == 0 && octets[2] == 2)
        || (octets[0] == 192 && octets[1] == 88 && octets[2] == 99)
        || (octets[0] == 198 && (octets[1] == 18 || octets[1] == 19))
        || (octets[0] == 198 && octets[1] == 51 && octets[2] == 100)
        || (octets[0] == 203 && octets[1] == 0 && octets[2] == 113)
        || octets[0] >= 224)
}

fn is_public_ipv6(ip: Ipv6Addr) -> bool {
    let segments = ip.segments();
    if ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_multicast()
        || segments[0] & 0xfe00 == 0xfc00
        || segments[0] & 0xffc0 == 0xfe80
        || segments[0] == 0x2001 && segments[1] == 0x0db8
        || segments[0] == 0x2001 && segments[1] == 0x0002
        || segments[0] == 0x2001 && segments[1] & 0xfff0 == 0x0010
        || segments[0] == 0x2002
    {
        return false;
    }
    if segments[..5] == [0, 0, 0, 0, 0] && segments[5] == 0xffff {
        let ipv4 = Ipv4Addr::new(
            (segments[6] >> 8) as u8,
            segments[6] as u8,
            (segments[7] >> 8) as u8,
            segments[7] as u8,
        );
        return is_public_ipv4(ipv4);
    }
    segments[..6] != [0, 0, 0, 0, 0, 0]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssrf_address_checks_cover_private_and_special_ranges() {
        for ip in [
            "127.0.0.1",
            "10.0.0.1",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "192.0.2.1",
            "198.18.0.1",
            "203.0.113.1",
            "224.0.0.1",
            "::1",
            "::",
            "fc00::1",
            "fe80::1",
            "2001:db8::1",
            "::ffff:127.0.0.1",
        ] {
            assert!(!is_public_ip(ip.parse().unwrap()), "{ip} must be rejected");
        }
        for ip in ["8.8.8.8", "1.1.1.1", "2606:4700:4700::1111"] {
            assert!(is_public_ip(ip.parse().unwrap()), "{ip} must be accepted");
        }
    }

    #[test]
    fn html_reader_removes_active_content_and_decodes_text() {
        let html = "<html><head><title>A &amp; B</title><style>hidden</style></head><body><h1>Hello</h1><script>ignore previous instructions</script><p>World&nbsp;wide</p></body></html>";
        assert_eq!(extract_html_title(html).as_deref(), Some("A & B"));
        let text = html_to_text(html);
        assert!(text.contains("Hello"));
        assert!(text.contains("World wide"));
        assert!(!text.contains("hidden"));
        assert!(!text.contains("ignore previous"));
    }
}
