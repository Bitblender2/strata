use serde_json::Value;

use crate::client::{ChatResult, StreamEvent, ToolCall};

#[derive(Default)]
pub struct SseAccumulator {
    content: String,
    tool_calls: Vec<ToolCall>,
    finish_reason: Option<String>,
    done: bool,
}

impl SseAccumulator {
    pub fn is_done(&self) -> bool {
        self.done
    }

    pub fn push_line(&mut self, line: &str) -> Result<Vec<StreamEvent>, String> {
        let Some(data) = line.strip_prefix("data:").map(str::trim) else {
            return Ok(Vec::new());
        };
        if data == "[DONE]" {
            self.done = true;
            return Ok(Vec::new());
        }
        if data.is_empty() {
            return Ok(Vec::new());
        }
        let chunk: Value = serde_json::from_str(data).map_err(|error| format!("Unreadable stream chunk: {error}"))?;
        if let Some(message) = chunk.get("error").and_then(|error| error.get("message").and_then(Value::as_str).or_else(|| error.as_str())) {
            return Err(message.to_string());
        }
        let mut events = Vec::new();
        let Some(choice) = chunk.get("choices").and_then(Value::as_array).and_then(|choices| choices.first()) else {
            return Ok(events);
        };
        if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
            self.finish_reason = Some(reason.to_string());
        }
        let delta = choice.get("delta").or_else(|| choice.get("message"));
        if let Some(text) = delta.and_then(|delta| delta.get("content")).and_then(Value::as_str).filter(|text| !text.is_empty()) {
            self.content.push_str(text);
            events.push(StreamEvent::Text(text.to_string()));
        }
        if let Some(calls) = delta.and_then(|delta| delta.get("tool_calls")).and_then(Value::as_array) {
            for call in calls {
                let index = call.get("index").and_then(Value::as_u64).map_or(self.tool_calls.len(), |index| index as usize);
                while self.tool_calls.len() <= index {
                    self.tool_calls.push(ToolCall::default());
                }
                let entry = &mut self.tool_calls[index];
                if let Some(id) = call.get("id").and_then(Value::as_str) {
                    entry.id = id.to_string();
                }
                if let Some(function) = call.get("function") {
                    if let Some(name) = function.get("name").and_then(Value::as_str) {
                        entry.name.push_str(name);
                    }
                    if let Some(arguments) = function.get("arguments").and_then(Value::as_str) {
                        entry.arguments.push_str(arguments);
                    }
                }
                events.push(StreamEvent::ToolCallProgress { index, name: entry.name.clone() });
            }
        }
        Ok(events)
    }

    pub fn finish(self) -> ChatResult {
        ChatResult {
            content: self.content,
            tool_calls: self.tool_calls.into_iter().filter(|call| !call.name.is_empty()).collect(),
            finish_reason: self.finish_reason,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accumulates_text_deltas() {
        let mut stream = SseAccumulator::default();
        let lines = [
            r#"data: {"choices":[{"delta":{"role":"assistant","content":""}}]}"#,
            r#"data: {"choices":[{"delta":{"content":"SELECT "}}]}"#,
            ": keep-alive",
            r#"data: {"choices":[{"delta":{"content":"1;"},"finish_reason":"stop"}]}"#,
            "data: [DONE]",
        ];
        let mut texts = Vec::new();
        for line in lines {
            for event in stream.push_line(line).unwrap() {
                if let StreamEvent::Text(text) = event {
                    texts.push(text);
                }
            }
        }
        assert!(stream.is_done());
        assert_eq!(texts, vec!["SELECT ", "1;"]);
        let result = stream.finish();
        assert_eq!(result.content, "SELECT 1;");
        assert_eq!(result.finish_reason.as_deref(), Some("stop"));
    }

    #[test]
    fn assembles_streamed_tool_calls() {
        let mut stream = SseAccumulator::default();
        for line in [
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","function":{"name":"describe_table","arguments":""}}]}}]}"#,
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"table\":"}}]}}]}"#,
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"users\"}"}}]},"finish_reason":"tool_calls"}]}"#,
        ] {
            stream.push_line(line).unwrap();
        }
        let result = stream.finish();
        assert_eq!(result.tool_calls.len(), 1);
        assert_eq!(result.tool_calls[0].id, "call_1");
        assert_eq!(result.tool_calls[0].name, "describe_table");
        assert_eq!(result.tool_calls[0].arguments, r#"{"table":"users"}"#);
    }

    #[test]
    fn surfaces_provider_errors() {
        let mut stream = SseAccumulator::default();
        let error = stream.push_line(r#"data: {"error":{"message":"Rate limit reached"}}"#).unwrap_err();
        assert_eq!(error, "Rate limit reached");
    }
}
