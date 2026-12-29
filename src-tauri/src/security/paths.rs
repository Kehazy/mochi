//! Confinement des outils de fichiers au dossier de travail.

use std::path::{Component, Path, PathBuf};

/// Résout `raw` dans `root` et garantit que le résultat y reste, liens symboliques compris.
pub fn resolve(root: &Path, raw: &str) -> Result<PathBuf, String> {
    let raw = raw.trim();
    let outside = || trf!("« {raw} » est en dehors du dossier de travail. Accès refusé.", "\"{raw}\" is outside the working folder. Access denied.");
    let given = Path::new(if raw.is_empty() { "." } else { raw });

    // Contrôle purement textuel d'abord : toucher un chemin réseau (\\serveur\...) suffirait
    // à lui envoyer les identifiants Windows.
    let relative = if given.is_absolute() || given.has_root() || matches!(given.components().next(), Some(Component::Prefix(_))) {
        strip_prefix_ci(given, root).ok_or_else(outside)?
    } else {
        given.to_path_buf()
    };
    let mut target = root.to_path_buf();
    for c in relative.components() {
        match c {
            Component::CurDir => {}
            Component::Normal(name) => {
                let name = name.to_string_lossy();
                if !valid_name(&name) {
                    return Err(trf!("Nom de fichier non autorisé : « {name} ».", "File name not allowed: \"{name}\"."));
                }
                target.push(&*name);
            }
            Component::ParentDir => {
                if target == root || !target.pop() {
                    return Err(outside());
                }
            }
            _ => return Err(outside()),
        }
    }

    // Puis contrôle réel : l'ancêtre existant le plus proche ne doit pas sortir par un lien.
    let real_root = dunce::canonicalize(root).map_err(|e| trf!("Dossier de travail inaccessible : {e}", "Working folder inaccessible: {e}"))?;
    let mut existing = target.as_path();
    let mut rest = vec![];
    while std::fs::symlink_metadata(existing).is_err() {
        rest.push(existing.file_name().ok_or_else(outside)?.to_os_string());
        existing = existing.parent().ok_or_else(outside)?;
    }
    let mut real = dunce::canonicalize(existing).map_err(|e| trf!("Chemin inaccessible : {e}", "Path inaccessible: {e}"))?;
    if !real.starts_with(&real_root) {
        return Err(outside());
    }
    real.extend(rest.into_iter().rev());
    Ok(real)
}

fn strip_prefix_ci(path: &Path, root: &Path) -> Option<PathBuf> {
    let mut parts = path.components();
    for r in root.components() {
        let p = parts.next()?;
        if !p.as_os_str().eq_ignore_ascii_case(r.as_os_str()) {
            return None;
        }
    }
    Some(parts.as_path().to_path_buf())
}

/// Refuse les flux NTFS (`fichier:flux`), les périphériques (`CON`, `NUL`) et les noms que Windows réécrit.
fn valid_name(name: &str) -> bool {
    // Une barre inversée est permise dans un nom sous Unix, mais « ..\\x » tromperait le reste de l'application.
    if name.contains(['\\', ':', '<', '>', '"', '|', '?', '*', '\0']) || name.ends_with(['.', ' ']) {
        return false;
    }
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit());
    !device
}

/// Chemin affiché et enregistré : relatif au dossier de travail, avec des `/`.
pub fn display(root: &Path, path: &Path) -> String {
    let root = dunce::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let rel = path.strip_prefix(&root).unwrap_or(path).to_string_lossy().replace('\\', "/");
    if rel.is_empty() { ".".into() } else { rel }
}

/// Fichiers susceptibles de contenir des secrets.
pub fn is_secret_file(path: &Path) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let ext = name.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    let template = name.ends_with(".example") || name.ends_with(".sample") || name.ends_with(".template");
    let in_secret_dir = path
        .components()
        .any(|c| matches!(c.as_os_str().to_string_lossy().to_lowercase().as_str(), ".ssh" | ".aws" | ".gnupg" | ".azure"));
    in_secret_dir
        || (!template && (name == ".env" || name.starts_with(".env.")))
        || matches!(ext, "pem" | "key" | "pfx" | "p12" | "kdbx" | "ppk" | "keystore" | "jks")
        || name.starts_with("id_rsa")
        || name.starts_with("id_ed25519")
        || matches!(name.as_str(), ".npmrc" | ".netrc" | "_netrc" | ".pypirc" | ".git-credentials" | "credentials" | "credentials.json" | "secrets.json")
}

/// Le dossier `.git` peut contenir des scripts exécutés automatiquement.
pub fn is_git_internal(root: &Path, path: &Path) -> bool {
    display(root, path).split('/').any(|c| c.eq_ignore_ascii_case(".git"))
}

/// Dossier du programme installé, sous une forme comparable.
fn program_dir() -> Option<PathBuf> {
    let exe = dunce::canonicalize(std::env::current_exe().ok()?).ok()?;
    // macOS : tout le dossier « MOCHI.app ». Linux : le programme seul, car il partage son dossier avec d'autres.
    let own = match exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")) {
        Some(bundle) => bundle,
        None if cfg!(target_os = "linux") => &exe,
        None => exe.parent()?,
    };
    Some(PathBuf::from(own.to_string_lossy().to_lowercase()))
}

/// Code source, programme ou données de MOCHI : il ne les modifie jamais sans un accord, même en mode automatique.
pub fn is_own_code(path: &Path) -> bool {
    let low = PathBuf::from(path.to_string_lossy().to_lowercase());
    program_dir().is_some_and(|d| low.starts_with(d))
        || low.components().any(|c| c.as_os_str().to_string_lossy().starts_with("app.mochi."))
        || path.ancestors().any(|d| std::fs::read_to_string(d.join("src-tauri/tauri.conf.json")).is_ok_and(|t| t.contains("\"app.mochi.")))
}

/// Une commande lancée dans le code de MOCHI, ou qui nomme ses dossiers.
pub fn touches_own_code(command: &str, cwd: &Path) -> bool {
    let low = command.to_lowercase();
    let low = if cfg!(windows) { low.replace('/', "\\") } else { low };
    is_own_code(cwd) || low.contains("app.mochi.") || program_dir().is_some_and(|d| low.contains(&*d.to_string_lossy()))
}

pub fn own_code_reason() -> &'static str {
    tr!("Ceci touche à MOCHI lui-même : votre accord est demandé à chaque fois.", "This touches MOCHI itself: your approval is requested every time.")
}

/// Vérifie qu'un dossier peut servir de dossier de travail.
pub fn check_workspace(raw: &str) -> Result<PathBuf, String> {
    let raw = raw.trim().trim_matches('"');
    if raw.starts_with("\\\\") || raw.starts_with("//") {
        return Err(tr!("Les dossiers réseau ne sont pas pris en charge.", "Network folders are not supported.").into());
    }
    let path = Path::new(raw);
    if !path.is_absolute() {
        return Err(tr!("Donnez le chemin complet du dossier.", "Give the full path of the folder.").into());
    }
    let real = dunce::canonicalize(path).map_err(|_| trf!("Dossier introuvable : {raw}", "Folder not found: {raw}"))?;
    if !real.is_dir() {
        return Err(trf!("Ce n'est pas un dossier : {raw}", "Not a folder: {raw}"));
    }
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).map(|h| dunce::canonicalize(&h).unwrap_or(h));
    let protected = ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData"]
        .iter()
        .filter_map(|v| std::env::var_os(v).map(PathBuf::from))
        .any(|p| strip_prefix_ci(&real, &p).is_some())
        || (cfg!(unix) && is_system_folder(&real));
    if real.parent().is_none() || protected || home.is_some_and(|h| strip_prefix_ci(&h, &real).is_some()) {
        return Err(tr!("Ce dossier est trop large ou réservé au système. Choisissez un dossier de projet.", "This folder is too broad or reserved for the system. Choose a project folder.").into());
    }
    Ok(real)
}

/// Dossiers du système sous macOS et Linux. Les dossiers temporaires de macOS sont dans /private/var/folders.
fn is_system_folder(path: &Path) -> bool {
    const SYSTEM: &[&str] = &[
        "/bin", "/boot", "/dev", "/etc", "/lib", "/lib64", "/proc", "/sbin", "/sys", "/usr", "/var", "/private/etc", "/private/var", "/System", "/Library", "/Applications", "/cores",
    ];
    let temporary = ["/var/folders", "/private/var/folders", "/var/tmp", "/private/var/tmp"];
    SYSTEM.iter().any(|s| path.starts_with(s)) && !temporary.iter().any(|t| path.starts_with(t) && path != Path::new(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        let p = std::env::temp_dir().join(format!("mochi-paths-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(p.join("src")).unwrap();
        std::fs::write(p.join("src/a.txt"), "a").unwrap();
        dunce::canonicalize(p).unwrap()
    }

    #[test]
    fn reste_dans_le_dossier() {
        let root = temp();
        assert!(resolve(&root, "src/a.txt").is_ok());
        assert!(resolve(&root, "nouveau/dossier/b.txt").is_ok());
        assert!(resolve(&root, "src/../src/a.txt").is_ok());
        assert!(resolve(&root, &root.join("src/a.txt").to_string_lossy()).is_ok());
        for bad in ["..", "../x", "src/../../x", "C:\\Windows\\win.ini", "\\\\serveur\\partage\\x", "/etc/passwd", "C:x", "a.txt:flux", "NUL", "con.txt", "x. "] {
            // `resolve` retire les espaces autour du chemin : « x. » finit par un point.
            assert!(resolve(&root, bad).is_err(), "{bad} aurait dû être refusé");
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn refuse_une_jonction_sortante() {
        let (root, other) = (temp(), temp());
        let link = root.join("lien");
        // Une jonction ne demande pas de droits administrateur, contrairement à un lien symbolique.
        let ok = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&link).arg(&other).output().unwrap();
        assert!(ok.status.success());
        assert!(resolve(&root, "lien/src/a.txt").is_err());
        assert!(resolve(&root, "lien/nouveau.txt").is_err());
        std::fs::remove_dir(&link).unwrap();
        std::fs::remove_dir_all(root).unwrap();
        std::fs::remove_dir_all(other).unwrap();
    }

    #[test]
    fn repere_les_secrets() {
        for s in [".env", ".env.local", "a/id_rsa", "cert.pem", ".ssh/config"] {
            assert!(is_secret_file(Path::new(s)), "{s}");
        }
        for s in [".env.example", "main.rs", "keyboard.ts"] {
            assert!(!is_secret_file(Path::new(s)), "{s}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn refuse_le_dossier_personnel_et_ses_parents() {
        let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
        assert!(check_workspace(&home.to_string_lossy()).is_err());
        assert!(check_workspace(&home.parent().unwrap().to_string_lossy()).is_err());
        let project = temp();
        assert!(check_workspace(&project.to_string_lossy()).is_ok());
        std::fs::remove_dir_all(project).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn refuse_un_lien_sortant_et_le_systeme() {
        let (root, other) = (temp(), temp());
        std::os::unix::fs::symlink(&other, root.join("lien")).unwrap();
        assert!(resolve(&root, "lien/src/a.txt").is_err() && resolve(&root, "lien/nouveau.txt").is_err());
        assert!(check_workspace(&root.to_string_lossy()).is_ok(), "un dossier temporaire convient");
        for bad in ["/", "/etc", "/usr/bin", &std::env::var("HOME").unwrap()] {
            assert!(check_workspace(bad).is_err(), "{bad}");
        }
        std::fs::remove_dir_all(root).unwrap();
        std::fs::remove_dir_all(other).unwrap();
    }

    #[test]
    fn dossier_de_travail_raisonnable() {
        assert!(check_workspace("C:\\").is_err());
        assert!(check_workspace("C:\\Windows\\System32").is_err());
        assert!(check_workspace("relatif").is_err());
        assert!(check_workspace("\\\\serveur\\partage").is_err());
    }
}
