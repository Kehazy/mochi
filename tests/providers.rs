//! Chaque protocole : traduction de la requête, lecture du flux, renvoi des résultats d'outils.

mod common;

use common::*;
use mochi_lib::{events::AgentEvent, providers::{Block, Picture, Role}};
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

/// PNG d'un pixel.
fn pixel() -> Picture {
    Picture { media_type: "image/png".into(), data: "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==".into() }
}

/// Envoie une image et renvoie la première requête reçue par le fournisseur.
async fn with_image(provider: &str, reply: Reply) -> Value {
    let mut r = rig(vec![reply], |s| s.provider = provider.into()).await;
    r.agent.start_with(&r.conv, "Décris", vec![pixel()]).unwrap();
    assert_eq!(r.wait(allow).await.run.status, "completed", "{provider}");
    r.sent(0)
}

#[tokio::test(flavor = "multi_thread")]
async fn une_image_dans_chaque_protocole() {
    let url = format!("data:image/png;base64,{}", pixel().data);
    let q = with_image("anthropic", claude("Vu.", &[])).await;
    let content = q["messages"][0]["content"].as_array().unwrap();
    assert_eq!(content.iter().find(|b| b["type"] == "image").unwrap()["source"], json!({"type": "base64", "media_type": "image/png", "data": pixel().data}));
    assert_eq!(content.last().unwrap()["text"], "Décris");

    let done = data(&[json!({"type": "response.output_item.done", "item": {"type": "message", "content": [{"type": "output_text", "text": "Vu"}]}}), json!({"type": "response.completed", "response": {"usage": {}}})]);
    let q = with_image("openai", done).await;
    assert!(q["input"].as_array().unwrap().iter().any(|m| m["content"][0] == json!({"type": "input_image", "image_url": url})), "{q}");

    let chat = data(&[json!({"choices": [{"delta": {"content": "Vu"}, "finish_reason": "stop"}]})]);
    let q = with_image("openrouter", chat).await;
    let content = &q["messages"].as_array().unwrap().last().unwrap()["content"];
    assert_eq!(content[0], json!({"type": "image_url", "image_url": {"url": url}}));
    assert!(content[1]["text"].as_str().unwrap().ends_with("Décris"));

    let q = with_image("ollama", Reply::ok("{\"message\":{\"content\":\"Vu\"},\"done\":true}\n")).await;
    assert_eq!(q["messages"].as_array().unwrap().last().unwrap()["images"], json!([pixel().data]));
}

/// Une capture renvoyée par un outil, relue au tour suivant.
#[tokio::test(flavor = "multi_thread")]
async fn une_capture_dans_chaque_protocole() {
    let url = format!("data:image/png;base64,{}", pixel().data);
    let done = data(&[json!({"type": "response.output_item.done", "item": {"type": "message", "content": [{"type": "output_text", "text": "Vu"}]}}), json!({"type": "response.completed", "response": {"usage": {}}})]);
    let chat = data(&[json!({"choices": [{"delta": {"content": "Vu"}, "finish_reason": "stop"}]})]);
    for (provider, reply) in [("anthropic", claude("Vu.", &[])), ("openai", done), ("xai", chat), ("ollama", Reply::ok("{\"message\":{\"content\":\"Vu\"},\"done\":true}\n"))] {
        let mut r = rig(vec![reply], |s| s.provider = provider.into()).await;
        let add = |role, blocks| r.store.add_message(&r.conv, "avant", role, blocks).unwrap();
        add(Role::User, vec![Block::Text { text: "regarde".into() }]);
        add(Role::Assistant, vec![Block::ToolUse { id: "c1".into(), name: "window_look".into(), input: json!({"window": 1}) }]);
        add(Role::User, vec![Block::ToolResult { tool_use_id: "c1".into(), name: "window_look".into(), content: "Capture".into(), is_error: false, images: vec![pixel()] }]);
        assert_eq!(r.go("Alors ?", allow).await.run.status, "completed", "{provider}");
        let q = r.sent(0);
        let list = q["messages"].as_array().or(q["input"].as_array()).unwrap();
        let ok = match provider {
            "anthropic" => list.iter().any(|m| m["content"][0]["content"][1]["source"]["data"] == json!(pixel().data)),
            "openai" => list.iter().any(|m| m["output"][1] == json!({"type": "input_image", "image_url": url})),
            "xai" => list.iter().any(|m| m["role"] == "tool") && list.iter().any(|m| m["role"] == "user" && m["content"][0]["image_url"]["url"] == json!(url)),
            _ => list.iter().any(|m| m["images"] == json!([pixel().data])),
        };
        assert!(ok, "{provider} : {q}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn un_modele_sans_vision_repond_quand_meme() {
    let refusal = || Reply::error(400, "This model does not support image input");
    let mut r = rig(vec![refusal(), claude("Je ne vois pas les images.", &[]), refusal(), claude("Toujours là.", &[])], |_| {}).await;
    r.agent.start_with(&r.conv, "", vec![pixel()]).unwrap();
    let f = r.wait(allow).await;
    assert_eq!(f.run.status, "completed", "{:?}", f.run.error);
    assert!(f.events.iter().any(|e| matches!(e, AgentEvent::Notice { text } if text.contains("Images non transmises"))));
    assert!(r.sent(0).to_string().contains("base64") && !r.sent(1).to_string().contains("base64"));
    assert!(r.sent(1).to_string().contains("[image non transmise"));
    // L'image reste dans l'historique : elle ne doit pas bloquer la suite.
    assert_eq!(r.go("Et maintenant ?", allow).await.run.status, "completed");
}

#[tokio::test(flavor = "multi_thread")]
async fn refuse_une_fausse_image() {
    let r = rig(vec![], |_| {}).await;
    let send = |images: Vec<Picture>| r.agent.start_with(&r.conv, "x", images).map(|_| ()).unwrap_err().to_string();
    assert!(send(vec![Picture { data: "TVqQAAMAAAAEAAAA".into(), ..pixel() }]).contains("illisible"), "un programme renommé");
    assert!(send(vec![Picture { media_type: "image/svg+xml".into(), ..pixel() }]).contains("illisible"));
    assert!(send(vec![pixel(); 6]).contains("5 images au plus"));
    assert!(r.store.messages(&r.conv).unwrap().is_empty() && !r.agent.is_running(&r.conv));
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
