//! Agit sur l'ordinateur de l'utilisateur : ouvre un site ou une application, sous ses yeux.

use super::*;
use crate::security::process::{self, End};
use serde::Deserialize;
use serde_json::json;
use std::time::Duration;
use url::Url;

/// Adresse web à ouvrir. Un autre protocole pourrait lancer un programme avec des arguments.
fn web_url(raw: &str) -> Result<Url, String> {
    let url = Url::parse(raw.trim()).map_err(|_| trf!("URL invalide : {raw}", "Invalid URL: {raw}"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(tr!("Seules les adresses http et https sont acceptées.", "Only http and https addresses are accepted.").into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(tr!("Les identifiants dans l'URL ne sont pas acceptés.", "Credentials in the URL are not accepted.").into());
    }
    Ok(url)
}

pub struct OpenUrl;

#[async_trait]
impl Tool for OpenUrl {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "open_url",
            description: tr!("Ouvre une page web dans le navigateur de l'utilisateur, à l'écran. À utiliser quand il veut voir la page ou s'en servir, par exemple ouvrir YouTube ou une recherche. Tu ne vois pas la page : pour en lire le contenu, utilise `fetch_url`.", "Opens a web page in the user's browser, on screen. Use it when they want to see or use the page, for example to open YouTube or a search. You do not see the page: to read its content, use `fetch_url`."),
            schema: json!({"type": "object", "required": ["url"], "properties": {
                "url": {"type": "string", "description": tr!("Adresse complète, http ou https", "Full address, http or https")}
            }}),
        }
    }
    fn label(&self, input: &Value) -> String {
        trf!("Ouvrir {} dans le navigateur", "Open {} in the browser", short(s(input, "url"), 90))
    }
    async fn assess(&self, _: &ToolCtx, input: &Value) -> Result<Assessment, String> {
        let url = web_url(s(input, "url"))?;
        let host = url.host_str().unwrap_or("").to_string();
        // Le navigateur est connecté aux comptes de l'utilisateur : même une adresse connue se confirme.
        Ok(Assessment::ask(Risk::Sensitive, tr!("La page s'ouvrira dans votre navigateur, avec vos comptes connectés.", "The page will open in your browser, with your signed-in accounts."), Preview::Text { text: url.into() })
            .grant(format!("open:{host}")))
    }
    async fn run(&self, _: &ToolCtx, input: &Value, _: &Assessment) -> Result<ToolOutput, String> {
        let url = web_url(s(input, "url"))?;
        tauri_plugin_opener::open_url(url.as_str(), None::<&str>).map_err(|e| trf!("Ouverture impossible : {e}", "Could not open: {e}"))?;
        Ok(ToolOutput::text(trf!("{url} est ouvert dans le navigateur de l'utilisateur.", "{url} is open in the user's browser.")).effect(Effect::Opened { target: url.into() }))
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct App {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "AppID")]
    id: String,
}

/// Applications du menu Démarrer. L'agent ne peut rien lancer d'autre, ni ajouter d'arguments.
async fn installed(cancel: &CancellationToken) -> Result<Vec<App>, String> {
    let out = process::run("ConvertTo-Json -Compress @(Get-StartApps | Select-Object Name, AppID)", &std::env::temp_dir(), Duration::from_secs(30), cancel, &|_| {}).await?;
    if out.end != End::Exited(0) {
        return Err(tr!("La liste des applications est indisponible.", "The list of applications is unavailable.").into());
    }
    serde_json::from_str(out.output.trim()).map_err(|_| tr!("La liste des applications est illisible.", "The list of applications is unreadable.").into())
}

/// Le nom exact d'abord, sinon la seule application dont le nom contient `name`.
fn choose<'a>(apps: &'a [App], name: &str) -> Result<&'a App, String> {
    let low = name.trim().to_lowercase();
    if low.is_empty() {
        return Err(tr!("Donne le nom de l'application.", "Give the name of the application.").into());
    }
    if let Some(a) = apps.iter().find(|a| a.name.to_lowercase() == low) {
        return Ok(a);
    }
    let found: Vec<&App> = apps.iter().filter(|a| a.name.to_lowercase().contains(&low)).collect();
    match found[..] {
        [one] => Ok(one),
        [] => Err(trf!("Aucune application « {name} » dans le menu Démarrer. Essaie son nom dans l'autre langue, ou demande-le à l'utilisateur.", "No application \"{name}\" in the Start menu. Try its name in the other language, or ask the user.")),
        _ => {
            let names: Vec<_> = found.iter().take(10).map(|a| a.name.as_str()).collect();
            Err(trf!("Plusieurs applications correspondent : {}. Donne le nom exact.", "Several applications match: {}. Give the exact name.", names.join(", ")))
        }
    }
}

pub struct OpenApp;

#[async_trait]
impl Tool for OpenApp {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "open_app",
            description: tr!("Ouvre une application installée, comme depuis le menu Démarrer. Elle s'affiche à l'écran de l'utilisateur ; tu ne la vois pas et tu ne peux pas agir dedans.", "Opens an installed application, as from the Start menu. It appears on the user's screen; you do not see it and cannot act inside it."),
            schema: json!({"type": "object", "required": ["name"], "properties": {
                "name": {"type": "string", "description": tr!("Nom affiché dans le menu Démarrer", "Name shown in the Start menu")}
            }}),
        }
    }
    fn label(&self, input: &Value) -> String {
        trf!("Ouvrir l'application {}", "Open the application {}", short(s(input, "name"), 60))
    }
    async fn assess(&self, ctx: &ToolCtx, input: &Value) -> Result<Assessment, String> {
        let apps = installed(&ctx.cancel).await?;
        let app = choose(&apps, s(input, "name"))?;
        let mut a = Assessment::ask(Risk::Sensitive, tr!("L'application s'ouvrira sur votre écran.", "The application will open on your screen."), Preview::Text { text: app.name.clone() })
            .grant(format!("app:{}", app.id));
        // L'application lancée est exactement celle qui a été affichée.
        a.fingerprint = Some(app.id.clone());
        Ok(a)
    }
    async fn run(&self, _: &ToolCtx, _: &Value, approved: &Assessment) -> Result<ToolOutput, String> {
        let (Some(id), Preview::Text { text: name }) = (&approved.fingerprint, &approved.preview) else { return Err(tr!("Aperçu manquant.", "Missing preview.").into()) };
        // Lancée par l'Explorateur, l'application survit à la fin de la tâche.
        std::process::Command::new("explorer.exe")
            .arg(format!("shell:AppsFolder\\{id}"))
            .spawn()
            .map_err(|e| trf!("Ouverture impossible : {e}", "Could not open: {e}"))?;
        Ok(ToolOutput::text(trf!("Ouverture de {name} demandée à Windows.", "Windows was asked to open {name}.")).effect(Effect::Opened { target: name.clone() }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn n_ouvre_que_des_adresses_web() {
        assert_eq!(web_url(" https://www.youtube.com/results?search_query=chat ").unwrap().as_str(), "https://www.youtube.com/results?search_query=chat");
        for bad in ["file:///C:/Windows/System32/calc.exe", "ms-settings:privacy", "javascript:alert(1)", "C:\\Windows\\notepad.exe", "youtube", "https://a:b@exemple.com"] {
            assert!(web_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn choisit_l_application_sans_deviner() {
        let apps: Vec<App> = ["Discord", "Discord PTB", "Microsoft Edge", "Word", "WordPad"].map(|n| App { name: n.into(), id: n.to_uppercase() }).into();
        assert_eq!(choose(&apps, " discord ").unwrap().id, "DISCORD");
        assert_eq!(choose(&apps, "edge").unwrap().id, "MICROSOFT EDGE");
        assert!(choose(&apps, "wor").unwrap_err().contains("Word, WordPad"));
        assert!(choose(&apps, "Steam").is_err() && choose(&apps, " ").is_err());
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn liste_les_applications_installees() {
        let apps = installed(&CancellationToken::new()).await.unwrap();
        assert!(!apps.is_empty() && apps.iter().all(|a| !a.id.is_empty()));
    }
}
