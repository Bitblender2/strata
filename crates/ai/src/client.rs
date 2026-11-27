use std::io::{BufRead, BufReader};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use serde_json::{Value, json};

use crate::sse::SseAccumulator;

#[derive(Clone, Debug, PartialEq)]
pub struct ProviderConfig {
    pub base_url: String,
    pub model: String,
    pub temperature: f32,
    pub azure: bool,
    pub azure_api_version: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ChatMessage {
    System(String),
    User(String),
    Assistant { content: String, tool_calls: Vec<ToolCall> },
    Tool { call_id: String, content: String },
}

impl ChatMessage {
    fn to_json(&self) -> Value {
        match self {
            ChatMessage::System(content) => json!({"role": "system", "content": content}),
            ChatMessage::User(content) => json!({"role": "user", "content": content}),
            ChatMessage::Assistant { content, tool_calls } if tool_calls.is_empty() => {
                json!({"role": "assistant", "content": content})
            }
            ChatMessage::Assistant { content, tool_calls } => json!({
                "role": "assistant",
                "content": if content.is_empty() { Value::Null } else { Value::String(content.clone()) },
                "tool_calls": tool_calls.iter().map(|call| json!({
                    "id": call.id,
                    "type": "function",
                    "function": {"name": call.name, "arguments": call.arguments},
                })).collect::<Vec<_>>(),
            }),
            ChatMessage::Tool { call_id, content } => json!({"role": "tool", "tool_call_id": call_id, "content": content}),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatRequest {
    pub messages: Vec<ChatMessage>,
    pub tools: Vec<ToolDefinition>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamEvent {
    Text(String),
    ToolCallProgress { index: usize, name: String },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatResult {
    pub content: String,
    pub tool_calls: Vec<ToolCall>,
    pub finish_reason: Option<String>,
}

pub fn request_body(config: &ProviderConfig, request: &ChatRequest) -> Value {
    let mut body = json!({
        "model": config.model,
        "messages": request.messages.iter().map(ChatMessage::to_json).collect::<Vec<_>>(),
        "stream": true,
        "temperature": config.temperature,
    });
    if !request.tools.is_empty() {
        body["tools"] = request
            .tools
            .iter()
            .map(|tool| json!({"type": "function", "function": {"name": tool.name, "description": tool.description, "parameters": tool.parameters}}))
            .collect();
        body["tool_choice"] = json!("auto");
    }
    if config.azure {
        if let Some(map) = body.as_object_mut() {
            map.remove("model");
        }
    }
    body
}

fn endpoint(config: &ProviderConfig, path: &str) -> String {
    let base = config.base_url.trim().trim_end_matches('/');
    if config.azure {
        format!("{base}/{path}?api-version={}", config.azure_api_version.trim())
    } else {
        format!("{base}/{path}")
    }
}

fn agent() -> Result<ureq::Agent> {
    let connector = native_tls::TlsConnector::new().context("setting up TLS")?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(Arc::new(connector))
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(180))
        .build())
}

fn authorize(request: ureq::Request, config: &ProviderConfig, api_key: Option<&str>) -> ureq::Request {
    let request = request.set("HTTP-Referer", "https://github.com/Bitblender2/strata").set("X-Title", "Strata");
    match api_key.filter(|key| !key.is_empty()) {
        Some(key) if config.azure => request.set("api-key", key),
        Some(key) => request.set("Authorization", &format!("Bearer {key}")),
        None => request,
    }
}

fn describe_failure(error: ureq::Error) -> anyhow::Error {
    match error {
        ureq::Error::Status(code, response) => {
            let body = response.into_string().unwrap_or_default();
            let message = serde_json::from_str::<Value>(&body)
                .ok()
                .and_then(|value| {
                    value
                        .get("error")
                        .and_then(|error| error.get("message").and_then(Value::as_str).map(str::to_string).or_else(|| error.as_str().map(str::to_string)))
                })
                .unwrap_or_else(|| body.chars().take(300).collect());
            anyhow::anyhow!("The AI provider returned {code}: {message}")
        }
        ureq::Error::Transport(transport) => anyhow::anyhow!("Could not reach the AI provider: {transport}"),
    }
}

pub fn stream_chat(
    config: &ProviderConfig,
    api_key: Option<&str>,
    request: &ChatRequest,
    mut on_event: impl FnMut(StreamEvent) -> bool,
) -> Result<ChatResult> {
    if config.base_url.trim().is_empty() {
        bail!("Set the AI provider's base URL in AI Settings");
    }
    if config.model.trim().is_empty() && !config.azure {
        bail!("Choose a model in AI Settings");
    }
    let body = request_body(config, request);
    let response = authorize(agent()?.post(&endpoint(config, "chat/completions")), config, api_key)
        .set("Accept", "text/event-stream")
        .set("Content-Type", "application/json")
        .send_string(&body.to_string())
        .map_err(describe_failure)?;
    let is_stream = response.content_type().contains("event-stream");
    if !is_stream {
        let value: Value = serde_json::from_str(&response.into_string().context("reading the AI response")?).context("parsing the AI response")?;
        let mut accumulator = SseAccumulator::default();
        let events = accumulator.push_line(&format!("data: {value}")).map_err(anyhow::Error::msg)?;
        for event in events {
            on_event(event);
        }
        return Ok(accumulator.finish());
    }
    let mut accumulator = SseAccumulator::default();
    for line in BufReader::new(response.into_reader()).lines() {
        let line = line.context("reading the AI stream")?;
        for event in accumulator.push_line(&line).map_err(anyhow::Error::msg)? {
            if !on_event(event) {
                return Ok(accumulator.finish());
            }
        }
        if accumulator.is_done() {
            break;
        }
    }
    Ok(accumulator.finish())
}

pub fn list_models(config: &ProviderConfig, api_key: Option<&str>) -> Result<Vec<String>> {
    let response = authorize(agent()?.get(&endpoint(config, "models")), config, api_key)
        .call()
        .map_err(describe_failure)?;
    let value: Value = serde_json::from_str(&response.into_string().context("reading the model list")?).context("parsing the model list")?;
    let mut models: Vec<String> = value
        .get("data")
        .or_else(|| value.get("models"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("id").or_else(|| item.get("name")).and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    models.sort();
    Ok(models)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn config(base_url: String) -> ProviderConfig {
        ProviderConfig {
            base_url,
            model: "test-model".into(),
            temperature: 0.1,
            azure: false,
            azure_api_version: String::new(),
        }
    }

    fn serve_once(response: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/v1", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut received = Vec::new();
            let mut buffer = [0u8; 4096];
            loop {
                let read = socket.read(&mut buffer).unwrap();
                received.extend_from_slice(&buffer[..read]);
                let text = String::from_utf8_lossy(&received).to_string();
                if let Some(split) = text.find("\r\n\r\n") {
                    let length = text
                        .lines()
                        .find_map(|line| line.to_ascii_lowercase().strip_prefix("content-length:").map(|value| value.trim().parse::<usize>().unwrap_or(0)))
                        .unwrap_or(0);
                    if received.len() >= split + 4 + length {
                        break;
                    }
                }
                if read == 0 {
                    break;
                }
            }
            socket.write_all(response.as_bytes()).unwrap();
            String::from_utf8_lossy(&received).to_string()
        });
        (address, handle)
    }

    #[test]
    fn streams_from_an_openai_compatible_server() {
        let (address, server) = serve_once(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"SELECT\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\" 42;\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n",
        );
        let request = ChatRequest {
            messages: vec![ChatMessage::System("be brief".into()), ChatMessage::User("answer".into())],
            tools: vec![],
        };
        let mut seen = String::new();
        let result = stream_chat(&config(address), Some("sk-test"), &request, |event| {
            if let StreamEvent::Text(text) = event {
                seen.push_str(&text);
            }
            true
        })
        .unwrap();
        assert_eq!(result.content, "SELECT 42;");
        assert_eq!(seen, "SELECT 42;");
        let received = server.join().unwrap();
        assert!(received.starts_with("POST /v1/chat/completions"), "{received}");
        assert!(received.to_ascii_lowercase().contains("authorization: bearer sk-test"));
        assert!(received.contains("\"model\":\"test-model\""));
        assert!(received.contains("\"stream\":true"));
    }

    #[test]
    fn reports_http_errors_with_the_provider_message() {
        let (address, server) = serve_once(
            "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: 47\r\n\r\n{\"error\":{\"message\":\"Incorrect API key given\"}}",
        );
        let request = ChatRequest {
            messages: vec![ChatMessage::User("hi".into())],
            tools: vec![],
        };
        let error = stream_chat(&config(address), Some("bad"), &request, |_| true).unwrap_err();
        assert_eq!(format!("{error}"), "The AI provider returned 401: Incorrect API key given");
        server.join().unwrap();
    }

    #[test]
    fn talks_to_a_live_provider() {
        let (Ok(base_url), Ok(model), Ok(key)) = (
            std::env::var("STRATA_TEST_AI_BASE_URL"),
            std::env::var("STRATA_TEST_AI_MODEL"),
            std::env::var("STRATA_TEST_AI_KEY"),
        ) else {
            return;
        };
        let config = ProviderConfig {
            base_url,
            model,
            temperature: 0.0,
            azure: false,
            azure_api_version: String::new(),
        };
        let request = ChatRequest {
            messages: vec![
                ChatMessage::System("You write SQL. Put SQL in a ```sql block.".into()),
                ChatMessage::User("Write a query selecting the number 7 as answer.".into()),
            ],
            tools: vec![],
        };
        let mut chunks = 0;
        let result = stream_chat(&config, Some(&key), &request, |_| {
            chunks += 1;
            true
        })
        .unwrap();
        assert!(chunks > 0);
        assert!(result.content.contains('7'), "{}", result.content);
        assert!(!crate::extract_sql_blocks(&result.content).is_empty(), "{}", result.content);
        let models = list_models(&config, Some(&key)).unwrap();
        assert!(models.contains(&config.model), "{models:?}");
    }

    #[test]
    fn builds_tool_and_azure_requests() {
        let mut azure = config("https://res.openai.azure.com/openai/deployments/gpt/".into());
        azure.azure = true;
        azure.azure_api_version = "2024-10-21".into();
        assert_eq!(
            endpoint(&azure, "chat/completions"),
            "https://res.openai.azure.com/openai/deployments/gpt/chat/completions?api-version=2024-10-21"
        );
        let request = ChatRequest {
            messages: vec![
                ChatMessage::Assistant {
                    content: String::new(),
                    tool_calls: vec![ToolCall { id: "c1".into(), name: "list_tables".into(), arguments: "{}".into() }],
                },
                ChatMessage::Tool { call_id: "c1".into(), content: "[]".into() },
            ],
            tools: vec![ToolDefinition {
                name: "list_tables".into(),
                description: "List tables".into(),
                parameters: json!({"type": "object", "properties": {}}),
            }],
        };
        let body = request_body(&azure, &request);
        assert!(body.get("model").is_none());
        assert_eq!(body["tools"][0]["function"]["name"], "list_tables");
        assert_eq!(body["messages"][0]["tool_calls"][0]["id"], "c1");
        assert_eq!(body["messages"][1]["role"], "tool");
    }
}
