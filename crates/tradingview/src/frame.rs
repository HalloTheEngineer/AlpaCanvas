//! Socket.IO-style frame codec used by the TradingView data socket.
//!
//! A frame is `~m~<length>~m~<payload>`, where `length` counts UTF-16 code
//! units (JavaScript `String.length`), not bytes. Multiple frames can be
//! concatenated into one websocket message.

use crate::error::{Result, TvError};

pub const MARKER: &str = "~m~";
pub const JSON_PREFIX: &str = "~j~";
pub const HEARTBEAT_PREFIX: &str = "~h~";

pub fn encode(payload: &str) -> String {
    let length = payload.encode_utf16().count();
    format!("{MARKER}{length}{MARKER}{payload}")
}

pub fn decode(input: &str) -> Result<Vec<String>> {
    let mut frames = Vec::new();
    let mut offset = 0;
    while offset < input.len() {
        if !input[offset..].starts_with(MARKER) {
            return Err(TvError::Frame(format!(
                "expected frame marker at byte {offset}"
            )));
        }
        let length_start = offset + MARKER.len();
        let length_end = input[length_start..]
            .find(MARKER)
            .map(|index| length_start + index)
            .ok_or_else(|| TvError::Frame("missing frame length terminator".to_string()))?;
        let length: usize = input[length_start..length_end]
            .parse()
            .map_err(|_| TvError::Frame("invalid frame length".to_string()))?;
        let payload_start = length_end + MARKER.len();
        let payload_end = payload_end(input, payload_start, length)?;
        frames.push(input[payload_start..payload_end].to_string());
        offset = payload_end;
    }
    Ok(frames)
}

/// Find the byte offset after exactly `units` UTF-16 code units.
fn payload_end(input: &str, start: usize, units: usize) -> Result<usize> {
    let mut count = 0;
    for (relative, character) in input[start..].char_indices() {
        if count == units {
            return Ok(start + relative);
        }
        count += character.len_utf16();
        if count > units {
            return Err(TvError::Frame(
                "frame length splits a character".to_string(),
            ));
        }
    }
    if count == units {
        Ok(input.len())
    } else {
        Err(TvError::Frame("frame payload is truncated".to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_plain_json() {
        let payload = r#"{"m":"set_locale","p":["en","US"]}"#;
        let encoded = encode(payload);
        assert_eq!(encoded, format!("~m~{0}~m~{payload}", payload.len()));
        assert_eq!(decode(&encoded).unwrap(), vec![payload.to_string()]);
    }

    #[test]
    fn length_counts_utf16_units() {
        let payload = "BTC \u{1F680}";
        assert_eq!(payload.len(), 8);
        assert_eq!(payload.encode_utf16().count(), 6);
        let encoded = encode(payload);
        assert!(encoded.starts_with("~m~6~m~"));
        assert_eq!(decode(&encoded).unwrap(), vec![payload.to_string()]);
    }

    #[test]
    fn decodes_concatenated_frames_and_heartbeats() {
        let input = format!("{}{}", encode("~h~4"), encode(r#"{"session_id":"abc"}"#));
        assert_eq!(
            decode(&input).unwrap(),
            vec!["~h~4".to_string(), r#"{"session_id":"abc"}"#.to_string()]
        );
    }

    #[test]
    fn rejects_truncated_or_malformed_frames() {
        assert!(decode("~m~5~m~abc").is_err());
        assert!(decode("nope").is_err());
        assert!(decode("~m~x~m~abc").is_err());
        assert!(decode("~m~1~m~\u{1F680}").is_err());
    }
}
