use super::*;
use crate::security::net;
use scraper::{ElementRef, Html, Node, Selector};
use serde_json::json;
use std::{fmt::Write as _, sync::LazyLock};
use url::Url;

static PUBLIC: LazyLock<reqwest::Client> = LazyLock::new(net::public_client);
static API: LazyLock<reqwest::Client> = LazyLock::new(net::api_client);

fn sel(css: &str) -> Selector {
    Selector::parse(css).expect("sélecteur CSS")
}

fn text_of(e: ElementRef) -> String {
    e.text().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn http_error(e: reqwest::Error) -> String {
    let mut msg = e.to_string();
    let mut src = std::error::Error::source(&e);
    while let Some(s) = src {
        msg = s.to_string();
        src = s.source();
    }
    format!("Requête impossible : {msg}")
}

struct Hit {
    title: String,
    url: String,
    snippet: String,
}

fn parse_duckduckgo(html: &str) -> Vec<Hit> {
    let doc = Html::parse_document(html);
    let (link, snippet) = (sel("a.result__a"), sel(".result__snippet"));
    doc.select(&sel(".result:not(.result--ad)"))
        .filter_map(|r| {
            let a = r.select(&link).next()?;
            let href = Url::parse("https://duckduckgo.com").ok()?.join(a.value().attr("href")?).ok()?;
            // Les liens passent par une redirection : l'adresse réelle est dans `uddg`.
            let url = href.query_pairs().find(|(k, _)| k == "uddg").map(|(_, v)| v.into_owned()).unwrap_or(href.into());
            Some(Hit { title: text_of(a), url, snippet: r.select(&snippet).next().map(text_of).unwrap_or_default() })
        })
        .collect()
}

fn json_hits(list: &Value, snippet: &str) -> Vec<Hit> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            Some(Hit {
                title: r["title"].as_str()?.into(),
                url: r["url"].as_str()?.into(),
                snippet: r[snippet].as_str().unwrap_or("").into(),
            })
        })
        .collect()
}

async fn search(ctx: &ToolCtx, query: &str) -> Result<Vec<Hit>, String> {
    let engine = ctx.settings.search_engine.as_str();
    let key = || -> Result<String, String> {
        ctx.secrets
            .get(&format!("search:{engine}"))?
            .ok_or_else(|| format!("Aucune clé pour {engine}. À ajouter dans Paramètres > Plugins."))
    };
    let resp = match engine {
        "brave" => PUBLIC
            .get("https://api.search.brave.com/res/v1/web/search")
            .query(&[("q", query), ("count", "10")])
            .header("X-Subscription-Token", key()?),
        "tavily" => PUBLIC
            .post("https://api.tavily.com/search")
            .bearer_auth(key()?)
            .json(&json!({"query": query, "max_results": 10})),
        _ => PUBLIC.post("https://html.duckduckgo.com/html/").form(&[("q", query)]),
    }
    .send()
    .await
    .map_err(http_error)?;
    let status = resp.status();
    let (body, _) = net::read_limited(resp, 3_000_000).await?;
    let body = String::from_utf8_lossy(&body);
    if engine == "duckduckgo" {
        let hits = parse_duckduckgo(&body);
        if hits.is_empty() && (status != 200 || body.contains("anomaly")) {
            return Err("DuckDuckGo refuse les requêtes automatiques pour le moment. L'utilisateur peut choisir Brave ou Tavily dans Paramètres > Plugins.".into());
        }
        return Ok(hits);
    }
    if !status.is_success() {
        return Err(format!("{engine} a répondu {status} : {}", crate::providers::error_message(&body)));
    }
    let v: Value = serde_json::from_str(&body).map_err(|_| "Réponse illisible du moteur de recherche.")?;
    Ok(if engine == "brave" { json_hits(&v["web"]["results"], "description") } else { json_hits(&v["results"], "content") })
}

pub struct WebSearch;

#[async_trait]
impl Tool for WebSearch {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "web_search",
            description: "Cherche sur le web. Renvoie titres, adresses et extraits ; lis ensuite les pages utiles avec `fetch_url`. N'y mets ni contenu de fichier privé ni secret.",
            schema: json!({"type": "object", "required": ["query"], "properties": {"query": {"type": "string"}}}),
        }
    }
    fn label(&self, input: &Value) -> String {
        format!("Rechercher « {} »", short(s(input, "query"), 80))
    }
    async fn run(&self, ctx: &ToolCtx, input: &Value, _: &Assessment) -> Result<ToolOutput, String> {
        let query = s(input, "query").trim();
        if query.is_empty() || query.chars().count() > 300 {
            return Err("La recherche doit contenir entre 1 et 300 caractères.".into());
        }
        let hits = search(ctx, query).await?;
        let mut out = String::new();
        let mut known = ctx.known_urls.lock().unwrap();
        for (i, h) in hits.iter().take(10).enumerate() {
            if let Ok(u) = net::check_public_url(&h.url) {
                known.insert(u.to_string());
                let _ = writeln!(out, "{}. {}\n   {u}\n   {}", i + 1, h.title, h.snippet);
            }
        }
        Ok(ToolOutput::text(if out.is_empty() { "Aucun résultat.".into() } else { out }))
    }
}

/// Texte lisible d'une page : titres, paragraphes, listes et code, sans navigation ni scripts.
fn readable(html: &str) -> String {
    fn walk(e: ElementRef, out: &mut String) {
        for child in e.children() {
            match child.value() {
                Node::Text(t) => {
                    let words = t.split_whitespace().collect::<Vec<_>>().join(" ");
                    if !words.is_empty() {
                        if t.starts_with(char::is_whitespace) && !out.ends_with(['\n', ' ']) {
                            out.push(' ');
                        }
                        out.push_str(&words);
                        if t.ends_with(char::is_whitespace) {
                            out.push(' ');
                        }
                    }
                }
                Node::Element(el) => {
                    let Some(c) = ElementRef::wrap(child) else { continue };
                    match el.name() {
                        "script" | "style" | "noscript" | "svg" | "nav" | "footer" | "iframe" | "form" | "template" => {}
                        "pre" => {
                            let _ = write!(out, "\n```\n{}\n```\n", c.text().collect::<String>().trim_end());
                        }
                        "br" => out.push('\n'),
                        name => {
                            let mark = match name {
                                "h1" => "\n\n# ",
                                "h2" => "\n\n## ",
                                "h3" | "h4" | "h5" | "h6" => "\n\n### ",
                                "li" => "\n- ",
                                "p" | "div" | "section" | "article" | "tr" | "table" | "ul" | "ol" | "blockquote" => "\n",
                                "td" | "th" => " | ",
                                _ => "",
                            };
                            out.push_str(mark);
                            walk(c, out);
                            if matches!(name, "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "table" | "ul" | "ol") {
                                out.push('\n');
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let doc = Html::parse_document(html);
    let mut out = String::new();
    if let Some(t) = doc.select(&sel("title")).next() {
        let _ = writeln!(out, "Titre : {}\n", text_of(t));
    }
    let main = ["main", "article", "body"].iter().find_map(|q| doc.select(&sel(q)).next());
    if let Some(m) = main {
        walk(m, &mut out);
    }
    let mut clean = String::new();
    let mut blank = false;
    for line in out.lines().map(str::trim_end) {
        if !line.trim().is_empty() {
            clean.push_str(line);
            clean.push('\n');
            blank = false;
        } else if !blank {
            clean.push('\n');
            blank = true;
        }
    }
    clean.trim().to_string()
}

pub struct FetchUrl;

#[async_trait]
impl Tool for FetchUrl {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "fetch_url",
            description: "Lit une page web publique et renvoie son texte. Les adresses issues d'une recherche ou données par l'utilisateur sont lues directement ; les autres demandent une confirmation.",
            schema: json!({"type": "object", "required": ["url"], "properties": {
                "url": {"type": "string"},
                "offset": {"type": "integer", "description": "Caractère de départ, pour lire la suite d'une longue page"}
            }}),
        }
    }
    fn label(&self, input: &Value) -> String {
        format!("Lire {}", short(s(input, "url"), 90))
    }
    async fn assess(&self, ctx: &ToolCtx, input: &Value) -> Result<Assessment, String> {
        let url = net::check_public_url(s(input, "url"))?;
        if ctx.known_urls.lock().unwrap().contains(url.as_str()) {
            return Ok(Assessment::safe());
        }
        // Une adresse composée par le modèle pourrait faire sortir des données : on la montre.
        let host = url.host_str().unwrap_or("").to_string();
        let preview = Preview::Http { method: "GET".into(), url: url.into(), body: String::new() };
        Ok(Assessment::ask(Risk::Sensitive, "Cette adresse ne vient ni de vous ni d'une recherche.", preview)
            .grant(format!("fetch:{host}")))
    }
    async fn run(&self, _: &ToolCtx, input: &Value, _: &Assessment) -> Result<ToolOutput, String> {
        let url = net::check_public_url(s(input, "url"))?;
        let resp = PUBLIC.get(url).send().await.map_err(http_error)?;
        if !resp.status().is_success() {
            return Err(format!("Le site a répondu {}.", resp.status()));
        }
        let kind = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_lowercase();
        if !(kind.is_empty() || kind.starts_with("text/") || kind.contains("json") || kind.contains("xml")) {
            return Err(format!("Contenu non textuel ({kind})."));
        }
        let (body, cut) = net::read_limited(resp, 3_000_000).await?;
        let body = String::from_utf8_lossy(&body);
        let text = if kind.contains("html") { readable(&body) } else { body.into_owned() };
        let from = input["offset"].as_u64().unwrap_or(0) as usize;
        const PAGE: usize = 24_000;
        let total = text.chars().count();
        let mut out: String = text.chars().skip(from).take(PAGE).collect();
        if from + PAGE < total {
            let _ = write!(out, "\n\n[{total} caractères au total ; suite avec offset={}]", from + PAGE);
        }
        if cut {
            out += "\n[page coupée à 3 Mo]";
        }
        Ok(ToolOutput::text(if out.trim().is_empty() { "Page sans texte lisible.".into() } else { out }))
    }
}

pub struct HttpRequest;

struct Prepared {
    method: reqwest::Method,
    url: Url,
    connector: Option<crate::config::Connector>,
}

impl HttpRequest {
    fn prepare(ctx: &ToolCtx, input: &Value) -> Result<Prepared, String> {
        let method = reqwest::Method::from_bytes(s(input, "method").as_bytes()).map_err(|_| "Méthode invalide.")?;
        let raw = s(input, "url").trim();
        let name = s(input, "connector").trim();
        if name.is_empty() {
            let url = Url::parse(raw).map_err(|_| "URL complète attendue, ou nom de connecteur.")?;
            if !matches!(url.scheme(), "http" | "https") {
                return Err("Seules les adresses http et https sont acceptées.".into());
            }
            return Ok(Prepared { method, url, connector: None });
        }
        let list = &ctx.settings.connectors;
        let c = list.iter().find(|c| c.name.eq_ignore_ascii_case(name)).ok_or_else(|| {
            let names: Vec<_> = list.iter().map(|c| c.name.as_str()).collect();
            format!("Connecteur inconnu. Disponibles : {}", if names.is_empty() { "aucun".into() } else { names.join(", ") })
        })?;
        let base = Url::parse(&format!("{}/", c.base_url.trim_end_matches('/'))).map_err(|_| "Connecteur mal configuré.")?;
        let url = base.join(raw.trim_start_matches('/')).map_err(|_| "Chemin invalide.")?;
        // Le secret du connecteur ne doit partir que vers son adresse de base.
        if url.origin() != base.origin() || !url.path().starts_with(base.path()) {
            return Err("Ce chemin sort de l'adresse du connecteur.".into());
        }
        Ok(Prepared { method, url, connector: Some(c.clone()) })
    }
}

#[async_trait]
impl Tool for HttpRequest {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "http_request",
            description: "Appelle une API HTTP. Avec `connector`, `url` est un chemin relatif à l'adresse du connecteur et l'authentification est ajoutée automatiquement. Les connecteurs disponibles sont listés dans le contexte.",
            schema: json!({"type": "object", "required": ["method", "url"], "properties": {
                "method": {"type": "string", "enum": ["GET", "POST", "PUT", "PATCH", "DELETE"]},
                "url": {"type": "string"},
                "connector": {"type": "string"},
                "headers": {"type": "object", "description": "En-têtes supplémentaires, valeurs en texte"},
                "json": {"description": "Corps JSON"}
            }}),
        }
    }
    fn label(&self, input: &Value) -> String {
        let c = s(input, "connector");
        let via = if c.is_empty() { String::new() } else { format!(" ({c})") };
        format!("{} {}{via}", s(input, "method"), short(s(input, "url"), 80))
    }
    async fn assess(&self, ctx: &ToolCtx, input: &Value) -> Result<Assessment, String> {
        let p = Self::prepare(ctx, input)?;
        let mut body = String::new();
        if let Some(h) = input["headers"].as_object().filter(|h| !h.is_empty()) {
            for (k, v) in h {
                let _ = writeln!(body, "{k}: {}", v.as_str().unwrap_or(""));
            }
        }
        if !input["json"].is_null() {
            body += &serde_json::to_string_pretty(&input["json"]).unwrap_or_default();
        }
        let read = p.method == reqwest::Method::GET;
        let origin = p.url.origin().ascii_serialization();
        let preview = Preview::Http { method: p.method.to_string(), url: p.url.into(), body };
        Ok(if read {
            Assessment::ask(Risk::Sensitive, "Lecture sur un service externe.", preview).grant(format!("get:{origin}"))
        } else {
            Assessment::ask(Risk::Critical, "Cette requête peut modifier des données sur le service.", preview)
        })
    }
    async fn run(&self, ctx: &ToolCtx, input: &Value, _: &Assessment) -> Result<ToolOutput, String> {
        let p = Self::prepare(ctx, input)?;
        let shown = p.url.to_string();
        let mut req = API.request(p.method.clone(), p.url);
        let auth = p.connector.as_ref().map(|c| c.auth_header.trim()).unwrap_or("");
        for (k, v) in input["headers"].as_object().into_iter().flatten() {
            if !k.eq_ignore_ascii_case(auth) && !k.eq_ignore_ascii_case("host") {
                req = req.header(k, v.as_str().ok_or("Les en-têtes doivent être du texte.")?);
            }
        }
        if let Some(c) = p.connector.as_ref().filter(|_| !auth.is_empty()) {
            let secret = ctx
                .secrets
                .get(&format!("connector:{}", c.id))?
                .ok_or_else(|| format!("Aucun secret enregistré pour le connecteur {}.", c.name))?;
            let mut value = reqwest::header::HeaderValue::from_str(&format!("{}{secret}", c.auth_prefix))
                .map_err(|_| "Le secret du connecteur contient des caractères invalides.")?;
            value.set_sensitive(true);
            req = req.header(auth, value);
        }
        if !input["json"].is_null() {
            req = req.json(&input["json"]);
        }
        let resp = req.send().await.map_err(http_error)?;
        let status = resp.status();
        let location = resp.headers().get("location").and_then(|v| v.to_str().ok()).map(str::to_string);
        let (body, cut) = net::read_limited(resp, 1_000_000).await?;
        let mut text = format!("Statut : {status}\n");
        if let Some(l) = location {
            let _ = writeln!(text, "Redirection non suivie vers : {l}");
        }
        text += "\n";
        text += &String::from_utf8_lossy(&body);
        if cut {
            text += "\n[réponse coupée à 1 Mo]";
        }
        Ok(ToolOutput {
            text,
            failed: !(status.is_success() || status.is_redirection()),
            effects: vec![Effect::HttpSent { method: p.method.to_string(), url: shown, status: status.as_u16() }],
            signal: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_les_resultats_duckduckgo() {
        let html = r#"<div class="result results_links"><h2><a class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fwww.rust%2Dlang.org%2F&amp;rut=x">Rust <b>lang</b></a></h2><a class="result__snippet">Un langage</a></div>
            <div class="result result--ad"><a class="result__a" href="https://pub.example">Pub</a></div>"#;
        let hits = parse_duckduckgo(html);
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].title.as_str(), hits[0].url.as_str(), hits[0].snippet.as_str()), ("Rust lang", "https://www.rust-lang.org/", "Un langage"));
    }

    #[test]
    fn extrait_le_texte() {
        let t = readable("<title>T</title><body><nav>menu</nav><main><h1>Un</h1><p>Deux <b>trois</b>.</p><ul><li>a</li><li>b</li></ul><script>x()</script><pre>a\n  b</pre></main></body>");
        assert_eq!(t, "Titre : T\n\n# Un\n\nDeux trois.\n\n- a\n- b\n\n```\na\n  b\n```");
    }
}
