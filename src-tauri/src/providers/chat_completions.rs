//! Protocole Chat Completions, utilisé par xAI, OpenRouter et Groq.

use super::*;
use std::collections::BTreeMap;

pub struct ChatCompletions {
    pub http: reqwest::Client,
    pub base: String,
    pub key: String,
    pub id: String,
    /// Champs ajoutés à chaque demande, propres à un moteur local.
    pub extra: Value,
}

pub(crate) fn body(req: &ChatRequest, id: &str) -> Value {
    let mut messages = vec![json!({"role": "system", "content": req.system})];
    for m in &req.messages {
        for b in &m.blocks {
            if let Block::ToolResult { tool_use_id, content, is_error, .. } = b {
                let content = if *is_error { trf!("ERREUR : {content}", "ERROR: {content}") } else { content.clone() };
                messages.push(json!({"role": "tool", "tool_call_id": tool_use_id, "content": content}));
            }
        }
        let text = m.joined_text();
        if m.role == Role::User {
            let mut parts: Vec<Value> = m.pictures().map(|p| json!({"type": "image_url", "image_url": {"url": p.url()}})).collect();
            if !parts.is_empty() {
                if !text.is_empty() {
                    parts.push(json!({"type": "text", "text": text}));
                }
                messages.push(json!({"role": "user", "content": parts}));
            } else if !text.is_empty() {
                messages.push(json!({"role": "user", "content": text}));
            }
            continue;
        }
        let calls: Vec<Value> = m
            .blocks
            .iter()
            .filter_map(|b| match b {
                Block::ToolUse { id, name, input } => Some(json!({
                    "id": id, "type": "function", "function": {"name": name, "arguments": input.to_string()}
                })),
                _ => None,
            })
            .collect();
        if text.is_empty() && calls.is_empty() {
            continue;
        }
        let mut msg = json!({"role": "assistant", "content": text});
        if !calls.is_empty() {
            msg["tool_calls"] = json!(calls);
        }
        // OpenRouter exige de retrouver le raisonnement de certains modèles entre deux appels d'outils.
        for b in &m.blocks {
            if let Block::Opaque { provider, raw, .. } = b {
                if provider == id {
                    msg["reasoning_details"] = raw.clone();
                }
            }
        }
        messages.push(msg);
    }
    let mut body = json!({
        "model": req.model,
        "messages": messages,
        "stream": true,
        "stream_options": {"include_usage": true},
    });
    if !req.tools.is_empty() {
        body["tools"] = json!(req
            .tools
            .iter()
            .map(|t| json!({"type": "function", "function": {
                "name": t.name, "description": t.description, "parameters": t.schema
            }}))
            .collect::<Vec<_>>());
    }
    if id == crate::mochi_brain::ID {
        // Réfléchir avant chaque geste prendrait plusieurs minutes sur un PC : seulement si l'utilisateur le demande.
        body["chat_template_kwargs"] = json!({"enable_thinking": req.effort.as_deref() == Some("high")});
    }
    if let (Some(effort), "openrouter") = (&req.effort, id) {
        body["reasoning"] = json!({"effort": effort});
    }
    body
}

#[derive(Default)]
struct Accumulator {
    text: String,
    reasoning: String,
    details: Vec<Value>,
    calls: BTreeMap<u64, (String, String, String)>,
    finish: Option<String>,
    usage: Usage,
}

impl Accumulator {
    fn event(&mut self, v: &Value, on_delta: &mut (dyn FnMut(Delta) + Send)) -> Result<(), ProviderError> {
        if v["error"].is_object() {
            let status = v["error"]["code"].as_u64().unwrap_or(500) as u16;
            return Err(classify(status, error_message(&v.to_string()), None));
        }
        if let Some(u) = v["usage"].as_object() {
            self.usage.input_tokens = u.get("prompt_tokens").and_then(Value::as_u64).unwrap_or(0);
            self.usage.output_tokens = u.get("completion_tokens").and_then(Value::as_u64).unwrap_or(0);
        }
        let choice = &v["choices"][0];
        let d = &choice["delta"];
        if let Some(t) = d["content"].as_str().filter(|t| !t.is_empty()) {
            self.text.push_str(t);
            on_delta(Delta::Text(t.into()));
        }
        if let Some(t) = d["reasoning"].as_str().or(d["reasoning_content"].as_str()).filter(|t| !t.is_empty()) {
            self.reasoning.push_str(t);
            on_delta(Delta::Thinking(t.into()));
        }
        if let Some(list) = d["reasoning_details"].as_array() {
            self.details.extend(list.iter().cloned());
        }
        for (pos, c) in d["tool_calls"].as_array().into_iter().flatten().enumerate() {
            let call = self.calls.entry(c["index"].as_u64().unwrap_or(pos as u64)).or_default();
            if let Some(id) = c["id"].as_str().filter(|s| !s.is_empty()) {
                call.0 = id.into();
            }
            if let Some(name) = c["function"]["name"].as_str().filter(|s| !s.is_empty()) {
                call.1 = name.into();
                on_delta(Delta::Tool(name.into()));
            }
            call.2.push_str(c["function"]["arguments"].as_str().unwrap_or(""));
        }
        if let Some(f) = choice["finish_reason"].as_str() {
            self.finish = Some(f.into());
        }
        Ok(())
    }

    fn finish(self, id: &str) -> Result<Completion, ProviderError> {
        let Some(finish) = self.finish else {
            return Err(ProviderError::Stream(tr!("le flux s'est arrêté avant la fin", "the stream stopped before the end").into()));
        };
        let mut blocks = vec![];
        if !self.details.is_empty() || !self.reasoning.is_empty() {
            // Sans `reasoning_details`, il n'y a rien à renvoyer : seul le résumé est gardé.
            let provider = if self.details.is_empty() { "none" } else { id };
            blocks.push(Block::Opaque { provider: provider.into(), raw: json!(self.details), summary: self.reasoning });
        }
        if !self.text.is_empty() {
            blocks.push(Block::Text { text: self.text });
        }
        let has_calls = !self.calls.is_empty();
        for (_, (id, name, args)) in self.calls {
            let id = if id.is_empty() { format!("call_{}", uuid::Uuid::new_v4().simple()) } else { id };
            blocks.push(Block::ToolUse { id, name, input: parse_args(&args) });
        }
        let stop = match finish.as_str() {
            "length" => StopReason::MaxTokens,
            "content_filter" => StopReason::Refusal(tr!("filtre de contenu", "content filter").into()),
            _ if has_calls => StopReason::ToolUse,
            _ => StopReason::EndTurn,
        };
        Ok(Completion { blocks, stop, usage: self.usage })
    }
}

#[async_trait]
impl Provider for ChatCompletions {
    async fn stream(&self, req: &ChatRequest, on_delta: DeltaSink<'_>) -> Result<Completion, ProviderError> {
        let mut body = body(req, &self.id);
        for (k, v) in self.extra.as_object().into_iter().flatten() {
            body[k] = v.clone();
        }
        let resp = self
            .http
            .post(format!("{}/chat/completions", self.base))
            .bearer_auth(&self.key)
            .json(&body)
            .send()
            .await
            .map_err(network)?;
        let mut acc = Accumulator::default();
        sse::for_each_event(check(resp).await?, |data| {
            if data.trim() == "[DONE]" {
                return Ok(true);
            }
            let v = serde_json::from_str::<Value>(data)
                .map_err(|_| ProviderError::Stream(tr!("évènement illisible", "unreadable event").into()))?;
            acc.event(&v, on_delta)?;
            Ok(false)
        })
        .await?;
        acc.finish(&self.id)
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>, ProviderError> {
        let get = |path: &str| self.http.get(format!("{}{path}", self.base)).bearer_auth(&self.key).send();
        if self.id == "openrouter" {
            // La liste d'OpenRouter est publique : la clé se vérifie à part.
            check(get("/key").await.map_err(network)?).await?;
        }
        let mut models = models_from(get("/models").await.map_err(network)?, "name").await?;
        if self.id == "groq" {
            // Audio, filtres de contenu et systèmes sans outils personnalisés.
            const OTHER: [&str; 5] = ["whisper", "orpheus", "guard", "tts", "compound"];
            models.retain(|m| !OTHER.iter().any(|o| m.id.contains(o)));
        }
        models.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(models)
    }
}
