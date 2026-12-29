//! Fichiers du dossier de travail. Chaque chemin passe par `security::paths::resolve`.

use super::*;
use crate::security::paths;
use serde_json::json;
use similar::{ChangeTag, TextDiff};
use std::{
    fmt::Write as _,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
};

const MAX_FILE: u64 = 5_000_000;
const MAX_LINES: usize = 1500;

/// Parcours qui respecte `.gitignore` et saute les dossiers générés.
pub(super) fn walker(dir: &Path) -> ignore::Walk {
    ignore::WalkBuilder::new(dir)
        .hidden(false)
        .require_git(false)
        .follow_links(false)
        .filter_entry(|e| {
            !matches!(
                e.file_name().to_string_lossy().as_ref(),
                ".git" | "node_modules" | "target" | "dist" | "build" | ".next" | "__pycache__" | ".venv" | "venv" | ".idea" | ".vs"
            ) || e.depth() == 0
        })
        .build()
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tokio::task::spawn_blocking(f).await.map_err(|e| trf!("Erreur interne : {e}", "Internal error: {e}"))?
}

fn read_text(path: &Path) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|_| tr!("Fichier introuvable.", "File not found.").to_string())?;
    if meta.is_dir() {
        return Err(tr!("C'est un dossier : utilise `list_dir`.", "This is a folder: use `list_dir`.").into());
    }
    if meta.len() > MAX_FILE {
        return Err(trf!("Fichier trop volumineux ({} Mo).", "File too large ({} MB).", meta.len() / 1_000_000));
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    if bytes.iter().take(8000).any(|b| *b == 0) {
        return Err(tr!("Fichier binaire : son contenu n'est pas lisible comme du texte.", "Binary file: its content cannot be read as text.").into());
    }
    // Refuser plutôt que remplacer des octets : une réécriture abîmerait le fichier.
    String::from_utf8(bytes).map_err(|_| tr!("Ce fichier n'est pas encodé en UTF-8.", "This file is not UTF-8 encoded.").into())
}

fn hash(content: Option<&str>) -> String {
    let mut h = DefaultHasher::new();
    content.hash(&mut h);
    format!("{:x}", h.finish())
}

fn existing(path: &Path) -> Result<Option<String>, String> {
    if fs::symlink_metadata(path).is_ok() { read_text(path).map(Some) } else { Ok(None) }
}

fn diff(path: &str, old: &str, new: &str) -> (String, usize, usize) {
    let d = TextDiff::from_lines(old, new);
    let (mut added, mut removed) = (0, 0);
    for c in d.iter_all_changes() {
        match c.tag() {
            ChangeTag::Insert => added += 1,
            ChangeTag::Delete => removed += 1,
            ChangeTag::Equal => {}
        }
    }
    let text = d.unified_diff().context_radius(3).header(&format!("a/{path}"), &format!("b/{path}")).to_string();
    (text, added, removed)
}

fn write_assessment(root: &Path, path: &Path, old: Option<&str>, new: &str) -> Assessment {
    let shown = paths::display(root, path);
    let (diff, added, removed) = diff(&shown, old.unwrap_or(""), new);
    let git = paths::is_git_internal(root, path);
    let secret = paths::is_secret_file(path);
    let own = paths::is_own_code(path);
    let reason = if own {
        paths::own_code_reason()
    } else if git {
        tr!("Les fichiers internes de Git peuvent exécuter du code.", "Git's internal files can execute code.")
    } else if secret {
        tr!("Ce fichier contient probablement des secrets.", "This file probably contains secrets.")
    } else if old.is_some() {
        tr!("Le fichier existant sera modifié.", "The existing file will be modified.")
    } else {
        tr!("Un nouveau fichier sera créé.", "A new file will be created.")
    };
    let risk = if git || secret || own { Risk::Critical } else { Risk::Sensitive };
    let mut a = Assessment::ask(risk, reason, Preview::Diff { path: shown, diff, added, removed });
    if risk == Risk::Sensitive {
        a = a.grant("write");
    }
    a.fingerprint = Some(hash(old));
    a
}

fn commit(root: &Path, path: &Path, new: &str, approved: &Assessment) -> Result<ToolOutput, String> {
    let old = existing(path)?;
    if approved.fingerprint.as_deref() != Some(&hash(old.as_deref())) {
        return Err(tr!("Le fichier a changé depuis l'aperçu. Relis-le puis recommence.", "The file has changed since the preview. Read it again, then start over.").into());
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    fs::write(path, new).map_err(|e| trf!("Écriture impossible : {e}", "Could not write: {e}"))?;
    let shown = paths::display(root, path);
    let (_, added, removed) = diff(&shown, old.as_deref().unwrap_or(""), new);
    Ok(if old.is_some() {
        ToolOutput::text(trf!("{shown} modifié (+{added} −{removed}).", "{shown} modified (+{added} −{removed})."))
            .effect(Effect::FileModified { path: shown, added, removed })
    } else {
        ToolOutput::text(trf!("{shown} créé ({added} lignes).", "{shown} created ({added} lines).")).effect(Effect::FileCreated { path: shown })
    })
}

pub struct ListDir;

#[async_trait]
impl Tool for ListDir {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "list_dir",
            description: tr!("Liste les fichiers d'un dossier, sans les dossiers générés ni ce qu'ignore .gitignore.", "Lists the files in a folder, without generated folders or anything ignored by .gitignore."),
            schema: json!({"type": "object", "properties": {
                "path": {"type": "string", "description": tr!("Relatif au dossier de travail, `.` par défaut", "Relative to the working folder, `.` by default")},
                "depth": {"type": "integer", "description": tr!("Profondeur, de 1 à 6 (2 par défaut)", "Depth, from 1 to 6 (2 by default)")}
            }}),
        }
    }
    fn label(&self, input: &Value) -> String {
        let p = s(input, "path");
        trf!("Lister {}", "List {}", if p.is_empty() { tr!("le dossier", "the folder") } else { p })
    }
    async fn run(&self, ctx: &ToolCtx, input: &Value, _: &Assessment) -> Result<ToolOutput, String> {
        let root = ctx.root()?.to_path_buf();
        let dir = paths::resolve(&root, s(input, "path"))?;
        let depth = input["depth"].as_u64().unwrap_or(2).clamp(1, 6) as usize;
        blocking(move || {
            if !dir.is_dir() {
                return Err(tr!("Dossier introuvable.", "Folder not found.").into());
            }
            let mut out = String::new();
            let mut n = 0;
            for e in walker(&dir).flatten().filter(|e| e.depth() > 0 && e.depth() <= depth) {
                n += 1;
                if n > 500 {
                    out += tr!("[liste coupée à 500 entrées : précise un sous-dossier]\n", "[list cut at 500 entries: specify a subfolder]\n");
                    break;
                }
                let shown = paths::display(&root, e.path());
                if e.file_type().is_some_and(|t| t.is_dir()) {
                    let _ = writeln!(out, "{shown}/");
                } else {
                    let _ = tr_writeln!(out, "{shown} ({} o)", "{shown} ({} B)", e.metadata().map(|m| m.len()).unwrap_or(0));
                }
            }
            Ok(ToolOutput::text(if out.is_empty() { tr!("Dossier vide.", "Empty folder.").into() } else { out }))
        })
        .await
    }
}

pub struct ReadFile;

#[async_trait]
impl Tool for ReadFile {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "read_file",
            description: tr!("Lit un fichier texte. Les lignes sont numérotées ; le numéro et la tabulation ne font pas partie du fichier. Au plus 1500 lignes par appel : utilise `offset` pour la suite.", "Reads a text file. Lines are numbered; the number and the tab are not part of the file. At most 1500 lines per call: use `offset` for the rest."),
            schema: json!({"type": "object", "required": ["path"], "properties": {
                "path": {"type": "string"},
                "offset": {"type": "integer", "description": tr!("Première ligne, à partir de 1", "First line, starting at 1")},
                "limit": {"type": "integer", "description": tr!("Nombre de lignes", "Number of lines")}
            }}),
        }
    }
    fn label(&self, input: &Value) -> String {
        trf!("Lire {}", "Read {}", s(input, "path"))
    }
    async fn assess(&self, ctx: &ToolCtx, input: &Value) -> Result<Assessment, String> {
        let path = paths::resolve(ctx.root()?, s(input, "path"))?;
        Ok(if paths::is_secret_file(&path) {
            Assessment::ask(
                Risk::Critical,
                tr!("Ce fichier contient probablement des secrets. Son contenu sera envoyé au modèle.", "This file probably contains secrets. Its content will be sent to the model."),
                Preview::Text { text: paths::display(ctx.root()?, &path) },
            )
        } else {
            Assessment::safe()
        })
    }
    async fn run(&self, ctx: &ToolCtx, input: &Value, _: &Assessment) -> Result<ToolOutput, String> {
        let path = paths::resolve(ctx.root()?, s(input, "path"))?;
        let from = input["offset"].as_u64().unwrap_or(1).max(1) as usize;
        let limit = (input["limit"].as_u64().unwrap_or(MAX_LINES as u64) as usize).clamp(1, MAX_LINES);
        blocking(move || {
            let text = read_text(&path)?;
            let total = text.lines().count();
            if total == 0 {
                return Ok(ToolOutput::text(tr!("[fichier vide]", "[empty file]")));
            }
            if from > total {
                return Err(trf!("Le fichier n'a que {total} lignes.", "The file only has {total} lines."));
            }
            let mut out = String::new();
            for (i, line) in text.lines().enumerate().skip(from - 1).take(limit) {
                let _ = writeln!(out, "{}\t{line}", i + 1);
            }
            let last = (from - 1 + limit).min(total);
            if last < total {
                let _ = tr_writeln!(out, "[lignes {from} à {last} sur {total} ; suite avec offset={}]", "[lines {from} to {last} of {total}; continue with offset={}]", last + 1);
            }
            Ok(ToolOutput::text(out))
        })
        .await
    }
}

pub struct SearchFiles;

#[async_trait]
impl Tool for SearchFiles {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "search_files",
            description: tr!("Cherche une expression régulière dans les fichiers texte du projet. Renvoie `fichier:ligne: contenu`.", "Searches for a regular expression in the project's text files. Returns `file:line: content`."),
            schema: json!({"type": "object", "required": ["pattern"], "properties": {
                "pattern": {"type": "string", "description": tr!("Expression régulière (syntaxe Rust)", "Regular expression (Rust syntax)")},
                "path": {"type": "string", "description": tr!("Dossier où chercher", "Folder to search in")},
                "extension": {"type": "string", "description": tr!("Limite à une extension, par exemple ts", "Limit to one extension, for example ts")},
                "ignore_case": {"type": "boolean"}
            }}),
        }
    }
    fn label(&self, input: &Value) -> String {
        trf!("Chercher « {} »", "Search for \"{}\"", short(s(input, "pattern"), 60))
    }
    async fn run(&self, ctx: &ToolCtx, input: &Value, _: &Assessment) -> Result<ToolOutput, String> {
        let root = ctx.root()?.to_path_buf();
        let dir = paths::resolve(&root, s(input, "path"))?;
        let re = regex::RegexBuilder::new(s(input, "pattern"))
            .case_insensitive(input["ignore_case"].as_bool().unwrap_or(false))
            .build()
            .map_err(|e| trf!("Expression invalide : {e}", "Invalid expression: {e}"))?;
        let ext = s(input, "extension").trim_start_matches('.').to_lowercase();
        let cancel = ctx.cancel.clone();
        blocking(move || {
            let (mut out, mut hits, mut skipped) = (String::new(), 0, 0);
            'files: for e in walker(&dir).flatten().filter(|e| e.file_type().is_some_and(|t| t.is_file())) {
                if cancel.is_cancelled() {
                    return Err(tr!("Recherche arrêtée.", "Search stopped.").into());
                }
                let p = e.path();
                if !ext.is_empty() && p.extension().is_none_or(|x| x.to_string_lossy().to_lowercase() != ext) {
                    continue;
                }
                if paths::is_secret_file(p) {
                    skipped += 1;
                    continue;
                }
                let Ok(text) = read_text(p) else { continue };
                for (i, line) in text.lines().enumerate().filter(|(_, l)| re.is_match(l)) {
                    hits += 1;
                    if hits > 200 {
                        out += tr!("[plus de 200 résultats : précise la recherche]\n", "[more than 200 results: narrow the search]\n");
                        break 'files;
                    }
                    let line: String = line.trim().chars().take(240).collect();
                    let _ = writeln!(out, "{}:{}: {line}", paths::display(&root, p), i + 1);
                }
            }
            if out.is_empty() {
                out = tr!("Aucun résultat.\n", "No results.\n").into();
            }
            if skipped > 0 {
                let _ = tr_writeln!(out, "[{skipped} fichier(s) de secrets non parcouru(s)]", "[{skipped} secret file(s) skipped]");
            }
            Ok(ToolOutput::text(out))
        })
        .await
    }
}

pub struct WriteFile;

#[async_trait]
impl Tool for WriteFile {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "write_file",
            description: tr!("Crée un fichier ou remplace tout son contenu. Pour changer une partie d'un fichier existant, préfère `edit_file`.", "Creates a file or replaces all its content. To change part of an existing file, prefer `edit_file`."),
            schema: json!({"type": "object", "required": ["path", "content"], "properties": {
                "path": {"type": "string"}, "content": {"type": "string"}
            }}),
        }
    }
    fn label(&self, input: &Value) -> String {
        trf!("Écrire {}", "Write {}", s(input, "path"))
    }
    async fn assess(&self, ctx: &ToolCtx, input: &Value) -> Result<Assessment, String> {
        let root = ctx.root()?;
        let path = paths::resolve(root, s(input, "path"))?;
        Ok(write_assessment(root, &path, existing(&path)?.as_deref(), s(input, "content")))
    }
    async fn run(&self, ctx: &ToolCtx, input: &Value, approved: &Assessment) -> Result<ToolOutput, String> {
        let root = ctx.root()?;
        commit(root, &paths::resolve(root, s(input, "path"))?, s(input, "content"), approved)
    }
}

pub struct EditFile;

/// Applique le remplacement en conservant les fins de ligne d'origine.
fn edited(text: &str, old: &str, new: &str, all: bool) -> Result<String, String> {
    if old.is_empty() {
        return Err(tr!("`old_text` est vide. Pour créer un fichier, utilise `write_file`.", "`old_text` is empty. To create a file, use `write_file`.").into());
    }
    if old == new {
        return Err(tr!("`old_text` et `new_text` sont identiques.", "`old_text` and `new_text` are identical.").into());
    }
    let crlf = text.contains("\r\n");
    let norm = |t: &str| t.replace("\r\n", "\n");
    let (body, old, new) = (norm(text), norm(old), norm(new));
    let result = match body.matches(&old).count() {
        0 => return Err(tr!("`old_text` est introuvable. Relis le fichier : le texte doit correspondre exactement, indentation comprise.", "`old_text` was not found. Read the file again: the text must match exactly, including indentation.").into()),
        1 => body.replacen(&old, &new, 1),
        _ if all => body.replace(&old, &new),
        n => return Err(trf!("`old_text` apparaît {n} fois. Ajoute du contexte pour le rendre unique, ou mets `replace_all` à true.", "`old_text` appears {n} times. Add context to make it unique, or set `replace_all` to true.")),
    };
    Ok(if crlf { result.replace('\n', "\r\n") } else { result })
}

impl EditFile {
    fn compute(ctx: &ToolCtx, input: &Value) -> Result<(PathBuf, String, String), String> {
        let path = paths::resolve(ctx.root()?, s(input, "path"))?;
        let old = read_text(&path)?;
        let all = input["replace_all"].as_bool().unwrap_or(false);
        let new = edited(&old, s(input, "old_text"), s(input, "new_text"), all)?;
        Ok((path, old, new))
    }
}

#[async_trait]
impl Tool for EditFile {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "edit_file",
            description: tr!("Remplace un passage exact d'un fichier existant. `old_text` doit être copié du fichier, sans les numéros de ligne, et n'y apparaître qu'une fois.", "Replaces an exact passage in an existing file. `old_text` must be copied from the file, without line numbers, and appear only once."),
            schema: json!({"type": "object", "required": ["path", "old_text", "new_text"], "properties": {
                "path": {"type": "string"}, "old_text": {"type": "string"}, "new_text": {"type": "string"},
                "replace_all": {"type": "boolean", "description": tr!("Remplace toutes les occurrences", "Replaces every occurrence")}
            }}),
        }
    }
    fn label(&self, input: &Value) -> String {
        trf!("Modifier {}", "Edit {}", s(input, "path"))
    }
    async fn assess(&self, ctx: &ToolCtx, input: &Value) -> Result<Assessment, String> {
        let (path, old, new) = Self::compute(ctx, input)?;
        Ok(write_assessment(ctx.root()?, &path, Some(&old), &new))
    }
    async fn run(&self, ctx: &ToolCtx, input: &Value, approved: &Assessment) -> Result<ToolOutput, String> {
        let (path, _, new) = Self::compute(ctx, input)?;
        commit(ctx.root()?, &path, &new, approved)
    }
}

pub struct MoveFile;

impl MoveFile {
    fn paths(ctx: &ToolCtx, input: &Value) -> Result<(PathBuf, PathBuf), String> {
        let root = ctx.root()?;
        let (from, to) = (paths::resolve(root, s(input, "from"))?, paths::resolve(root, s(input, "to"))?);
        if from == dunce::canonicalize(root).map_err(|e| e.to_string())? {
            return Err(tr!("Le dossier de travail lui-même ne peut pas être déplacé.", "The working folder itself cannot be moved.").into());
        }
        if !from.exists() {
            return Err(tr!("Le fichier source est introuvable.", "The source file was not found.").into());
        }
        if to.exists() {
            return Err(tr!("La destination existe déjà.", "The destination already exists.").into());
        }
        Ok((from, to))
    }
}

#[async_trait]
impl Tool for MoveFile {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "move_file",
            description: tr!("Renomme ou déplace un fichier ou un dossier dans le dossier de travail. N'écrase jamais une destination existante.", "Renames or moves a file or folder within the working folder. Never overwrites an existing destination."),
            schema: json!({"type": "object", "required": ["from", "to"], "properties": {
                "from": {"type": "string"}, "to": {"type": "string"}
            }}),
        }
    }
    fn label(&self, input: &Value) -> String {
        trf!("Déplacer {} vers {}", "Move {} to {}", s(input, "from"), s(input, "to"))
    }
    async fn assess(&self, ctx: &ToolCtx, input: &Value) -> Result<Assessment, String> {
        let root = ctx.root()?;
        let (from, to) = Self::paths(ctx, input)?;
        let git = [&from, &to].iter().any(|p| paths::is_git_internal(root, p));
        // Un secret se reconnaît à son nom : renommé, il pourrait être lu sans confirmation.
        let secret = [&from, &to].iter().any(|p| paths::is_secret_file(p));
        let own = [&from, &to].iter().any(|p| paths::is_own_code(p));
        let text = format!("{} → {}", paths::display(root, &from), paths::display(root, &to));
        let reason = if own {
            paths::own_code_reason()
        } else if git {
            tr!("Les fichiers internes de Git peuvent exécuter du code.", "Git's internal files can execute code.")
        } else if secret {
            tr!("Cet élément contient probablement des secrets. Sous un autre nom, il pourrait être lu sans vous demander.", "This item probably contains secrets. Under another name, it could be read without asking you.")
        } else {
            tr!("Le fichier changera d'emplacement.", "The file will change location.")
        };
        let critical = git || secret || own;
        let risk = if critical { Risk::Critical } else { Risk::Sensitive };
        let a = Assessment::ask(risk, reason, Preview::Text { text });
        Ok(if critical { a } else { a.grant("move") })
    }
    async fn run(&self, ctx: &ToolCtx, input: &Value, _: &Assessment) -> Result<ToolOutput, String> {
        let root = ctx.root()?;
        let (from, to) = Self::paths(ctx, input)?;
        if let Some(dir) = to.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        fs::rename(&from, &to).map_err(|e| trf!("Déplacement impossible : {e}", "Could not move: {e}"))?;
        let (from, to) = (paths::display(root, &from), paths::display(root, &to));
        Ok(ToolOutput::text(trf!("{from} déplacé vers {to}.", "{from} moved to {to}.")).effect(Effect::FileMoved { from, to }))
    }
}

pub struct DeleteFile;

impl DeleteFile {
    fn target(ctx: &ToolCtx, input: &Value) -> Result<PathBuf, String> {
        let root = ctx.root()?;
        let path = paths::resolve(root, s(input, "path"))?;
        if path == dunce::canonicalize(root).map_err(|e| e.to_string())? {
            return Err(tr!("Le dossier de travail lui-même ne peut pas être supprimé.", "The working folder itself cannot be deleted.").into());
        }
        if !path.exists() {
            return Err(tr!("Fichier introuvable.", "File not found.").into());
        }
        Ok(path)
    }
}

#[async_trait]
impl Tool for DeleteFile {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "delete_file",
            description: tr!("Met un fichier ou un dossier à la corbeille. Une confirmation est demandée à chaque fois.", "Moves a file or folder to the recycle bin. Confirmation is requested every time."),
            schema: json!({"type": "object", "required": ["path"], "properties": {"path": {"type": "string"}}}),
        }
    }
    fn label(&self, input: &Value) -> String {
        trf!("Mettre {} à la corbeille", "Move {} to the recycle bin", s(input, "path"))
    }
    async fn assess(&self, ctx: &ToolCtx, input: &Value) -> Result<Assessment, String> {
        let path = Self::target(ctx, input)?;
        let shown = paths::display(ctx.root()?, &path);
        let text = if path.is_dir() {
            let files = ignore::WalkBuilder::new(&path).standard_filters(false).build().flatten();
            let n = files.filter(|e| e.file_type().is_some_and(|t| t.is_file())).take(10_000).count();
            trf!("{shown}/ : dossier, {n} fichier(s)", "{shown}/: folder, {n} file(s)")
        } else {
            shown
        };
        Ok(Assessment::ask(Risk::Critical, tr!("L'élément sera placé dans la corbeille de Windows.", "The item will be placed in the Windows recycle bin."), Preview::Text { text }))
    }
    async fn run(&self, ctx: &ToolCtx, input: &Value, _: &Assessment) -> Result<ToolOutput, String> {
        let path = Self::target(ctx, input)?;
        let shown = paths::display(ctx.root()?, &path);
        blocking(move || trash::delete(&path).map_err(|e| trf!("Mise à la corbeille impossible : {e}", "Could not move to the recycle bin: {e}"))).await?;
        Ok(ToolOutput::text(trf!("{shown} est dans la corbeille.", "{shown} is in the recycle bin.")).effect(Effect::FileDeleted { path: shown }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edition_exacte() {
        assert_eq!(edited("a\r\nb\r\nc", "a\nb", "x\ny", false).unwrap(), "x\r\ny\r\nc");
        assert!(edited("a a", "a", "b", false).unwrap_err().contains("2 fois"));
        assert_eq!(edited("a a", "a", "b", true).unwrap(), "b b");
        assert!(edited("a", "z", "b", false).is_err());
    }
}
