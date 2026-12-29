//! Ce qui change d'un système à l'autre : nom, applications installées, variables de l'utilisateur.

/// Nom donné au modèle, qui adapte ses commandes.
pub const NAME: &str = if cfg!(windows) {
    "Windows"
} else if cfg!(target_os = "macos") {
    "macOS"
} else {
    "Linux"
};

/// Une application que l'utilisateur peut lancer lui-même.
#[derive(Debug, Clone, PartialEq)]
pub struct App {
    pub name: String,
    /// Ce qu'il faut ouvrir : identifiant du menu Démarrer, dossier `.app` ou fichier `.desktop`.
    pub id: String,
}

pub use sys::{installed_apps, open_app};

#[cfg(windows)]
mod sys {
    use super::App;
    use crate::security::process::{self, End};
    use serde::Deserialize;
    use std::time::Duration;
    use tokio_util::sync::CancellationToken;

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct StartApp {
        name: String,
        #[serde(rename = "AppID")]
        id: String,
    }

    pub async fn installed_apps(cancel: &CancellationToken) -> Result<Vec<App>, String> {
        let out = process::run("ConvertTo-Json -Compress @(Get-StartApps | Select-Object Name, AppID)", &std::env::temp_dir(), Duration::from_secs(90), cancel, &|_| {}).await?;
        if out.end != End::Exited(0) {
            return Err(tr!("La liste des applications est indisponible.", "The list of applications is unavailable.").into());
        }
        let list: Vec<StartApp> = serde_json::from_str(out.output.trim()).map_err(|_| tr!("La liste des applications est illisible.", "The list of applications is unreadable.").to_string())?;
        Ok(list.into_iter().map(|a| App { name: a.name, id: a.id }).collect())
    }

    /// Lancée par l'Explorateur, l'application survit à la fin de la tâche.
    pub fn open_app(id: &str) -> std::io::Result<()> {
        std::process::Command::new("explorer.exe").arg(format!("shell:AppsFolder\\{id}")).spawn().map(|_| ())
    }
}

#[cfg(target_os = "macos")]
mod sys {
    use super::App;
    use std::path::{Path, PathBuf};
    use tokio_util::sync::CancellationToken;

    fn collect(dir: &Path, depth: u8, out: &mut Vec<App>) {
        for path in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
            if path.extension().is_some_and(|e| e == "app") {
                let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                out.push(App { name, id: path.to_string_lossy().into_owned() });
            } else if depth > 0 && path.is_dir() {
                collect(&path, depth - 1, out);
            }
        }
    }

    pub async fn installed_apps(_: &CancellationToken) -> Result<Vec<App>, String> {
        let home = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Applications"));
        let mut out = vec![];
        for dir in ["/Applications", "/System/Applications"].iter().map(PathBuf::from).chain(home) {
            collect(&dir, 1, &mut out);
        }
        Ok(out)
    }

    pub fn open_app(id: &str) -> std::io::Result<()> {
        std::process::Command::new("/usr/bin/open").arg(id).spawn().map(|_| ())
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod sys {
    use super::App;
    use std::{collections::HashSet, path::PathBuf};
    use tokio_util::sync::CancellationToken;

    /// Nom affiché d'un fichier `.desktop`, ou `None` si le menu ne le montre pas.
    pub(super) fn entry_name(text: &str) -> Option<String> {
        let mut inside = false;
        let (mut name, mut local, mut app) = (None, None, false);
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                inside = line == "[Desktop Entry]";
                continue;
            }
            let Some((key, value)) = line.split_once('=').filter(|_| inside) else { continue };
            match (key.trim(), value.trim()) {
                ("Type", v) => app = v == "Application",
                ("NoDisplay" | "Hidden", "true") => return None,
                ("Name", v) => name = Some(v.to_string()),
                (k, v) if k == tr!("Name[fr]", "Name[en]") => local = Some(v.to_string()),
                _ => {}
            }
        }
        app.then_some(local.or(name)?).filter(|n| !n.is_empty())
    }

    pub async fn installed_apps(_: &CancellationToken) -> Result<Vec<App>, String> {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let own = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or(home.map(|h| h.join(".local/share")));
        let shared = std::env::var("XDG_DATA_DIRS").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        let extra = ["/var/lib/flatpak/exports/share", "/var/lib/snapd/desktop"].map(PathBuf::from);
        let (mut out, mut seen) = (vec![], HashSet::new());
        // Le premier dossier l'emporte : un utilisateur peut remplacer une entrée du système.
        for dir in own.into_iter().chain(shared.split(':').map(PathBuf::from)).chain(extra) {
            for path in std::fs::read_dir(dir.join("applications")).into_iter().flatten().flatten().map(|e| e.path()) {
                if path.extension().is_none_or(|e| e != "desktop") || !seen.insert(path.file_name().map(ToOwned::to_owned)) {
                    continue;
                }
                if let Some(name) = std::fs::read_to_string(&path).ok().and_then(|t| entry_name(&t)) {
                    out.push(App { name, id: path.to_string_lossy().into_owned() });
                }
            }
        }
        Ok(out)
    }

    pub fn open_app(id: &str) -> std::io::Result<()> {
        use std::process::Command;
        // `gio` accompagne presque tous les bureaux ; `gtk-launch` prend le relais ailleurs.
        Command::new("gio").args(["launch", id]).spawn().map(|_| ()).or_else(|_| {
            let name = std::path::Path::new(id).file_name().unwrap_or_default();
            Command::new("gtk-launch").arg(name).spawn().map(|_| ())
        })
    }

    #[cfg(test)]
    mod tests {
        use super::entry_name;

        #[test]
        fn lit_une_entree_du_menu() {
            let text = "[Desktop Entry]\nType=Application\nName=Files\nName[fr]=Fichiers\nExec=nautilus\n[Desktop Action new]\nName=New Window\n";
            assert_eq!(entry_name(text).as_deref(), Some("Fichiers"));
            assert!(entry_name(&text.replace("Exec=", "NoDisplay=true\nExec=")).is_none());
            assert!(entry_name("[Desktop Entry]\nType=Link\nName=Site\n").is_none());
        }
    }
}

/// Variable `PATH` du terminal de l'utilisateur. Une application lancée depuis le Finder ou un menu n'a qu'un chemin
/// minimal, sans npm, cargo ni Homebrew.
#[cfg(unix)]
pub fn user_path() -> Option<&'static str> {
    use std::{process::Stdio, sync::LazyLock, time::Duration};
    const MARK: &str = "__MOCHI__";
    static PATH: LazyLock<Option<String>> = LazyLock::new(|| {
        let shell = std::env::var("SHELL").ok().filter(|s| s.starts_with('/'))?;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let out = std::process::Command::new(shell)
                .args(["-ilc", &format!("printf '{MARK}%s{MARK}' \"$PATH\"")])
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output();
            let _ = tx.send(out);
        });
        // Une configuration de terminal qui attend une réponse ne doit pas bloquer MOCHI.
        let out = rx.recv_timeout(Duration::from_secs(5)).ok()?.ok()?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        text.split(MARK).nth(1).filter(|p| p.contains('/')).map(Into::into)
    });
    PATH.as_deref()
}
