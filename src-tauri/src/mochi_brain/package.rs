//! Paquet d'un modèle Mochi Brain : un dossier, un manifeste, des fichiers de données. Jamais de programme.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Component, Path, PathBuf, Prefix},
};

pub const MANIFEST: &str = "mochi-brain.json";
/// Version du format de manifeste décrite dans docs/MOCHI-BRAIN.md.
const FORMAT: u32 = 1;
/// La consigne et les outils de MOCHI occupent déjà plusieurs milliers de jetons.
const MIN_CONTEXT: u32 = 8_192;
/// Programmes, scripts, et formats Python qui exécutent du code à l'ouverture.
const FORBIDDEN: &[&str] = &[
    "exe", "dll", "com", "scr", "msi", "msix", "bat", "cmd", "ps1", "psm1", "vbs", "js", "mjs", "wsf", "hta", "jar", "lnk", "reg", "sys", "cpl", "py", "pyc", "pyd", "sh", "so", "dylib", "command", "app", "appimage", "pkl", "pickle",
    "pt", "pth", "ckpt",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub format_version: u32,
    pub name: String,
    pub version: String,
    /// Moteur nécessaire. Doit correspondre à un `Backend`.
    pub runtime: String,
    /// Jetons, réponse comprise.
    pub context_length: u32,
    pub files: Vec<FileEntry>,
    /// Le modèle sait appeler des outils.
    #[serde(default)]
    pub tools: bool,
    #[serde(default)]
    pub images: bool,
    /// Modèle d'origine et licence, affichés à l'utilisateur.
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub min_app_version: String,
    /// Réglages propres au moteur. MOCHI les transmet sans les interpréter.
    #[serde(default)]
    pub options: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileEntry {
    /// Relatif au dossier du modèle.
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

/// Modèle tel qu'il est sur le disque.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Package {
    pub path: String,
    pub manifest: Option<Manifest>,
    /// Empêchent le chargement.
    pub problems: Vec<String>,
    pub warnings: Vec<String>,
    pub missing: Vec<String>,
    /// Octets, d'après le manifeste.
    pub size: u64,
}

pub(super) fn no_runtime(runtime: &str) -> String {
    trf!("Cette version de MOCHI ne contient pas de moteur d'inférence pour « {runtime} ».", "This version of MOCHI has no inference engine for \"{runtime}\".")
}

/// Vérifie qu'un dossier est local et existe. Un partage réseau est refusé : l'inférence doit rester sur ce PC.
pub fn check_folder(raw: &str) -> Result<PathBuf, String> {
    let raw = raw.trim();
    if raw.is_empty() || !Path::new(raw).is_absolute() {
        return Err(tr!("Donnez le chemin complet du dossier du modèle.", "Give the full path of the model folder.").into());
    }
    let path = dunce::canonicalize(raw).map_err(|_| trf!("Dossier introuvable : {raw}", "Folder not found: {raw}"))?;
    if !path.is_dir() {
        return Err(tr!("Choisissez un dossier, pas un fichier.", "Choose a folder, not a file.").into());
    }
    match path.components().next() {
        Some(Component::Prefix(p)) if !matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)) => {
            Err(tr!("Un modèle doit être sur ce PC, pas sur un partage réseau.", "A model must be on this PC, not on a network share.").into())
        }
        _ => Ok(path),
    }
}

/// Chemin réel d'un fichier du paquet. `Ok(None)` s'il est absent.
fn locate(dir: &Path, rel: &str) -> Result<Option<PathBuf>, String> {
    let outside = || trf!("Chemin interdit dans le manifeste : {rel}", "Forbidden path in the manifest: {rel}");
    let path = Path::new(rel);
    if rel.is_empty() || rel.contains([':', '\\']) || !path.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(outside());
    }
    // Windows ignore les points et espaces de fin : « modele.exe. » est un programme.
    let name = rel.trim_end_matches(['.', ' ']).to_lowercase();
    if FORBIDDEN.iter().any(|e| name.ends_with(&format!(".{e}"))) {
        return Err(trf!("Type de fichier refusé, il pourrait exécuter du code : {rel}", "File type refused, it could execute code: {rel}"));
    }
    match dunce::canonicalize(dir.join(path)) {
        // Un lien ne doit pas mener hors du dossier.
        Ok(p) if !p.starts_with(dir) => Err(outside()),
        Ok(p) if p.is_file() => Ok(Some(p)),
        _ => Ok(None),
    }
}

fn version(v: &str) -> Option<[u32; 3]> {
    let mut n = v.split(['-', '+']).next()?.split('.').map(|x| x.parse::<u32>().ok());
    Some([n.next()??, n.next().unwrap_or(Some(0))?, n.next().unwrap_or(Some(0))?])
}

fn parse(dir: &Path) -> Result<Manifest, String> {
    let file = dir.join(MANIFEST);
    if !file.is_file() {
        return Err(trf!("Aucun modèle ici : le fichier {MANIFEST} est absent.", "No model here: the file {MANIFEST} is missing."));
    }
    let mut raw = String::new();
    let read = fs::File::open(&file).and_then(|f| f.take(1_000_000).read_to_string(&mut raw));
    read.map_err(|e| e.to_string()).and_then(|_| serde_json::from_str(&raw).map_err(|e| e.to_string())).map_err(|e| trf!("Manifeste illisible : {e}", "Unreadable manifest: {e}"))
}

/// État d'un paquet, sans lire le contenu des fichiers. `runtimes` : moteurs disponibles.
pub fn read(raw: &str, runtimes: &[&str]) -> Package {
    let mut p = Package { path: raw.into(), ..Default::default() };
    let found = check_folder(raw).and_then(|dir| parse(&dir).map(|m| (dir, m)));
    let (dir, m) = match found {
        Ok(f) => f,
        Err(e) => {
            p.problems.push(e);
            return p;
        }
    };
    if m.format_version != FORMAT {
        p.problems.push(trf!("Format de modèle {} non pris en charge : cette version de MOCHI attend le format {FORMAT}.", "Model format {} not supported: this version of MOCHI expects format {FORMAT}.", m.format_version));
    }
    let plain = |s: &str| (1..=60).contains(&s.chars().count()) && s.chars().all(|c| c.is_alphanumeric() || " ._-".contains(c));
    if !plain(&m.name) || !plain(&m.version) {
        p.problems.push(tr!("Le nom ou la version du modèle n'est pas valide.", "The model name or version is not valid.").into());
    }
    if m.files.is_empty() {
        p.problems.push(tr!("Le manifeste ne liste aucun fichier.", "The manifest lists no files.").into());
    }
    for f in &m.files {
        p.size += f.size;
        match locate(&dir, &f.path) {
            Err(e) => p.problems.push(e),
            Ok(None) => p.missing.push(f.path.clone()),
            Ok(Some(file)) if fs::metadata(&file).map_or(0, |d| d.len()) != f.size => p.problems.push(trf!("Fichier incomplet ou modifié : {}", "Incomplete or modified file: {}", f.path)),
            Ok(Some(_)) => {}
        }
    }
    if !p.missing.is_empty() {
        p.problems.push(trf!("Fichiers manquants : {}", "Missing files: {}", p.missing.join(", ")));
    }
    if m.context_length < MIN_CONTEXT {
        p.problems.push(trf!("Contexte trop petit : {} jetons, il en faut au moins {MIN_CONTEXT}.", "Context too small: {} tokens, at least {MIN_CONTEXT} are needed.", m.context_length));
    }
    if !m.min_app_version.is_empty() {
        let ours = version(env!("CARGO_PKG_VERSION"));
        match version(&m.min_app_version) {
            Some(v) if Some(v) <= ours => {}
            _ => p.problems.push(trf!("Ce modèle demande MOCHI {} ou plus récent.", "This model needs MOCHI {} or later.", m.min_app_version)),
        }
    }
    if !runtimes.contains(&m.runtime.as_str()) {
        p.problems.push(no_runtime(&m.runtime));
    }
    if !m.tools {
        p.warnings.push(tr!("Ce modèle n'utilise pas d'outils : il peut discuter, mais ni agir ni participer aux missions.", "This model does not use tools: it can chat, but cannot act or take part in missions.").into());
    }
    p.manifest = Some(m);
    p
}

impl Package {
    /// Identifiant du modèle dans les réglages et les fiches d'agents.
    pub fn id(&self) -> String {
        self.manifest.as_ref().map(|m| format!("{}-{}", m.name, m.version)).unwrap_or_default()
    }

    /// Chemin vérifié d'un fichier du paquet, pour un `Backend`.
    pub fn file(&self, rel: &str) -> Result<PathBuf, String> {
        locate(Path::new(&self.path), rel)?.ok_or_else(|| trf!("Fichier manquant : {rel}", "Missing file: {rel}"))
    }

    /// Compare le contenu des fichiers aux empreintes du manifeste.
    pub fn verify(&self) -> Result<(), String> {
        for f in self.manifest.iter().flat_map(|m| &m.files) {
            let mut file = fs::File::open(self.file(&f.path)?).map_err(|e| format!("{} : {e}", f.path))?;
            let mut hash = Sha256::new();
            let mut buf = vec![0; 1 << 20];
            loop {
                let n = file.read(&mut buf).map_err(|e| format!("{} : {e}", f.path))?;
                if n == 0 {
                    break;
                }
                hash.update(&buf[..n]);
            }
            let found: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
            if !found.eq_ignore_ascii_case(f.sha256.trim()) {
                return Err(trf!("Fichier abîmé ou modifié : {}", "Damaged or modified file: {}", f.path));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuse_les_chemins_et_les_programmes() {
        let dir = std::env::temp_dir();
        for bad in ["", "../x.bin", "a/../../x", "C:\\x.bin", "C:x", "/x", "\\\\serveur\\x", "x.bin:flux", "outil.exe", "OUTIL.EXE. ", "poids.pt", "a/b.dll"] {
            assert!(locate(&dir, bad).is_err(), "{bad}");
        }
        assert_eq!(locate(&dir, "absent/poids.gguf"), Ok(None));
    }

    #[test]
    fn refuse_un_dossier_invalide() {
        let file = std::env::temp_dir().join(format!("mochi-{}.txt", crate::memory::new_id()));
        fs::write(&file, "x").unwrap();
        for bad in ["", "relatif", "C:\\nulle\\part\\du\\tout", &file.to_string_lossy()] {
            assert!(check_folder(bad).is_err(), "{bad}");
        }
        fs::remove_file(file).unwrap();
    }

    #[test]
    fn compare_les_versions() {
        assert!(version("0.3.0") < version("0.10") && version("0.4.0-essai.1") == version("0.4"));
        assert!(version("x").is_none() && version("1.x").is_none());
    }
}
