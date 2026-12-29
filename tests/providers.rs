//! Chaque protocole : traduction de la requête, lecture du flux, renvoi des résultats d'outils.

mod common;

use common::*;
use serde_json::{json, Value};

fn data(events: &[Value]) -> Reply {
    Reply::ok(events.iter().map(|e| format!("data: {e}\n\n")).collect::<String>() + "data: [DONE]\n\n")
}

#[tokio::test(flavor = "multi_thread")]
async fn anthropic_requete() {
    let mut r = rig(vec![claude("Salut é", &[])], |s| s.effort = "high".into()).await;
    let f = r.go("Bonjour", allow).await;
    assert_eq!(f.run.status, "completed");
    let q = r.mock.requests.lock().unwrap()[0].clone();
    assert!(q.line.starts_with("POST /v1/messages "));
    assert!(q.headers.contains("x-api-key: cle-de-test-123456") && q.headers.contains("anthropic-version: 2026-10-21"));
    assert_eq!(q.body["thinking"]["type"], "adaptive");
    assert_eq!(q.body["output_config"]["effort"], "high");
    assert!(q.body.get("temperature").is_none() && q.body.get("tool_choice").is_none());
    assert_eq!(q.body["tools"].as_array().unwrap().len(), 22);
    assert_eq!(q.body["messages"][0]["content"][1]["text"], "Bonjour");
}

#[tokio::test(flavor = "multi_thread")]
async fn openai_responses() {
    let reasoning = json!({"type": "reasoning", "id": "rs_1", "encrypted_content": "abc", "summary": [{"type": "summary_text", "text": "je pense"}]});
    let first = data(&[
        json!({"type": "response.output_item.done", "item": reasoning}),
        json!({"type": "response.output_item.added", "item": {"type": "function_call", "name": "list_dir"}}),
        json!({"type": "response.output_item.done", "item": {"type": "function_call", "call_id": "c1", "name": "list_dir", "arguments": "{\"path\":\".\"}"}}),
        json!({"type": "response.completed", "response": {"usage": {"input_tokens": 7, "output_tokens": 3}}}),
    ]);
    let second = data(&[
        json!({"type": "response.output_text.delta", "delta": "Fi"}),
        json!({"type": "response.output_item.done", "item": {"type": "message", "content": [{"type": "output_text", "text": "Fini"}]}}),
        json!({"type": "response.completed", "response": {"usage": {"input_tokens": 9, "output_tokens": 1}}}),
    ]);
    let mut r = rig(vec![first, second], |s| s.provider = "openai".into()).await;
    let f = r.go("Bonjour", allow).await;
    assert_eq!((f.run.status.as_str(), f.run.usage.input_tokens), ("completed", 16));
    let q = r.mock.requests.lock().unwrap()[0].clone();
    assert!(q.line.starts_with("POST /responses ") && q.headers.contains("authorization: bearer cle-de-test-123456"));
    assert_eq!((&q.body["store"], &q.body["tools"][0]["type"]), (&json!(false), &json!("function")));
    let input = r.sent(1)["input"].as_array().unwrap().clone();
    let n = input.len();
    assert_eq!(input[n - 3], reasoning);
    assert_eq!((&input[n - 2]["type"], &input[n - 2]["call_id"]), (&json!("function_call"), &json!("c1")));
    assert_eq!((&input[n - 1]["type"], &input[n - 1]["call_id"]), (&json!("function_call_output"), &json!("c1")));
}

async fn chat_completions(provider: &str) {
    let first = data(&[
        json!({"choices": [{"delta": {"reasoning": "hum", "reasoning_details": [{"type": "x", "data": "1"}]}}]}),
        json!({"choices": [{"delta": {"tool_calls": [{"index": 0, "id": "c1", "function": {"name": "list_dir", "arguments": ""}}]}}]}),
        json!({"choices": [{"delta": {"tool_calls": [{"index": 0, "function": {"arguments": "{\"dep"}}]}}]}),
        json!({"choices": [{"delta": {"tool_calls": [{"index": 0, "function": {"arguments": "th\":1}"}}]}, "finish_reason": "tool_calls"}]}),
        json!({"choices": [], "usage": {"prompt_tokens": 4, "completion_tokens": 2}}),
    ]);
    let second = data(&[json!({"choices": [{"delta": {"content": "Fini"}, "finish_reason": "stop"}]})]);
    let mut r = rig(vec![first, second], |s| s.provider = provider.into()).await;
    let f = r.go("Bonjour", allow).await;
    assert_eq!((f.run.status.as_str(), f.run.usage.output_tokens), ("completed", 2), "{:?}", f.run.error);
    let q = r.mock.requests.lock().unwrap()[0].clone();
    assert!(q.line.starts_with("POST /chat/completions "));
    assert_eq!(q.body["messages"][0]["role"], "system");
    let m = r.sent(1)["messages"].as_array().unwrap().clone();
    let (call, result) = (&m[m.len() - 2], &m[m.len() - 1]);
    assert_eq!(call["tool_calls"][0]["function"]["arguments"], "{\"depth\":1}");
    assert_eq!(call["reasoning_details"][0]["data"], "1");
    assert_eq!((&result["role"], &result["tool_call_id"]), (&json!("tool"), &json!("c1")));
}

#[tokio::test(flavor = "multi_thread")]
async fn xai() {
    chat_completions("xai").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn openrouter() {
    chat_completions("openrouter").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ollama() {
    let lines = |v: &[Value]| Reply::ok(v.iter().map(|l| format!("{l}\n")).collect::<String>());
    let first = lines(&[
        json!({"message": {"content": "", "tool_calls": [{"function": {"name": "list_dir", "arguments": {"path": "."}}}]}, "done": false}),
        json!({"message": {"content": ""}, "done": true, "done_reason": "stop", "prompt_eval_count": 5, "eval_count": 6}),
    ]);
    let second = lines(&[json!({"message": {"content": "Fini"}, "done": false}), json!({"done": true, "done_reason": "stop"})]);
    let mut r = rig(vec![first, second], |s| s.provider = "ollama".into()).await;
    let f = r.go("Bonjour", allow).await;
    assert_eq!((f.run.status.as_str(), f.run.usage.output_tokens), ("completed", 6), "{:?}", f.run.error);
    assert_eq!(r.sent(0)["options"]["num_ctx"], 16384);
    let m = r.sent(1)["messages"].as_array().unwrap().clone();
    assert_eq!((&m[m.len() - 1]["role"], &m[m.len() - 1]["tool_name"]), (&json!("tool"), &json!("list_dir")));
}

#[tokio::test(flavor = "multi_thread")]
async fn liste_des_modeles_et_changement_de_fournisseur() {
    let list = json!({"data": [{"id": "claude-x", "display_name": "Claude X"}]}).to_string();
    let r = rig(vec![Reply::ok(list)], |_| {}).await;
    let s = r.store.settings().unwrap();
    let models = r.agent.provider(&s, "anthropic").unwrap().list_models().await.unwrap();
    assert_eq!((models[0].id.as_str(), models[0].name.as_str()), ("claude-x", "Claude X"));

    // Le raisonnement signé par un fournisseur n'est jamais envoyé à un autre.
    let mut r = rig(
        vec![claude("un", &[]), data(&[json!({"choices": [{"delta": {"content": "deux"}, "finish_reason": "stop"}]})])],
        |_| {},
    )
    .await;
    r.go("a", allow).await;
    let mut s = r.store.settings().unwrap();
    s.provider = "xai".into();
    r.store.save_settings(&s).unwrap();
    assert_eq!(r.go("b", allow).await.run.status, "completed");
    assert!(!r.sent(1).to_string().contains("sig=="));
}
