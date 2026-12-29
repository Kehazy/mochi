//! Langue de l'application. Chaque texte porte ses deux versions là où il est utilisé :
//! `tr!` pour un texte fixe, `trf!`, `tr_write!` et `tr_writeln!` pour un texte à compléter.

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

pub fn code() -> &'static str {
    if english() { "en" } else { "fr" }
}

/// `auto` suit la langue d'affichage du système : français, sinon anglais.
pub fn set(language: &str) {
    let english = match language {
        "fr" => false,
        "en" => true,
        _ => !system_is_french(),
    };
    ENGLISH.store(english, Ordering::Relaxed);
}

#[cfg(windows)]
fn system_is_french() -> bool {
    const LANG_FRENCH: u16 = 0x0c;
    // SAFETY : aucun argument, renvoie un simple identifiant.
    let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    id & 0x3ff == LANG_FRENCH
}

/// Une application lancée depuis le Finder ne reçoit pas `LANG`.
#[cfg(target_os = "macos")]
fn system_is_french() -> bool {
    let out = std::process::Command::new("/usr/bin/defaults").args(["read", "-g", "AppleLanguages"]).output();
    out.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).split('"').nth(1).is_some_and(|l| l.starts_with("fr")))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn system_is_french() -> bool {
    // Dans l'ordre où le système les consulte.
    let first = ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|v| std::env::var(v).ok()).find(|v| !v.is_empty());
    first.is_some_and(|l| l.starts_with("fr"))
}

macro_rules! tr {
    ($fr:expr, $en:expr $(,)?) => {
        if $crate::i18n::english() { $en } else { $fr }
    };
}

macro_rules! trf {
    ($fr:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::english() { format!($en $(, $arg)*) } else { format!($fr $(, $arg)*) }
    };
}

macro_rules! tr_write {
    ($out:expr, $fr:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::english() { write!($out, $en $(, $arg)*) } else { write!($out, $fr $(, $arg)*) }
    };
}

macro_rules! tr_writeln {
    ($out:expr, $fr:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::english() { writeln!($out, $en $(, $arg)*) } else { writeln!($out, $fr $(, $arg)*) }
    };
}
