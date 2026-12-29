//! API Messages d'Anthropic.
//!
//! Les blocs `thinking` sont renvoyés sans modification : ils sont signés et liés à l'historique.
//! L'agent garde donc l'historique en ajout seul, et retire ces blocs quand il compacte.

use super::*;
use std::collections::BTreeMap;

const VERSION: &str = "2026-10-21";
const MAX_TOKENS: u32 = 64_000;

pub struct Anthropic {
    pub http: reqwest::Client,
    pub base: String,
    pub key: String,
}

/// Les modèles antérieurs à la génération 4.6 ne connaissent ni `adaptive` ni `effort`.
fn supports_adaptive(model: &str) -> bool {
    !["claude-3", "claude-haiku-4", "claude-sonnet-4-5", "claude-sonnet-4-2", "claude-sonnet-4-0", "claude-opus-4-5", "claude-opus-4-1", "claude-opus-4-0", "claude-opus-4-2"]
        .iter()
        .any(|p| model.starts_with(p))
}

/// Modèles dont les refus peuvent être repris automatiquement par un autre modèle Claude.
fn supports_fallback(model: &str) -> bool {
    ["claude-fable-5-1", "claude-fable-5-2", "claude-opus-5", "claude-sonnet-5-5", "claude-sonnet-5-6"]
        .iter()
        .any(|p| model.starts_with(p))
}

pub(crate) fn body(req: &ChatRequest) -> Value {
    let messages: Vec<Value> = req
        .messages
        .iter()
        .filter_map(|m| {
            let content: Vec<Value> = m
                .blocks
                .iter()
                .filter_map(|b| match b {
                    Block::Text { text } | Block::Context { text } => {
                        (!text.trim().is_empty()).then(|| json!({"type": "text", "text": text}))
                    }
                    Block::Image(p) => Some(json!({"type": "image", "source": {"type": "base64", "media_type": p.media_type, "data": p.data}})),
                    Block::Opaque { provider, raw, .. } => (provider == "anthropic").then(|| raw.clone()),
                    Block::ToolUse { id, name, input } => {
                        Some(json!({"type": "tool_use", "id": id, "name": name, "input": input}))
                    }
                    Block::ToolResult { tool_use_id, content, is_error, images, .. } => {
                        let content = if images.is_empty() {
                            json!(content)
                        } else {
                            let pictures = images.iter().map(|p| json!({"type": "image", "source": {"type": "base64", "media_type": p.media_type, "data": p.data}}));
                            std::iter::once(json!({"type": "text", "text": content})).chain(pictures).collect()
                        };
                        Some(json!({"type": "tool_result", "tool_use_id": tool_use_id, "content": content, "is_error": is_error}))
                    }
                })
                .collect();
            (!content.is_empty()).then(|| json!({"role": m.role, "content": content}))
        })
        .collect();
    let mut body = json!({
        "model": req.model,
        "max_tokens": MAX_TOKENS,
        "stream": true,
        "system": req.system,
        "messages": messages,
        "tools": req.tools.iter().map(|t| json!({
            "name": t.name, "description": t.description, "input_schema": t.schema, "eager_input_streaming": true
        })).collect::<Vec<_>>(),
        "cache_control": {"type": "ephemeral"},
    });
    if supports_adaptive(&req.model) {
        body["thinking"] = json!({"type": "adaptive", "display": "summarized"});
        if let Some(effort) = &req.effort {
            body["output_config"] = json!({"effort": effort});
        }
    }
    if supports_fallback(&req.model) {
        body["fallbacks"] = json!("default");
    }
    body
}

#[derive(Default)]
struct Accumulator {
    blocks: BTreeMap<u64, Value>,
    partial_json: BTreeMap<u64, String>,
    stop: Option<String>,
    refusal: String,
    usage: Usage,
    finished: bool,
}

fn append(block: &mut Value, key: &str, text: &str) {
    let joined = format!("{}{text}", block[key].as_str().unwrap_or(""));
    block[key] = json!(joined);
}

impl Accumulator {
    fn usage(&mut self, u: &Value) {
        let get = |k: &str| u[k].as_u64();
        if let Some(input) = get("input_tokens") {
            self.usage.input_tokens = input
                + get("cache_creation_input_tokens").unwrap_or(0)
                + get("cache_read_input_tokens").unwrap_or(0);
        }
        if let Some(output) = get("output_tokens") {
            self.usage.output_tokens = output;
        }
    }

    fn event(&mut self, v: &Value, on_delta: &mut (dyn FnMut(Delta) + Send)) -> Result<bool, ProviderError> {
        let index = v["index"].as_u64().unwrap_or(0);
        match v["type"].as_str().unwrap_or("") {
            "message_start" => self.usage(&v["message"]["usage"]),
            "content_block_start" => {
                let block = v["content_block"].clone();
                if block["type"] == "tool_use" {
                    on_delta(Delta::Tool(block["name"].as_str().unwrap_or("").into()));
                }
                self.blocks.insert(index, block);
            }
            "content_block_delta" => {
                let d = &v["delta"];
                let Some(block) = self.blocks.get_mut(&index) else { return Ok(false) };
                match d["type"].as_str().unwrap_or("") {
                    "text_delta" => {
                        let t = d["text"].as_str().unwrap_or("");
                        append(block, "text", t);
                        on_delta(Delta::Text(t.into()));
                    }
                    "thinking_delta" => {
                        let t = d["thinking"].as_str().unwrap_or("");
                        append(block, "thinking", t);
                        on_delta(Delta::Thinking(t.into()));
                    }
                    "signature_delta" => append(block, "signature", d["signature"].as_str().unwrap_or("")),
                    "input_json_delta" => self
                        .partial_json
                        .entry(index)
                        .or_default()
                        .push_str(d["partial_json"].as_str().unwrap_or("")),
                    _ => {}
                }
            }
            "message_delta" => {
                if let Some(s) = v["delta"]["stop_reason"].as_str() {
                    self.stop = Some(s.into());
                }
                if let Some(e) = v["delta"]["stop_details"]["explanation"].as_str() {
                    self.refusal = e.into();
                }
                self.usage(&v["usage"]);
            }
            "message_stop" => {
                self.finished = true;
                return Ok(true);
            }
            "error" => {
                let message = error_message(&v.to_string());
                let status = if v["error"]["type"] == "overloaded_error" { 529 } else { 500 };
                return Err(ProviderError::Api { status, message });
            }
            _ => {}
        }
        Ok(false)
    }

    fn finish(mut self) -> Result<Completion, ProviderError> {
        if !self.finished {
            return Err(ProviderError::Stream(tr!("le flux s'est arrêté avant la fin", "the stream stopped before the end").into()));
        }
        let blocks = std::mem::take(&mut self.blocks)
            .into_iter()
            .map(|(i, raw)| match raw["type"].as_str().unwrap_or("") {
                "text" => Block::Text { text: raw["text"].as_str().unwrap_or("").into() },
                "tool_use" => Block::ToolUse {
                    id: raw["id"].as_str().unwrap_or("").into(),
                    name: raw["name"].as_str().unwrap_or("").into(),
                    input: match self.partial_json.get(&i) {
                        Some(s) => parse_args(s),
                        None if raw["input"].is_object() => raw["input"].clone(),
                        None => json!({}),
                    },
                },
                _ => Block::Opaque {
                    provider: "anthropic".into(),
                    summary: raw["thinking"].as_str().unwrap_or("").into(),
                    raw,
                },
            })
            .collect();
        let stop = match self.stop.as_deref() {
            Some("tool_use") => StopReason::ToolUse,
            Some("max_tokens" | "model_context_window_exceeded") => StopReason::MaxTokens,
            Some("refusal") => StopReason::Refusal(self.refusal),
            _ => StopReason::EndTurn,
        };
        Ok(Completion { blocks, stop, usage: self.usage })
    }
}

#[async_trait]
impl Provider for Anthropic {
    async fn stream(&self, req: &ChatRequest, on_delta: DeltaSink<'_>) -> Result<Completion, ProviderError> {
        let mut http = self
            .http
            .post(format!("{}/v1/messages", self.base))
            .header("x-api-key", &self.key)
            .header("anthropic-version", VERSION);
        if supports_fallback(&req.model) {
            http = http.header("anthropic-beta", "server-side-fallback-2026-07-01");
        }
        let resp = check(http.json(&body(req)).send().await.map_err(network)?).await?;
        let mut acc = Accumulator::default();
        sse::for_each_event(resp, |data| match serde_json::from_str::<Value>(data) {
            Ok(v) => acc.event(&v, on_delta),
            Err(_) => Err(ProviderError::Stream(tr!("évènement illisible", "unreadable event").into())),
        })
        .await?;
        acc.finish()
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>, ProviderError> {
        let resp = self
            .http
            .get(format!("{}/v1/models?limit=100", self.base))
            .header("x-api-key", &self.key)
            .header("anthropic-version", VERSION)
            .send()
            .await
            .map_err(network)?;
        models_from(resp, "display_name").await
    }
}
