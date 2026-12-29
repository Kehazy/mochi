use super::*;
use crate::security::paths;
use serde_json::json;
use std::{collections::BTreeMap, fmt::Write as _, fs};

fn language(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "rs" => "Rust",
        "ts" | "tsx" | "mts" | "cts" => "TypeScript",
        "js" | "jsx" | "mjs" | "cjs" => "JavaScript",
        "py" => "Python",
        "go" => "Go",
        "java" => "Java",
        "kt" | "kts" => "Kotlin",
        "cs" => "C#",
        "c" | "h" => "C",
        "cpp" | "cc" | "cxx" | "hpp" => "C++",
        "swift" => "Swift",
        "php" => "PHP",
        "rb" => "Ruby",
        "lua" | "luau" => "Lua",
        "html" | "htm" => "HTML",
        "css" | "scss" | "sass" | "less" => "CSS",
        "vue" => "Vue",
        "svelte" => "Svelte",
        "sql" => "SQL",
        "sh" | "ps1" | "bat" | "cmd" => "Scripts",
        "md" | "mdx" => "Markdown",
        _ => return None,
    })
}

const MANIFESTS: &[&str] = &[
    "Cargo.toml", "package.json", "pyproject.toml", "requirements.txt", "go.mod", "pom.xml", "build.gradle",
    "build.gradle.kts", "composer.json", "Gemfile", "CMakeLists.txt", "Makefile", "Dockerfile", "docker-compose.yml",
    "tsconfig.json", "tauri.conf.json",
];

fn analyze(root: &Path, dir: &Path, cancel: &CancellationToken) -> Result<String, String> {
    let mut langs: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    let (mut manifests, mut tests, mut biggest) = (vec![], 0, vec![]);
    let (mut files, mut todos, mut has_readme) = (0, 0, false);
    for e in super::files::walker(dir).flatten().filter(|e| e.file_type().is_some_and(|t| t.is_file())) {
        if cancel.is_cancelled() {
            return Err(tr!("Analyse arrêtée.", "Analysis stopped.").into());
        }
        files += 1;
        if files > 20_000 {
            break;
        }
        let shown = paths::display(root, e.path());
        let name = e.file_name().to_string_lossy().into_owned();
        let low = shown.to_lowercase();
        if MANIFESTS.contains(&name.as_str()) || name.ends_with(".csproj") || name.ends_with(".sln") {
            manifests.push(shown.clone());
        }
        has_readme |= name.to_lowercase().starts_with("readme");
        if low.contains(".test.") || low.contains(".spec.") || low.contains("_test.") || low.starts_with("tests/") || low.contains("/tests/") || name.starts_with("test_") {
            tests += 1;
        }
        let ext = e.path().extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
        let Some(lang) = language(&ext) else { continue };
        if e.metadata().map(|m| m.len()).unwrap_or(u64::MAX) > 2_000_000 {
            continue;
        }
        let Ok(text) = fs::read_to_string(e.path()) else { continue };
        let lines = text.lines().count();
        let entry = langs.entry(lang).or_default();
        entry.0 += 1;
        entry.1 += lines;
        if lang != "Markdown" {
            todos += text.matches("TODO").count() + text.matches("FIXME").count();
            biggest.push((lines, shown));
        }
    }
    let mut out = trf!("Dossier : {}\nFichiers : {files}\n\nLangages (fichiers, lignes) :\n", "Folder: {}\nFiles: {files}\n\nLanguages (files, lines):\n", dir.display());
    let mut sorted: Vec<_> = langs.into_iter().collect();
    sorted.sort_by_key(|(_, (_, lines))| std::cmp::Reverse(*lines));
    for (l, (n, lines)) in sorted {
        let _ = tr_writeln!(out, "- {l} : {n}, {lines}", "- {l}: {n}, {lines}");
    }
    let _ = tr_writeln!(out, "\nManifestes : {}", "\nManifests: {}", if manifests.is_empty() { tr!("aucun", "none").into() } else { manifests.join(", ") });
    for m in manifests.iter().filter(|m| m.ends_with("package.json")).take(5) {
        let parsed = fs::read_to_string(root.join(m)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
        if let Some(v) = parsed {
            let names = |k: &str| v[k].as_object().map(|o| o.keys().cloned().collect::<Vec<_>>().join(", ")).unwrap_or_default();
            let _ = tr_writeln!(out, "- {m} : scripts [{}] ; dépendances [{}]", "- {m}: scripts [{}]; dependencies [{}]", names("scripts"), names("dependencies"));
        }
    }
    biggest.sort_by(|a, b| b.cmp(a));
    let _ = tr_writeln!(out, "\nPlus gros fichiers :", "\nLargest files:");
    for (lines, p) in biggest.iter().take(8) {
        let _ = tr_writeln!(out, "- {p} ({lines} lignes)", "- {p} ({lines} lines)");
    }
    let yes = |b: bool| if b { tr!("oui", "yes") } else { tr!("non", "no") };
    let _ = tr_writeln!(
        out,
        "\nFichiers de test : {tests}\nTODO et FIXME : {todos}\nREADME : {}\nDépôt Git : {}", "\nTest files: {tests}\nTODO and FIXME: {todos}\nREADME: {}\nGit repository: {}",
        yes(has_readme),
        yes(dir.join(".git").exists())
    );
    Ok(out)
}

pub struct AnalyzeProject;

#[async_trait]
impl Tool for AnalyzeProject {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "analyze_project",
            description: tr!("Donne une vue d'ensemble du projet : langages, manifestes, scripts, dépendances, plus gros fichiers, tests, TODO. Bon point de départ avant de lire le code.", "Gives an overview of the project: languages, manifests, scripts, dependencies, largest files, tests, TODOs. A good starting point before reading the code."),
            schema: json!({"type": "object", "properties": {"path": {"type": "string", "description": tr!("Sous-dossier, `.` par défaut", "Subfolder, `.` by default")}}}),
        }
    }
    fn label(&self, _: &Value) -> String {
        tr!("Analyser la structure du projet", "Analyze the project structure").into()
    }
    async fn run(&self, ctx: &ToolCtx, input: &Value, _: &Assessment) -> Result<ToolOutput, String> {
        let root = ctx.root()?.to_path_buf();
        let dir = paths::resolve(&root, s(input, "path"))?;
        let cancel = ctx.cancel.clone();
        tokio::task::spawn_blocking(move || analyze(&root, &dir, &cancel).map(ToolOutput::text))
            .await
            .map_err(|e| e.to_string())?
    }
}

pub struct CreateProject;

fn template(kind: &str, name: &str) -> Vec<(&'static str, String)> {
    let (hello, lang) = tr!(("Bonjour depuis", "fr"), ("Hello from", "en"));
    match kind {
        "rust" => vec![
            ("Cargo.toml", format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n")),
            ("src/main.rs", format!("fn greeting() -> String {{\n    \"{hello} {name}\".to_string()\n}}\n\nfn main() {{\n    println!(\"{{}}\", greeting());\n}}\n\n#[cfg(test)]\nmod tests {{\n    use super::*;\n\n    #[test]\n    fn greets() {{\n        assert!(greeting().contains(\"{name}\"));\n    }}\n}}\n")),
            (".gitignore", "/target\n".into()),
            ("README.md", format!("# {name}\n\n```\ncargo run\ncargo test\n```\n")),
        ],
        "python" => {
            let module = name.replace('-', "_");
            vec![
                ("pyproject.toml", format!("[project]\nname = \"{name}\"\nversion = \"0.1.0\"\nrequires-python = \">=3.10\"\n")),
                ("main.py", format!("def greeting() -> str:\n    return \"{hello} {name}\"\n\n\nif __name__ == \"__main__\":\n    print(greeting())\n")),
                ("tests/test_main.py", format!("import unittest\n\nfrom main import greeting\n\n\nclass GreetingTest(unittest.TestCase):\n    def test_{module}(self):\n        self.assertIn(\"{name}\", greeting())\n\n\nif __name__ == \"__main__\":\n    unittest.main()\n")),
                (".gitignore", "__pycache__/\n.venv/\n".into()),
                ("README.md", format!("# {name}\n\n```\npython main.py\npython -m unittest discover -s tests -t .\n```\n")),
            ]
        }
        "node" => vec![
            ("package.json", format!("{{\n  \"name\": \"{name}\",\n  \"version\": \"0.1.0\",\n  \"private\": true,\n  \"type\": \"module\",\n  \"scripts\": {{\n    \"start\": \"node src/index.js\",\n    \"test\": \"node --test\"\n  }}\n}}\n")),
            ("src/greeting.js", format!("export function greeting() {{\n  return \"{hello} {name}\";\n}}\n")),
            ("src/index.js", "import { greeting } from \"./greeting.js\";\n\nconsole.log(greeting());\n".into()),
            ("test/greeting.test.js", format!("import assert from \"node:assert/strict\";\nimport test from \"node:test\";\nimport {{ greeting }} from \"../src/greeting.js\";\n\ntest(\"greets\", () => {{\n  assert.match(greeting(), /{name}/);\n}});\n")),
            (".gitignore", "node_modules/\n".into()),
            ("README.md", format!("# {name}\n\n```\nnpm start\nnpm test\n```\n")),
        ],
        _ => vec![
            ("index.html", format!("<!doctype html>\n<html lang=\"{lang}\">\n  <head>\n    <meta charset=\"utf-8\" />\n    <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\" />\n    <title>{name}</title>\n    <link rel=\"stylesheet\" href=\"style.css\" />\n  </head>\n  <body>\n    <main>\n      <h1>{name}</h1>\n    </main>\n    <script type=\"module\" src=\"main.js\"></script>\n  </body>\n</html>\n")),
            ("style.css", "body {\n  margin: 0;\n  font-family: system-ui, sans-serif;\n}\n\nmain {\n  max-width: 60rem;\n  margin: 0 auto;\n  padding: 2rem 1rem;\n}\n".into()),
            ("main.js", "document.documentElement.classList.add(\"ready\");\n".into()),
            ("README.md", trf!("# {name}\n\nOuvrir `index.html` avec un serveur local.\n", "# {name}\n\nOpen `index.html` with a local server.\n")),
        ],
    }
}

impl CreateProject {
    fn target(ctx: &ToolCtx, input: &Value) -> Result<(PathBuf, String), String> {
        let name = s(input, "name").trim();
        let ok = name.starts_with(|c: char| c.is_ascii_lowercase())
            && name.len() <= 50
            && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !ok {
            return Err(tr!("Le nom doit commencer par une minuscule et ne contenir que des minuscules, chiffres et tirets.", "The name must start with a lowercase letter and contain only lowercase letters, digits and hyphens.").into());
        }
        let dir = paths::resolve(ctx.root()?, name)?;
        if dir.exists() {
            return Err(trf!("« {name} » existe déjà.", "\"{name}\" already exists."));
        }
        Ok((dir, name.to_string()))
    }
}

#[async_trait]
impl Tool for CreateProject {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "create_project",
            description: tr!("Crée un squelette de projet qui fonctionne, avec un test, dans un nouveau sous-dossier. Complète-le ensuite avec les outils de fichiers.", "Creates a working project skeleton, with a test, in a new subfolder. Then complete it with the file tools."),
            schema: json!({"type": "object", "required": ["kind", "name"], "properties": {
                "kind": {"type": "string", "enum": ["rust", "python", "node", "web"]},
                "name": {"type": "string", "description": tr!("minuscules, chiffres et tirets", "lowercase letters, digits and hyphens")}
            }}),
        }
    }
    fn label(&self, input: &Value) -> String {
        trf!("Créer le projet {} ({})", "Create project {} ({})", s(input, "name"), s(input, "kind"))
    }
    async fn assess(&self, ctx: &ToolCtx, input: &Value) -> Result<Assessment, String> {
        let (dir, name) = Self::target(ctx, input)?;
        let list: Vec<_> = template(s(input, "kind"), &name).iter().map(|(p, _)| format!("{name}/{p}")).collect();
        let preview = Preview::Text { text: list.join("\n") };
        if paths::is_own_code(&dir) {
            return Ok(Assessment::ask(Risk::Critical, paths::own_code_reason(), preview));
        }
        Ok(Assessment::ask(Risk::Sensitive, tr!("Ces fichiers seront créés.", "These files will be created."), preview).grant("write"))
    }
    async fn run(&self, ctx: &ToolCtx, input: &Value, _: &Assessment) -> Result<ToolOutput, String> {
        let (dir, name) = Self::target(ctx, input)?;
        let mut out = ToolOutput::default();
        for (rel, content) in template(s(input, "kind"), &name) {
            let path = dir.join(rel);
            fs::create_dir_all(path.parent().unwrap_or(&dir)).map_err(|e| e.to_string())?;
            fs::write(&path, content).map_err(|e| e.to_string())?;
            let _ = tr_writeln!(out.text, "créé : {name}/{rel}", "created: {name}/{rel}");
            out.effects.push(Effect::FileCreated { path: format!("{name}/{rel}") });
        }
        Ok(out)
    }
}

pub struct ProjectTasks;

#[async_trait]
impl Tool for ProjectTasks {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "project_tasks",
            description: tr!("Gère la liste de tâches du projet ouvert. Elle est conservée d'une conversation à l'autre, contrairement au plan. Utilise-la pour le travail à faire plus tard.", "Manages the open project's task list. Unlike the plan, it is kept from one conversation to the next. Use it for work to be done later."),
            schema: json!({"type": "object", "required": ["action"], "properties": {
                "action": {"type": "string", "enum": ["list", "add", "set_status", "remove"]},
                "title": {"type": "string", "description": tr!("Pour add", "For add")},
                "id": {"type": "integer", "description": tr!("Pour set_status et remove", "For set_status and remove")},
                "status": {"type": "string", "enum": ["todo", "doing", "done"], "description": tr!("Pour set_status", "For set_status")}
            }}),
        }
    }
    fn label(&self, input: &Value) -> String {
        match s(input, "action") {
            "add" => trf!("Ajouter la tâche « {} »", "Add task \"{}\"", short(s(input, "title"), 60)),
            "set_status" => trf!("Changer l'état de la tâche {}", "Change the state of task {}", input["id"]),
            "remove" => trf!("Retirer la tâche {}", "Remove task {}", input["id"]),
            _ => tr!("Lire les tâches du projet", "Read the project's tasks").into(),
        }
    }
    async fn run(&self, ctx: &ToolCtx, input: &Value, _: &Assessment) -> Result<ToolOutput, String> {
        let ws = ctx.root()?.to_string_lossy().into_owned();
        let id = || input["id"].as_i64().ok_or(tr!("Il manque `id`.", "`id` is missing.").to_string());
        let found = |ok: bool| if ok { Ok(()) } else { Err(tr!("Tâche introuvable.", "Task not found.").to_string()) };
        let db = |e: crate::error::AppError| e.to_string();
        match s(input, "action") {
            "add" => {
                let title = s(input, "title").trim();
                if title.is_empty() {
                    return Err(tr!("Il manque `title`.", "`title` is missing.").into());
                }
                ctx.store.add_project_task(&ws, title).map_err(db)?;
            }
            "set_status" => {
                let status = s(input, "status");
                if status.is_empty() {
                    return Err(tr!("Il manque `status`.", "`status` is missing.").into());
                }
                found(ctx.store.set_project_task(&ws, id()?, status).map_err(db)?)?;
            }
            "remove" => found(ctx.store.delete_project_task(&ws, id()?).map_err(db)?)?,
            _ => {}
        }
        let tasks = ctx.store.project_tasks(&ws).map_err(db)?;
        let list: String = tasks.iter().map(|t| trf!("- [{}] {} : {}\n", "- [{}] {}: {}\n", t.id, t.status, t.title)).collect();
        Ok(ToolOutput::text(if list.is_empty() { tr!("Aucune tâche.", "No tasks.").into() } else { list }))
    }
}
