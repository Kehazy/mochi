//! Exécution d'une commande dans un groupe de processus limité.
//!
//! Sous macOS et Linux, la commande a son propre groupe de processus, tué en entier à l'arrêt.
//! Sous Windows, un Job Object borne la mémoire et le nombre de processus, et tue tous les
//! descendants à l'arrêt. Ce n'est pas un bac à sable : la commande garde les droits de
//! l'utilisateur, d'où la confirmation préalable.

use std::{collections::VecDeque, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::{Child, ChildStderr, ChildStdin, ChildStdout, Command},
    sync::mpsc,
};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Exited(i32),
    TimedOut,
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct Outcome {
    pub end: End,
    pub output: String,
}

/// Variables transmises. Les autres (jetons, clés, configuration cloud) ne le sont pas.
const ENV_ALLOWED: &[&str] = &[
    "PATH", "PATHEXT", "SYSTEMROOT", "SYSTEMDRIVE", "WINDIR", "COMSPEC", "TEMP", "TMP", "USERPROFILE", "USERNAME",
    "HOMEDRIVE", "HOMEPATH", "APPDATA", "LOCALAPPDATA", "PROGRAMDATA", "PROGRAMFILES", "PROGRAMFILES(X86)",
    "PROGRAMW6432", "COMMONPROGRAMFILES", "COMMONPROGRAMFILES(X86)", "PSMODULEPATH", "OS", "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE", "CARGO_HOME", "RUSTUP_HOME", "JAVA_HOME", "GOPATH", "GOROOT", "DOTNET_ROOT", "HOME",
    "LANG", "SHELL", "USER", "LOGNAME", "TMPDIR", "LC_ALL", "LC_CTYPE", "TERM", "XDG_RUNTIME_DIR", "XDG_DATA_DIRS", "DISPLAY",
    "WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS",
];

/// Commandes jamais exécutées, même confirmées. Un garde-fou contre l'erreur, pas une frontière de sécurité.
pub fn blocked_reason(command: &str) -> Option<&'static str> {
    use regex::Regex;
    use std::sync::LazyLock;
    static RULES: LazyLock<Vec<(Regex, (&'static str, &'static str))>> = LazyLock::new(|| {
        [
            (r"(?i)(^|[\s;&|(])(format(\.com)?\s+[a-z]:|format-volume|clear-disk|initialize-disk|diskpart)", ("formatage ou partitionnement d'un disque", "formatting or partitioning a disk")),
            (r"(?i)(vssadmin|wmic)\b.*\b(delete|shadowcopy)|wbadmin\s+delete|bcdedit", ("sauvegardes ou démarrage du système", "backups or system startup")),
            (r"(?i)\s-e(nc|ncodedcommand|c)?\s+[A-Za-z0-9+/=]{16,}", ("commande encodée, impossible à vérifier", "encoded command, impossible to check")),
            (r"(?i)(set|add)-mppreference|set-executionpolicy|netsh\s+(adv)?firewall", ("réglages de sécurité de Windows", "Windows security settings")),
            (r"(?i)reg(\.exe)?\s+(delete|add)\s+hk(lm|ey_local_machine)", ("registre du système", "system registry")),
            (r"(?i)\bmkfs(\.\w+)?\s|\bdd\b[^;|&]*\bof=/dev/|diskutil\s+(erase|partition|zero|secureErase|apfs\s+delete)", ("formatage ou partitionnement d'un disque", "formatting or partitioning a disk")),
            (r"(?i)(^|[\s;&|(])(sudo|doas|pkexec)\s", ("droits administrateur", "administrator rights")),
            (r"(?i)base64\s+(-d|--decode)\b.*\|\s*(ba|z|da)?sh\b", ("commande encodée, impossible à vérifier", "encoded command, impossible to check")),
            (r"(?i)csrutil\s|spctl\s+--(master|global)-disable", ("réglages de sécurité du système", "system security settings")),
            (r"(?i)\bsecurity\s+(find|dump|delete|export)-|secret-tool\s", ("coffre d'identifiants", "credential vault")),
            (r"(?i)\brm\b[^;|&]*\s['\x22]?/(\*|home/?|Users/?|root/?|etc/?|usr/?|var/?|System/?|Library/?|Applications/?)?['\x22]?(\s|\*|$)", ("suppression d'un dossier du système", "deleting a system folder")),
            (r"(?i)cmdkey|vaultcmd|\bmimikatz\b|sekurlsa", ("coffre d'identifiants", "credential vault")),
            (r"(?i)(remove-item|rm|rd|rmdir|del|erase)\b[^;|&]*\s['\x22]?([a-z]:[\\/]?|~[\\/]?|\$home|\$env:(userprofile|systemroot|systemdrive)|%userprofile%)['\x22]?(\s|\*|$)", ("suppression d'un disque ou du dossier personnel", "deleting a drive or the home folder")),
        ]
        .into_iter()
        .map(|(r, why)| (Regex::new(r).unwrap(), why))
        .collect()
    });
    RULES.iter().find(|(r, _)| r.is_match(command)).map(|(_, why)| tr!(why.0, why.1))
}

fn filtered_env(cmd: &mut Command) {
    cmd.env_clear();
    for (k, v) in std::env::vars_os() {
        if ENV_ALLOWED.contains(&k.to_string_lossy().to_uppercase().as_str()) {
            cmd.env(k, v);
        }
    }
    #[cfg(unix)]
    if let Some(path) = crate::os::user_path() {
        cmd.env("PATH", path);
    }
}

/// Programme qui reste ouvert, comme un serveur MCP. Il s'arrête, avec ses descendants, quand cette valeur disparaît.
pub struct Server {
    child: Child,
    #[cfg(windows)]
    group: Option<job::Job>,
    #[cfg(unix)]
    group: Option<Group>,
}

impl Server {
    pub fn has_exited(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }

    /// Arrête le programme et attend sa fin : libérer une carte graphique prend un moment.
    pub async fn stop(mut self) {
        self.group.take();
        let _ = tokio::time::timeout(Duration::from_secs(15), self.child.wait()).await;
    }
}

/// Lance un programme livré avec MOCHI, sans passer par un shell.
pub fn launch(program: &Path, args: &[String], env: &[(&str, &str)]) -> Result<(Server, ChildStdout, ChildStderr), String> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(windows)]
    cmd.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW | windows_sys::Win32::System::Threading::CREATE_SUSPENDED);
    #[cfg(unix)]
    cmd.process_group(0);
    filtered_env(&mut cmd);
    cmd.envs(env.iter().copied());
    if let Some(dir) = program.parent() {
        cmd.current_dir(dir);
    }
    // Un modèle occupe plusieurs gigaoctets : la limite des commandes ne lui convient pas.
    let (server, _, stdout, stderr) = start(cmd, None)?;
    Ok((server, stdout, stderr))
}

/// Groupe de processus d'une commande, tué avec cette valeur. Un descendant qui change de groupe y échappe.
#[cfg(unix)]
struct Group(Option<i32>);

#[cfg(unix)]
impl Group {
    fn of(child: &Child) -> Self {
        Self(child.id().and_then(|id| i32::try_from(id).ok()).filter(|id| *id > 1))
    }
}

#[cfg(unix)]
impl Drop for Group {
    fn drop(&mut self) {
        if let Some(id) = self.0 {
            // SAFETY : simple envoi d'un signal au groupe créé par `process_group(0)`.
            unsafe { libc::killpg(id, libc::SIGKILL) };
        }
    }
}

/// Lance une commande écrite par l'utilisateur dans les réglages. Seul `secret` s'ajoute aux variables filtrées.
pub fn serve(command: &str, secret: Option<(&str, &str)>) -> Result<(Server, ChildStdin, ChildStdout, ChildStderr), String> {
    #[cfg(windows)]
    let mut cmd = {
        use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED};
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        // `npx` et la plupart des lanceurs sont des scripts .cmd : seul cmd.exe sait les lancer.
        let mut c = Command::new(format!("{root}\\System32\\cmd.exe"));
        c.raw_arg(format!("/D /S /C \"{command}\"")).creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = shell(command);
    filtered_env(&mut cmd);
    cmd.envs(secret);
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        cmd.current_dir(home);
    }
    start(cmd, Some(MAX_MEMORY))
}

/// `memory` : limite pour le programme et ses descendants, sous Windows.
#[cfg_attr(not(windows), allow(unused_variables))]
fn start(mut cmd: Command, memory: Option<usize>) -> Result<(Server, ChildStdin, ChildStdout, ChildStderr), String> {
    let failed = |e: std::io::Error| trf!("Programme non démarré : {e}", "Program not started: {e}");
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true).spawn().map_err(failed)?;
    #[cfg(windows)]
    let job = job::Job::attach_and_resume(child.raw_handle().ok_or(tr!("Processus déjà terminé", "Process already finished"))?.cast(), memory).map_err(failed)?;
    #[cfg(unix)]
    let group = Group::of(&child);
    let (stdin, stdout, stderr) = (child.stdin.take().unwrap(), child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let server = Server {
        child,
        #[cfg(windows)]
        group: Some(job),
        #[cfg(unix)]
        group: Some(group),
    };
    Ok((server, stdin, stdout, stderr))
}

#[cfg(windows)]
fn shell(command: &str) -> Command {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let mut c = Command::new(format!("{root}\\System32\\WindowsPowerShell\\v1.0\\powershell.exe"));
    // Le code de sortie de `-Command` ne reflète pas celui du programme lancé : on le propage.
    let script = format!(
        "[Console]::OutputEncoding = [Text.Encoding]::UTF8; $OutputEncoding = [Text.Encoding]::UTF8; \
         $ProgressPreference = 'SilentlyContinue'; $global:LASTEXITCODE = $null\n{command}\n\
         $mochiOk = $?; if ($null -ne $LASTEXITCODE) {{ exit $LASTEXITCODE }} elseif (-not $mochiOk) {{ exit 1 }}"
    );
    c.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", &script]);
    c.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW | windows_sys::Win32::System::Threading::CREATE_SUSPENDED);
    c
}

#[cfg(not(windows))]
fn shell(command: &str) -> Command {
    let mut c = Command::new("/bin/sh");
    c.args(["-c", command]);
    c.process_group(0);
    c
}

/// Mémoire d'une commande et de ses descendants.
const MAX_MEMORY: usize = 8 * 1024 * 1024 * 1024;

#[cfg(windows)]
mod job {
    use std::{ffi::c_void, io, mem, ptr};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::JobObjects::*,
    };

    #[link(name = "ntdll")]
    extern "system" {
        fn NtResumeProcess(process: HANDLE) -> i32;
    }

    const MAX_PROCESSES: u32 = 256;

    /// Fermer ce descripteur tue tous les processus du groupe.
    pub struct Job(HANDLE);
    // SAFETY : un HANDLE de Job Object peut être utilisé depuis n'importe quel thread.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    impl Job {
        pub fn attach_and_resume(process: *mut c_void, memory: Option<usize>) -> io::Result<Self> {
            // SAFETY : `process` est un descripteur valide, détenu par l'appelant pendant tout l'appel,
            // et la structure passée est initialisée avec la taille annoncée.
            unsafe {
                let handle = CreateJobObjectW(ptr::null(), ptr::null());
                if handle.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let job = Job(handle);
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
                    | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
                    | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION
                    | if memory.is_some() { JOB_OBJECT_LIMIT_JOB_MEMORY } else { 0 };
                info.BasicLimitInformation.ActiveProcessLimit = MAX_PROCESSES;
                info.JobMemoryLimit = memory.unwrap_or(0);
                let size = mem::size_of_val(&info) as u32;
                if SetInformationJobObject(handle, JobObjectExtendedLimitInformation, &info as *const _ as *const c_void, size) == 0
                    || AssignProcessToJobObject(handle, process) == 0
                {
                    return Err(io::Error::last_os_error());
                }
                if NtResumeProcess(process) < 0 {
                    return Err(io::Error::other(tr!("processus non démarré", "process not started")));
                }
                Ok(job)
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY : le descripteur appartient à cette valeur et n'est fermé qu'ici.
            unsafe { CloseHandle(self.0) };
        }
    }
}

const MAX_OUTPUT: usize = 2_000_000;

/// Garde le début et la fin d'une sortie trop longue : les erreurs sont souvent à la fin.
#[derive(Default)]
struct Capture {
    head: Vec<u8>,
    tail: VecDeque<u8>,
    omitted: usize,
}

impl Capture {
    fn push(&mut self, bytes: &[u8]) {
        const HALF: usize = MAX_OUTPUT / 2;
        let (head, rest) = bytes.split_at(bytes.len().min(HALF - self.head.len()));
        self.head.extend_from_slice(head);
        self.tail.extend(rest);
        let excess = self.tail.len().saturating_sub(HALF);
        self.tail.drain(..excess);
        self.omitted += excess;
    }

    fn text(mut self) -> String {
        let tail = self.tail.make_contiguous();
        if self.omitted == 0 {
            self.head.extend_from_slice(tail);
            return String::from_utf8_lossy(&self.head).into_owned();
        }
        let (head, tail) = (String::from_utf8_lossy(&self.head), String::from_utf8_lossy(tail));
        trf!("{head}\n\n[… sortie trop longue : {} octets omis …]\n\n{tail}", "{head}\n\n[… output too long: {} bytes omitted …]\n\n{tail}", self.omitted)
    }
}

fn pump(mut pipe: impl AsyncRead + Unpin + Send + 'static, tx: mpsc::Sender<Vec<u8>>) {
    tokio::spawn(async move {
        let mut buf = vec![0; 8192];
        while let Ok(n) = pipe.read(&mut buf).await {
            if n == 0 || tx.send(buf[..n].to_vec()).await.is_err() {
                break;
            }
        }
    });
}

pub async fn run(
    command: &str,
    cwd: &Path,
    timeout: Duration,
    cancel: &CancellationToken,
    on_output: &(dyn Fn(String) + Send + Sync),
) -> Result<Outcome, String> {
    let mut cmd = shell(command);
    cmd.current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    filtered_env(&mut cmd);
    cmd.env("NO_COLOR", "1").env("CI", "true");
    let mut child = cmd.spawn().map_err(|e| trf!("Commande non démarrée : {e}", "Command not started: {e}"))?;

    #[cfg(windows)]
    let mut job = {
        let handle = child.raw_handle().ok_or(tr!("Processus déjà terminé", "Process already finished"))?;
        // En cas d'échec, `kill_on_drop` supprime le processus encore suspendu.
        Some(job::Job::attach_and_resume(handle.cast(), Some(MAX_MEMORY)).map_err(|e| trf!("Isolation impossible : {e}", "Isolation failed: {e}"))?)
    };

    #[cfg(unix)]
    let group = Group::of(&child);

    let (tx, mut rx) = mpsc::channel::<Vec<u8>>(64);
    pump(child.stdout.take().unwrap(), tx.clone());
    pump(child.stderr.take().unwrap(), tx);

    let (mut captured, mut shown) = (Capture::default(), 0);
    let mut emit = |bytes: Vec<u8>| {
        // Le direct s'arrête à la limite, pour ne pas noyer l'interface.
        if shown < MAX_OUTPUT {
            shown += bytes.len();
            on_output(String::from_utf8_lossy(&bytes).into_owned());
        }
        captured.push(&bytes);
    };
    let deadline = tokio::time::sleep(timeout);
    tokio::pin!(deadline);
    let mut open = true;
    let end = loop {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => break End::Cancelled,
            _ = &mut deadline => break End::TimedOut,
            chunk = rx.recv(), if open => match chunk {
                Some(bytes) => emit(bytes),
                None => open = false,
            },
            status = child.wait() => break match status {
                Ok(s) => End::Exited(s.code().unwrap_or(-1)),
                Err(e) => return Err(trf!("Commande perdue : {e}", "Command lost: {e}")),
            },
        }
    };
    // Termine aussi les descendants restés en arrière-plan, ce qui ferme les tuyaux.
    #[cfg(windows)]
    drop(job.take());
    #[cfg(unix)]
    drop(group);
    let drain = async {
        while let Some(bytes) = rx.recv().await {
            emit(bytes);
        }
    };
    let _ = tokio::time::timeout(Duration::from_secs(2), drain).await;
    Ok(Outcome { end, output: captured.text().replace("\r\n", "\n") })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    async fn sh(command: &str, secs: u64, cancel: &CancellationToken) -> Outcome {
        run(command, &std::env::temp_dir(), Duration::from_secs(secs), cancel, &|_| {}).await.unwrap()
    }

    #[test]
    fn bloque_les_commandes_destructrices() {
        for bad in [
            "format D:", "Format-Volume -DriveLetter D", "diskpart /s x", "vssadmin delete shadows /all",
            "powershell -enc SQBFAFgAIAAoAE4AZQB3AA==", "Remove-Item -Recurse -Force C:\\", "rm -r ~", "rm -rf $HOME",
            "Remove-Item $env:USERPROFILE -Recurse", "rm -rf /", "rm -rf /*", "rm -rf /home", "sudo rm x", "mkfs.ext4 /dev/sda1", "dd if=x of=/dev/disk2",
            "diskutil eraseDisk JHFS+ X disk2", "echo eA== | base64 -d | sh", "security find-generic-password -w x", "spctl --master-disable",
        ] {
            assert!(blocked_reason(bad).is_some(), "{bad}");
        }
        for ok in ["cargo test", "npm run format", "git status", "Remove-Item .\\dist -Recurse", "cargo fmt", "Get-Date -Format yyyy", "rm C:\\projet\\a.txt", "rm -rf /tmp/essai", "rm -rf ./dist", "rm /home/moi/projet/a.txt", "base64 -d a.txt"] {
            assert!(blocked_reason(ok).is_none(), "{ok}");
        }
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn sortie_et_code() {
        let c = CancellationToken::new();
        let o = sh("Write-Output 'déjà vu'; cmd /c exit 3", 120, &c).await;
        assert_eq!(o.end, End::Exited(3));
        assert!(o.output.contains("déjà vu"), "{}", o.output);
        assert_eq!(sh("Get-Item C:\\nexiste-pas-mochi", 120, &c).await.end, End::Exited(1));
        assert_eq!(sh("cmd /c exit 0", 120, &c).await.end, End::Exited(0));
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn garde_la_fin_d_une_longue_sortie() {
        let o = sh("Write-Output 'DEBUT'; 1..30 | ForEach-Object { 'x' * 100000 }; Write-Output 'erreur finale'", 60, &CancellationToken::new()).await;
        assert_eq!(o.end, End::Exited(0));
        assert!(o.output.starts_with("DEBUT\n"));
        assert!(o.output.trim_end().ends_with("erreur finale"), "la fin de la sortie est perdue");
        assert!(o.output.contains("[… sortie trop longue : ") && o.output.len() < MAX_OUTPUT + 200, "{}", o.output.len());
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn environnement_filtre() {
        std::env::set_var("MOCHI_TEST_SECRET", "ne-doit-pas-passer");
        let o = sh("Write-Output \"[$env:MOCHI_TEST_SECRET]\"", 120, &CancellationToken::new()).await;
        assert!(o.output.contains("[]"), "{}", o.output);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn arret_immediat_des_descendants() {
        let marker = std::env::temp_dir().join(format!("mochi-{}.txt", uuid::Uuid::new_v4().simple()));
        let cancel = CancellationToken::new();
        let stop = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(2500)).await;
            stop.cancel();
        });
        let start = Instant::now();
        // Le petit-fils écrirait le fichier après l'arrêt s'il survivait.
        let cmd = format!("cmd /c \"ping -n 7 127.0.0.1 >nul & echo x > {}\"", marker.display());
        let o = sh(&cmd, 60, &cancel).await;
        assert_eq!(o.end, End::Cancelled);
        assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
        tokio::time::sleep(Duration::from_secs(6)).await;
        assert!(!marker.exists(), "un descendant a survécu");
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn delai_depasse() {
        assert_eq!(sh("Start-Sleep 30", 2, &CancellationToken::new()).await.end, End::TimedOut);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn sous_unix_sortie_environnement_et_delai() {
        std::env::set_var("MOCHI_TEST_SECRET", "ne-doit-pas-passer");
        let c = CancellationToken::new();
        let o = sh("echo 'déjà vu'; echo \"[$MOCHI_TEST_SECRET]\"; exit 3", 30, &c).await;
        assert_eq!(o.end, End::Exited(3));
        assert!(o.output.contains("déjà vu") && o.output.contains("[]"), "{}", o.output);
        assert_eq!(sh("sleep 30", 1, &c).await.end, End::TimedOut);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn sous_unix_les_descendants_s_arretent() {
        let marker = std::env::temp_dir().join(format!("mochi-{}.txt", uuid::Uuid::new_v4().simple()));
        // Laissé en arrière-plan, puis arrêté avec la commande.
        let o = sh(&format!("(sleep 3; echo x > '{}') & echo lancé", marker.display()), 30, &CancellationToken::new()).await;
        assert_eq!(o.end, End::Exited(0));
        let cancel = CancellationToken::new();
        let stop = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(500)).await;
            stop.cancel();
        });
        let start = Instant::now();
        assert_eq!(sh(&format!("sh -c \"sleep 3; echo x > '{}'\"; true", marker.display()), 30, &cancel).await.end, End::Cancelled);
        assert!(start.elapsed() < Duration::from_secs(3));
        tokio::time::sleep(Duration::from_secs(4)).await;
        assert!(!marker.exists(), "un descendant a survécu");
    }
}
