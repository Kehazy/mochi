//! API native d'Ollama. Elle permet de fixer `num_ctx`, trop petit par défaut pour un agent.

use super::*;

pub struct Ollama {
    pub http: reqwest::Client,
    pub base: String,
}

pub(crate) fn body(req: &ChatRequest) -> Value {
    let mut messages = vec![json!({"role": "system", "content": req.system})];
    for m in &req.messages {
        for b in &m.blocks {
            if let Block::ToolResult { content, name, is_error, .. } = b {
                let content = if *is_error { trf!("ERREUR : {content}", "ERROR: {content}") } else { content.clone() };
                messages.push(json!({"role": "tool", "tool_name": name, "content": content}));
            }
        }
        let calls: Vec<Value> = m
            .blocks
            .iter()
            .filter_map(|b| match b {
                Block::ToolUse { name, input, .. } => Some(json!({"function": {"name": name, "arguments": input}})),
                _ => None,
            })
            .collect();
        let text = m.joined_text();
        let images: Vec<&str> = m.pictures().map(|p| p.data.as_str()).collect();
        if text.is_empty() && calls.is_empty() && images.is_empty() {
            continue;
        }
        let mut msg = json!({"role": m.role, "content": text});
        if !images.is_empty() {
            msg["images"] = json!(images);
        }
        if !calls.is_empty() {
            msg["tool_calls"] = json!(calls);
        }
        messages.push(msg);
    }
    json!({
        "model": req.model,
        "messages": messages,
        "stream": true,
        "options": {"num_ctx": req.num_ctx},
        "tools": req.tools.iter().map(|t| json!({"type": "function", "function": {
            "name": t.name, "description": t.description, "parameters": t.schema
        }})).collect::<Vec<_>>(),
    })
}

fn unreachable(e: reqwest::Error) -> ProviderError {
    if e.is_connect() {
        ProviderError::NotConfigured(tr!("Ollama ne répond pas. Vérifiez qu'il est installé et démarré.", "Ollama is not responding. Check that it is installed and running.").into())
    } else {
        network(e)
    }
}

#[async_trait]
impl Provider for Ollama {
    async fn stream(&self, req: &ChatRequest, on_delta: DeltaSink<'_>) -> Result<Completion, ProviderError> {
        let resp =
            self.http.post(format!("{}/api/chat", self.base)).json(&body(req)).send().await.map_err(unreachable)?;
        let (mut text, mut thinking, mut calls, mut usage) = (String::new(), String::new(), vec![], Usage::default());
        let mut done: Option<String> = None;
        sse::for_each_line(check(resp).await?, |line| {
            if line.trim().is_empty() {
                return Ok(false);
            }
            let v: Value =
                serde_json::from_str(line).map_err(|_| ProviderError::Stream(tr!("ligne illisible", "unreadable line").into()))?;
            if let Some(e) = v["error"].as_str() {
                return Err(ProviderError::Api { status: 400, message: e.into() });
            }
            let m = &v["message"];
            if let Some(t) = m["content"].as_str().filter(|t| !t.is_empty()) {
                text.push_str(t);
                on_delta(Delta::Text(t.into()));
            }
            if let Some(t) = m["thinking"].as_str().filter(|t| !t.is_empty()) {
                thinking.push_str(t);
                on_delta(Delta::Thinking(t.into()));
            }
            for c in m["tool_calls"].as_array().into_iter().flatten() {
                let name = c["function"]["name"].as_str().unwrap_or("").to_string();
                on_delta(Delta::Tool(name.clone()));
                let args = &c["function"]["arguments"];
                calls.push(Block::ToolUse {
                    id: format!("call_{}", uuid::Uuid::new_v4().simple()),
                    name,
                    input: if args.is_object() { args.clone() } else { parse_args(args.as_str().unwrap_or("")) },
                });
            }
            if v["done"] == true {
                usage.input_tokens = v["prompt_eval_count"].as_u64().unwrap_or(0);
                usage.output_tokens = v["eval_count"].as_u64().unwrap_or(0);
                done = Some(v["done_reason"].as_str().unwrap_or("stop").into());
                return Ok(true);
            }
            Ok(false)
        })
        .await?;
        let reason = done.ok_or_else(|| ProviderError::Stream(tr!("le flux s'est arrêté avant la fin", "the stream stopped before the end").into()))?;
        let stop = match reason.as_str() {
            "length" => StopReason::MaxTokens,
            _ if !calls.is_empty() => StopReason::ToolUse,
            _ => StopReason::EndTurn,
        };
        let mut blocks = vec![];
        if !thinking.is_empty() {
            blocks.push(Block::Opaque { provider: "none".into(), raw: Value::Null, summary: thinking });
        }
        if !text.is_empty() {
            blocks.push(Block::Text { text });
        }
        blocks.extend(calls);
        Ok(Completion { blocks, stop, usage })
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>, ProviderError> {
        let resp = self.http.get(format!("{}/api/tags", self.base)).send().await.map_err(unreachable)?;
        let v: Value = check(resp).await?.json().await.map_err(network)?;
        Ok(v["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| m["name"].as_str())
            .map(|n| ModelInfo { id: n.into(), name: n.into() })
            .collect())
    }
}
