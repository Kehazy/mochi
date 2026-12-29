//! API Responses d'OpenAI. Les modèles récents n'acceptent plus les outils sur Chat Completions.
//!
//! `store: false` : la conversation reste sur la machine. Le raisonnement chiffré est renvoyé à chaque tour.

use super::*;

pub struct OpenAi {
    pub http: reqwest::Client,
    pub base: String,
    pub key: String,
}

pub(crate) fn body(req: &ChatRequest) -> Value {
    let mut input = vec![];
    for m in &req.messages {
        for b in &m.blocks {
            match b {
                Block::Text { text } | Block::Context { text } => {
                    if !text.trim().is_empty() {
                        input.push(json!({"role": m.role, "content": text}));
                    }
                }
                Block::Image(p) => input.push(json!({"role": m.role, "content": [{"type": "input_image", "image_url": p.url()}]})),
                Block::Opaque { provider, raw, .. } => {
                    if provider == "openai" {
                        input.push(raw.clone());
                    }
                }
                Block::ToolUse { id, name, input: args } => input.push(json!({
                    "type": "function_call", "call_id": id, "name": name, "arguments": args.to_string()
                })),
                Block::ToolResult { tool_use_id, content, is_error, images, .. } => {
                    let text = if *is_error { trf!("ERREUR : {content}", "ERROR: {content}") } else { content.clone() };
                    let output = if images.is_empty() {
                        json!(text)
                    } else {
                        std::iter::once(json!({"type": "input_text", "text": text})).chain(images.iter().map(|p| json!({"type": "input_image", "image_url": p.url()}))).collect()
                    };
                    input.push(json!({"type": "function_call_output", "call_id": tool_use_id, "output": output}));
                }
            }
        }
    }
    let mut body = json!({
        "model": req.model,
        "instructions": req.system,
        "input": input,
        "stream": true,
        "store": false,
        "include": ["reasoning.encrypted_content"],
        "tools": req.tools.iter().map(|t| json!({
            "type": "function", "name": t.name, "description": t.description, "parameters": t.schema, "strict": false
        })).collect::<Vec<_>>(),
    });
    if let Some(effort) = &req.effort {
        body["reasoning"] = json!({"effort": effort, "summary": "auto"});
    }
    body
}

#[derive(Default)]
struct Accumulator {
    blocks: Vec<Block>,
    done: Option<Completion>,
}

impl Accumulator {
    fn event(&mut self, v: &Value, on_delta: &mut (dyn FnMut(Delta) + Send)) -> Result<bool, ProviderError> {
        match v["type"].as_str().unwrap_or("") {
            "response.output_text.delta" | "response.refusal.delta" => {
                on_delta(Delta::Text(v["delta"].as_str().unwrap_or("").into()))
            }
            "response.reasoning_summary_text.delta" => {
                on_delta(Delta::Thinking(v["delta"].as_str().unwrap_or("").into()))
            }
            "response.output_item.added" if v["item"]["type"] == "function_call" => {
                on_delta(Delta::Tool(v["item"]["name"].as_str().unwrap_or("").into()))
            }
            "response.output_item.done" => self.item(&v["item"]),
            kind @ ("response.completed" | "response.incomplete") => {
                let r = &v["response"];
                let blocks = std::mem::take(&mut self.blocks);
                let reason = r["incomplete_details"]["reason"].as_str().unwrap_or("");
                let stop = if kind == "response.incomplete" {
                    if reason == "content_filter" {
                        StopReason::Refusal(tr!("filtre de contenu", "content filter").into())
                    } else {
                        StopReason::MaxTokens
                    }
                } else if blocks.iter().any(|b| matches!(b, Block::ToolUse { .. })) {
                    StopReason::ToolUse
                } else {
                    StopReason::EndTurn
                };
                self.done = Some(Completion {
                    blocks,
                    stop,
                    usage: Usage {
                        input_tokens: r["usage"]["input_tokens"].as_u64().unwrap_or(0),
                        output_tokens: r["usage"]["output_tokens"].as_u64().unwrap_or(0),
                    },
                });
                return Ok(true);
            }
            "response.failed" | "error" => {
                let e = if v["response"]["error"].is_object() { &v["response"]["error"] } else { v };
                let message = error_message(&e.to_string());
                return Err(match e["code"].as_str().unwrap_or("") {
                    "rate_limit_exceeded" => ProviderError::RateLimited { message, retry_after: None },
                    "context_length_exceeded" => ProviderError::ContextTooLong(message),
                    "server_error" => ProviderError::Api { status: 500, message },
                    _ => ProviderError::Api { status: 400, message },
                });
            }
            _ => {}
        }
        Ok(false)
    }

    fn item(&mut self, item: &Value) {
        match item["type"].as_str().unwrap_or("") {
            "message" => {
                let text: String = item["content"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|c| c["text"].as_str().or(c["refusal"].as_str()))
                    .collect();
                self.blocks.push(Block::Text { text });
            }
            "function_call" => self.blocks.push(Block::ToolUse {
                id: item["call_id"].as_str().unwrap_or("").into(),
                name: item["name"].as_str().unwrap_or("").into(),
                input: parse_args(item["arguments"].as_str().unwrap_or("")),
            }),
            "reasoning" => {
                let summary = item["summary"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|s| s["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n\n");
                self.blocks.push(Block::Opaque { provider: "openai".into(), raw: item.clone(), summary });
            }
            _ => {}
        }
    }
}

#[async_trait]
impl Provider for OpenAi {
    async fn stream(&self, req: &ChatRequest, on_delta: DeltaSink<'_>) -> Result<Completion, ProviderError> {
        let resp = self
            .http
            .post(format!("{}/responses", self.base))
            .bearer_auth(&self.key)
            .json(&body(req))
            .send()
            .await
            .map_err(network)?;
        let mut acc = Accumulator::default();
        sse::for_each_event(check(resp).await?, |data| match serde_json::from_str::<Value>(data) {
            Ok(v) => acc.event(&v, on_delta),
            Err(_) => Ok(false),
        })
        .await?;
        acc.done.ok_or_else(|| ProviderError::Stream(tr!("le flux s'est arrêté avant la fin", "the stream stopped before the end").into()))
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>, ProviderError> {
        let resp =
            self.http.get(format!("{}/models", self.base)).bearer_auth(&self.key).send().await.map_err(network)?;
        let mut models = models_from(resp, "id").await?;
        // La liste mélange modèles de texte, d'image et d'audio.
        const OTHER: [&str; 12] = [
            "embedding", "whisper", "tts", "dall-e", "image", "audio", "realtime", "moderation", "transcribe", "sora",
            "babbage", "davinci",
        ];
        models.retain(|m| !OTHER.iter().any(|o| m.id.contains(o)));
        models.sort_by(|a, b| b.id.cmp(&a.id));
        Ok(models)
    }
}
