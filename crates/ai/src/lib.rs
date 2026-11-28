mod client;
mod context;
mod preset;
mod prompts;
mod sse;

pub use client::{ChatMessage, ChatRequest, ChatResult, ProviderConfig, StreamEvent, ToolCall, ToolDefinition, list_models, stream_chat};
pub use context::{SchemaTable, build_schema_context, rank_tables};
pub use preset::ProviderPreset;
pub use prompts::{AssistTask, extract_sql_blocks, system_prompt, task_prompt};
