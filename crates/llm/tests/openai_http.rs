use alpa_llm::{
    LlmProvider, LlmRequest, Message, OpenAiConfig, OpenAiProvider, StreamEvent, ToolSpec,
};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use tokio_util::sync::CancellationToken;

async fn read_request(socket: &mut tokio::net::TcpStream) -> String {
    let mut data = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        let read = socket.read(&mut buffer).await.unwrap();
        if read == 0 {
            break;
        }
        data.extend_from_slice(&buffer[..read]);
        if let Some(header_end) = data.windows(4).position(|window| window == b"\r\n\r\n") {
            let body_start = header_end + 4;
            let headers = String::from_utf8_lossy(&data[..body_start]);
            let length = headers
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().ok())
                        .flatten()
                })
                .unwrap_or(0);
            if data.len() >= body_start + length {
                break;
            }
        }
    }
    String::from_utf8_lossy(&data).to_string()
}

async fn serve(
    responses: Vec<(u16, &'static str, &'static str)>,
) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let seen = requests.clone();
    tokio::spawn(async move {
        for (status, content_type, body) in responses {
            let (mut socket, _) = listener.accept().await.unwrap();
            let request = read_request(&mut socket).await;
            seen.lock().unwrap().push(request);
            let response = format!(
                "HTTP/1.1 {status} OK\r\ncontent-type: {content_type}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            socket.flush().await.unwrap();
        }
    });
    (format!("http://{address}/v1"), requests)
}

fn provider(base_url: String) -> OpenAiProvider {
    OpenAiProvider::new(
        OpenAiConfig::new(base_url, "configured-model", "secret-key")
            .unwrap()
            .with_timeout(std::time::Duration::from_secs(5)),
    )
    .unwrap()
}

fn request() -> LlmRequest {
    LlmRequest {
        model: Some("override-model".to_string()),
        messages: vec![Message::user("Research AAPL")],
        tools: vec![ToolSpec::new(
            "web_search",
            "Search curated sources",
            json!({"type": "object", "properties": {"query": {"type": "string"}}}),
        )],
        max_tokens: Some(100),
        temperature: Some(0.1),
        stream: false,
    }
}

#[tokio::test]
async fn models_and_chat_use_authentication_and_model_override() {
    let (base, requests) = serve(vec![
        (
            200,
            "application/json",
            r#"{"data":[{"id":"configured-model","owned_by":"test"},{"id":"override-model"}]}"#,
        ),
        (
            200,
            "application/json",
            r#"{"choices":[{"message":{"content":"done"},"finish_reason":"stop"}],"usage":{"prompt_tokens":4,"completion_tokens":2,"total_tokens":6}}"#,
        ),
    ])
    .await;
    let provider = provider(base);
    let models = provider
        .list_models(CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(models.len(), 2);
    assert_eq!(models[1].id, "override-model");

    let response = provider
        .complete(request(), CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(response.content, "done");
    assert_eq!(response.usage.total_tokens, Some(6));

    let requests = requests.lock().unwrap();
    assert!(requests[0].starts_with("GET /v1/models "));
    assert!(requests[1].starts_with("POST /v1/chat/completions "));
    for request in requests.iter() {
        assert!(
            request.contains("authorization: Bearer secret-key")
                || request.contains("Authorization: Bearer secret-key")
        );
    }
    let body = requests[1]
        .split_once("\r\n\r\n")
        .map(|(_, body)| body)
        .unwrap_or(&requests[1]);
    let body: Value = serde_json::from_str(body).unwrap();
    assert_eq!(body["model"], "override-model");
    assert_eq!(body["tools"][0]["function"]["name"], "web_search");
    assert_eq!(body["stream"], false);
}

#[tokio::test]
async fn local_provider_allows_model_discovery_without_authentication() {
    let (base, requests) = serve(vec![
        (
            200,
            "application/json",
            r#"{"data":[{"id":"local-model","owned_by":"fixture"}]}"#,
        ),
        (
            200,
            "application/json",
            r#"{"choices":[{"message":{"content":"local done"},"finish_reason":"stop"}]}"#,
        ),
    ])
    .await;
    let provider = OpenAiProvider::new(
        OpenAiConfig::new_with_optional_key(base, "", None)
            .unwrap()
            .with_timeout(std::time::Duration::from_secs(5)),
    )
    .unwrap();
    let models = provider
        .list_models(CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(models.len(), 1);
    assert_eq!(models[0].id, "local-model");
    let response = provider
        .complete(request(), CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(response.content, "local done");
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    for request in requests.iter() {
        assert!(!request.to_ascii_lowercase().contains("authorization:"));
    }
}

#[tokio::test]
async fn streaming_aggregates_content_usage_and_events() {
    let body = concat!(
        "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}\n\n",
        "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":2,\"total_tokens\":5}}\n\n",
        "data: [DONE]\n\n"
    );
    let (base, requests) = serve(vec![(200, "text/event-stream", body)]).await;
    let provider = provider(base);
    let (sender, receiver) = async_channel::unbounded();
    let response = provider
        .stream(request(), CancellationToken::new(), sender)
        .await
        .unwrap();
    assert_eq!(response.content, "Hello");
    assert_eq!(response.usage.total_tokens, Some(5));
    assert!(response.metrics.ttft_ms.is_some());

    let mut events = Vec::new();
    while let Ok(event) = receiver.try_recv() {
        events.push(event);
    }
    assert!(events.iter().any(|event| matches!(
        event,
        StreamEvent::Delta { text } if text == "Hel"
    )));
    assert!(events
        .iter()
        .any(|event| matches!(event, StreamEvent::Done)));
    let request = requests.lock().unwrap()[0].clone();
    assert!(request.contains("\"stream\":true"));
}

#[tokio::test]
async fn http_errors_redact_the_api_key() {
    let (base, _) = serve(vec![(
        401,
        "application/json",
        r#"{"error":"secret-key must not leak"}"#,
    )])
    .await;
    let error = provider(base)
        .complete(request(), CancellationToken::new())
        .await
        .unwrap_err()
        .to_string();
    assert!(!error.contains("secret-key"));
    assert!(error.contains("[REDACTED]"));
}
