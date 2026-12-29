use super::*;
use crate::security::{
    paths,
    process::{self, End},
};
use regex::Regex;
use serde_json::json;
use std::{fmt::Write as _, sync::LazyLock, time::Duration};

fn assess_command(command: &str, cwd: &Path) -> Result<Assessment, String> {
    if command.trim().is_empty() {
        return Err(tr!("La commande est vide.", "The command is empty.").into());
    }
    if let Some(why) = process::blocked_reason(command) {
        return Err(trf!("Commande bloquée par MOCHI : {why}. Si c'est voulu, l'utilisateur doit la lancer lui-même.", "Command blocked by MOCHI: {why}. If this is intended, the user must run it themselves."));
    }
    let preview = Preview::Command { command: command.into(), cwd: cwd.display().to_string() };
    if paths::touches_own_code(command, cwd) {
        return Ok(Assessment::ask(Risk::Critical, paths::own_code_reason(), preview));
    }
    // L'autorisation « pour la tâche » ne vaut que pour cette commande exacte, dans ce dossier.
    Ok(Assessment::ask(Risk::Sensitive, tr!("La commande s'exécute avec vos droits d'utilisateur.", "The command runs with your user permissions."), preview)
        .grant(format!("cmd:{}:{command}", cwd.display())))
}

async fn execute(ctx: &ToolCtx, command: &str, cwd: &Path, secs: u64) -> Result<(process::Outcome, Effect), String> {
    let out = ctx.output.clone();
    let result = process::run(command, cwd, Duration::from_secs(secs), &ctx.cancel, &move |c| out(c)).await?;
    let exit_code = if let End::Exited(c) = result.end { Some(c) } else { None };
    Ok((result, Effect::Command { command: command.into(), exit_code }))
}

fn describe(end: End, secs: u64) -> String {
    match end {
        End::Exited(0) => tr!("Code de sortie : 0 (succès)", "Exit code: 0 (success)").into(),
        End::Exited(c) => trf!("Code de sortie : {c} (échec)", "Exit code: {c} (failure)"),
        End::TimedOut => trf!("Commande arrêtée après {secs} s", "Command stopped after {secs} s"),
        End::Cancelled => tr!("Commande arrêtée par l'utilisateur", "Command stopped by the user").into(),
    }
}

pub struct RunCommand;

#[async_trait]
impl Tool for RunCommand {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "run_command",
            description: if cfg!(windows) {
                tr!("Exécute une commande Windows PowerShell 5.1 dans le dossier de travail et renvoie sa sortie et son code. Non interactive : aucune saisie possible, et tout processus laissé en arrière-plan est arrêté à la fin. Enchaîne avec `;` (`&&` n'existe pas dans cette version). Pour lire ou modifier des fichiers, utilise les outils de fichiers.", "Runs a Windows PowerShell 5.1 command in the working folder and returns its output and exit code. Non-interactive: no input is possible, and any process left in the background is stopped at the end. Chain with `;` (`&&` does not exist in this version). To read or modify files, use the file tools.")
            } else {
                tr!("Exécute une commande dans le shell `sh`, dans le dossier de travail, et renvoie sa sortie et son code. Non interactive : aucune saisie possible, et tout processus laissé en arrière-plan est arrêté à la fin. Pour lire ou modifier des fichiers, utilise les outils de fichiers.", "Runs a command in the `sh` shell, in the working folder, and returns its output and exit code. Non-interactive: no input is possible, and any process left in the background is stopped at the end. To read or modify files, use the file tools.")
            },
            schema: json!({"type": "object", "required": ["command"], "properties": {
                "command": {"type": "string"},
                "cwd": {"type": "string", "description": tr!("Sous-dossier où l'exécuter", "Subfolder to run it in")},
                "timeout_seconds": {"type": "integer", "description": tr!("Délai maximal, borné par les réglages", "Maximum time, capped by the settings")}
            }}),
        }
    }
    fn label(&self, input: &Value) -> String {
        trf!("Exécuter {}", "Run {}", short(s(input, "command"), 90))
    }
    async fn assess(&self, ctx: &ToolCtx, input: &Value) -> Result<Assessment, String> {
        assess_command(s(input, "command"), &paths::resolve(ctx.root()?, s(input, "cwd"))?)
    }
    async fn run(&self, ctx: &ToolCtx, input: &Value, _: &Assessment) -> Result<ToolOutput, String> {
        let cwd = paths::resolve(ctx.root()?, s(input, "cwd"))?;
        let max = ctx.settings.command_timeout_secs;
        let secs = input["timeout_seconds"].as_u64().unwrap_or(max).clamp(1, max);
        let (r, effect) = execute(ctx, s(input, "command"), &cwd, secs).await?;
        let body = if r.output.trim().is_empty() { tr!("[aucune sortie]", "[no output]") } else { r.output.trim_end() };
        Ok(ToolOutput {
            text: format!("{}\n\n{body}", describe(r.end, secs)),
            failed: r.end != End::Exited(0),
            effects: vec![effect],
            ..Default::default()
        })
    }
}

pub struct Diagnose;

/// Choisit la commande de vérification selon les fichiers présents.
fn check_command(dir: &Path, kind: &str) -> Result<String, String> {
    let has = |f: &str| dir.join(f).exists();
    if has("Cargo.toml") {
        return Ok(match kind {
            "test" => "cargo test --color never",
            "lint" => "cargo clippy --all-targets --message-format short --color never",
            _ => "cargo check --all-targets --message-format short --color never",
        }
        .into());
    }
    if has("package.json") {
        let v: Value = std::fs::read_to_string(dir.join("package.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .ok_or(tr!("package.json est illisible.", "package.json is unreadable."))?;
        let names: &[&str] = match kind {
            "test" => &["test"],
            "lint" => &["lint"],
            _ => &["typecheck", "type-check", "check"],
        };
        if let Some(n) = names.iter().find(|n| v["scripts"][**n].is_string()) {
            return Ok(format!("npm run --silent {n}"));
        }
        if kind == "check" && has("tsconfig.json") {
            return Ok("npx --no-install tsc --noEmit --pretty false".into());
        }
        if kind == "check" && v["scripts"]["build"].is_string() {
            return Ok("npm run --silent build".into());
        }
        return Err(trf!("package.json ne définit pas de script pour « {kind} ».", "package.json does not define a script for \"{kind}\"."));
    }
    if has("go.mod") {
        return Ok(if kind == "test" { "go test ./..." } else { "go vet ./..." }.into());
    }
    let python = has("pyproject.toml")
        || has("requirements.txt")
        || std::fs::read_dir(dir).is_ok_and(|d| d.flatten().any(|e| e.path().extension().is_some_and(|x| x == "py")));
    if python {
        // Hors de Windows, `python` n'existe pas toujours.
        let python = if cfg!(windows) { "python" } else { "python3" };
        return match kind {
            "test" if has("tests") => Ok(format!("{python} -m unittest discover -s tests -t .")),
            "test" => Ok(format!("{python} -m unittest discover")),
            "lint" => Err(tr!("Aucun lint par défaut pour Python : utilise `run_command` avec l'outil du projet.", "No default lint for Python: use `run_command` with the project's tool.").into()),
            _ => Ok(format!("{python} -m compileall -q .")),
        };
    }
    Err(tr!("Type de projet non reconnu. Utilise `run_command` avec la commande adaptée, ou précise `path`.", "Project type not recognized. Use `run_command` with the right command, or specify `path`.").into())
}

/// Repère `fichier:ligne:col: message`, `fichier(ligne,col): message` et le format Python.
fn problems(output: &str) -> Vec<String> {
    static LINE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r#"(?m)^\s*(?:(?P<a>[^\s:(][^:(\n]*\.\w+):(?P<al>\d+)(?::\d+)?:?\s+(?P<am>\S.*)|(?P<b>[^\s(][^(\n]*\.\w+)\((?P<bl>\d+),\d+\):\s*(?P<bm>.+)|File "(?P<c>[^"]+)", line (?P<cl>\d+).*)$"#,
        )
        .unwrap()
    });
    let mut out: Vec<String> = vec![];
    for c in LINE.captures_iter(output) {
        let g = |k: &str| c.name(k).map(|m| m.as_str().trim().to_string());
        let item = if let Some(f) = g("a") {
            format!("{f}:{} {}", g("al").unwrap_or_default(), g("am").unwrap_or_default())
        } else if let Some(f) = g("b") {
            format!("{f}:{} {}", g("bl").unwrap_or_default(), g("bm").unwrap_or_default())
        } else {
            format!("{}:{}", g("c").unwrap_or_default(), g("cl").unwrap_or_default())
        };
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

#[async_trait]
impl Tool for Diagnose {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "diagnose",
            description: tr!("Détecte le type de projet (Rust, Node, Go, Python), lance la vérification adaptée et extrait les erreurs avec leur fichier et leur ligne. `check` compile ou vérifie les types, `lint` analyse le style, `test` lance les tests.", "Detects the project type (Rust, Node, Go, Python), runs the appropriate check and extracts errors with their file and line. `check` compiles or checks types, `lint` analyzes style, `test` runs the tests."),
            schema: json!({"type": "object", "required": ["kind"], "properties": {
                "kind": {"type": "string", "enum": ["check", "lint", "test"]},
                "path": {"type": "string", "description": tr!("Dossier contenant le manifeste, `.` par défaut", "Folder containing the manifest, `.` by default")}
            }}),
        }
    }
    fn label(&self, input: &Value) -> String {
        match s(input, "kind") {
            "test" => tr!("Lancer les tests", "Run the tests"),
            "lint" => tr!("Lancer le lint", "Run the linter"),
            _ => tr!("Vérifier la compilation", "Check compilation"),
        }
        .into()
    }
    async fn assess(&self, ctx: &ToolCtx, input: &Value) -> Result<Assessment, String> {
        let dir = paths::resolve(ctx.root()?, s(input, "path"))?;
        assess_command(&check_command(&dir, s(input, "kind"))?, &dir)
    }
    async fn run(&self, ctx: &ToolCtx, input: &Value, approved: &Assessment) -> Result<ToolOutput, String> {
        let dir = paths::resolve(ctx.root()?, s(input, "path"))?;
        // La commande exécutée est exactement celle qui a été affichée.
        let Preview::Command { command, .. } = &approved.preview else { return Err(tr!("Aperçu manquant.", "Missing preview.").into()) };
        let secs = ctx.settings.command_timeout_secs;
        let (r, effect) = execute(ctx, command, &dir, secs).await?;
        let found = problems(&r.output);
        let mut text = trf!("Commande : {command}\n{}\n", "Command: {command}\n{}\n", describe(r.end, secs));
        if !found.is_empty() {
            let _ = tr_writeln!(text, "\nEmplacements signalés ({}) :", "\nReported locations ({}):", found.len());
            for p in found.iter().take(60) {
                let _ = writeln!(text, "- {p}");
            }
        }
        let _ = tr_write!(text, "\nSortie :\n{}", "\nOutput:\n{}", if r.output.trim().is_empty() { tr!("[aucune sortie]", "[no output]") } else { r.output.trim_end() });
        Ok(ToolOutput { text, failed: r.end != End::Exited(0), effects: vec![effect], ..Default::default() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extrait_les_erreurs() {
        let out = "src\\main.rs:3:5: error[E0425]: cannot find value `x`\nsrc/app.ts(12,7): error TS2322: Type\n  File \"C:\\p\\main.py\", line 8, in <module>\nrien ici\nFinished dev in 0.3s";
        assert_eq!(
            problems(out),
            ["src\\main.rs:3 error[E0425]: cannot find value `x`", "src/app.ts:12 error TS2322: Type", "C:\\p\\main.py:8"]
        );
    }
}
