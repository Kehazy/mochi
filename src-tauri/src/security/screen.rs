//! Fenêtres, souris et clavier de l'utilisateur. Rien ici ne demande d'accord : voir `tools::screen`.
//!
//! Garde-fous : MOCHI ne se voit pas et n'agit pas sur lui-même, il pourrait sinon s'accorder ses
//! propres demandes. Les terminaux et les coffres de mots de passe sont exclus. Chaque geste vérifie
//! que la fenêtre visée est bien celle qui le reçoit.

use crate::providers::Picture;
use std::sync::OnceLock;

/// Fenêtre ouverte. `id` ne vaut que tant qu'elle existe.
#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    pub id: isize,
    /// Nom du programme, sans « .exe », en minuscules.
    pub app: String,
    pub title: String,
}

/// Programmes jamais pilotés : ils donneraient accès à tout le reste.
const EXCLUDED: &[&str] = &[
    "cmd", "powershell", "powershell_ise", "pwsh", "windowsterminal", "conhost", "openconsole", "wsl", "mintty", "regedit", "taskmgr", "mmc",
    "consent", "credentialuibroker", "lockapp", "logonui", "securityhealthhost", "sechealthui", "keepass", "keepassxc", "1password", "bitwarden",
    "dashlane", "protonpass", "lastpass", "mochi",
];

pub fn is_excluded(app: &str) -> bool {
    EXCLUDED.contains(&app)
}

const MAX_SIDE: f64 = 1568.0;

/// Réduction appliquée à la capture. Les coordonnées du modèle portent sur l'image réduite.
pub fn scale(width: i32, height: i32) -> f64 {
    (MAX_SIDE / f64::from(width.max(height).max(1))).min(1.0)
}

/// Numéro de carte bancaire : 13 à 19 chiffres, séparés ou non, avec une clé de Luhn juste.
pub fn has_card_number(text: &str) -> bool {
    let mut digits: Vec<u32> = vec![];
    let mut found = false;
    for c in text.chars().chain(['\n']) {
        if let Some(d) = c.to_digit(10) {
            digits.push(d);
        } else if !matches!(c, ' ' | '-') {
            let sum: u32 = digits.iter().rev().enumerate().map(|(i, d)| if i % 2 == 0 { *d } else { (d * 2) / 10 + (d * 2) % 10 }).sum();
            found |= (13..=19).contains(&digits.len()) && sum % 10 == 0;
            digits.clear();
        }
    }
    found
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Key {
    code: u16,
    ctrl: bool,
    shift: bool,
}

/// Touches permises. Ni touche Windows, ni Alt, ni collage : le presse-papiers n'aurait pas été montré.
pub fn key(name: &str) -> Option<Key> {
    let low = name.trim().to_lowercase();
    let plain = |code| Some(Key { code, ctrl: false, shift: false });
    if let Some(letter) = low.strip_prefix("ctrl+") {
        return matches!(letter, "a" | "c" | "f" | "l" | "r" | "t" | "z").then(|| Key { code: u16::from(letter.as_bytes()[0].to_ascii_uppercase()), ctrl: true, shift: false });
    }
    match low.as_str() {
        "enter" => plain(0x0D),
        "tab" => plain(0x09),
        "shift+tab" => Some(Key { code: 0x09, ctrl: false, shift: true }),
        "escape" => plain(0x1B),
        "backspace" => plain(0x08),
        "delete" => plain(0x2E),
        "space" => plain(0x20),
        "pageup" => plain(0x21),
        "pagedown" => plain(0x22),
        "end" => plain(0x23),
        "home" => plain(0x24),
        "left" => plain(0x25),
        "up" => plain(0x26),
        "right" => plain(0x27),
        "down" => plain(0x28),
        "f5" => plain(0x74),
        _ => None,
    }
}

type Stop = Box<dyn Fn() + Send + Sync>;
static STOP: OnceLock<Stop> = OnceLock::new();

/// Ce que déclenche Ctrl+Alt+S. Donné une fois, au lancement de l'application.
pub fn on_stop(stop: Stop) {
    let _ = STOP.set(stop);
}

/// Active le raccourci d'arrêt. Sans lui, MOCHI ne touche pas à l'écran.
pub fn arm() -> Result<(), String> {
    static READY: OnceLock<bool> = OnceLock::new();
    if STOP.get().is_some() && *READY.get_or_init(|| sys::listen(|| STOP.get().map_or((), |stop| stop()))) {
        Ok(())
    } else {
        Err(tr!("Le raccourci d'arrêt Ctrl+Alt+S est indisponible, sans doute pris par un autre programme. Par sécurité, MOCHI ne contrôle pas l'écran sans lui.", "The stop shortcut Ctrl+Alt+S is unavailable, probably used by another program. For safety, MOCHI does not control the screen without it.").into())
    }
}

/// Fenêtres visibles que MOCHI peut proposer de piloter.
pub fn windows() -> Vec<Window> {
    sys::windows().into_iter().filter(|w| !is_excluded(&w.app)).collect()
}

pub fn find(id: i64) -> Result<Window, String> {
    windows().into_iter().find(|w| w.id as i64 == id).ok_or_else(|| tr!("Cette fenêtre n'existe plus ou n'est pas accessible. Appelle `window_list`.", "This window no longer exists or is not accessible. Call `window_list`.").into())
}

pub use sys::{click, focus, look, press, scroll, type_text, Button};

/// Capture d'une fenêtre, réduite pour le modèle.
pub struct Look {
    pub picture: Picture,
    /// Taille de l'image envoyée.
    pub width: u32,
    pub height: u32,
}

#[cfg(windows)]
mod sys {
    use super::*;
    use base64::Engine;
    use std::{ffi::c_void, mem, ptr, thread::sleep, time::Duration};
    use windows_sys::{
        core::BOOL,
        Win32::{
            Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT},
            Graphics::{
                Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
                Gdi::{CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS},
            },
            Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS},
            System::Threading::{GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION},
            UI::{
                Input::KeyboardAndMouse::*,
                WindowsAndMessaging::*,
            },
        },
    };

    #[derive(Debug, Clone, Copy, PartialEq)]
    pub enum Button {
        Left,
        Right,
        Double,
    }

    fn hwnd(w: &Window) -> HWND {
        w.id as HWND
    }

    fn pid(h: HWND) -> u32 {
        let mut pid = 0;
        // SAFETY : une fenêtre disparue donne simplement 0.
        unsafe { GetWindowThreadProcessId(h, &mut pid) };
        pid
    }

    fn app_name(pid: u32) -> Option<String> {
        // SAFETY : le descripteur est vérifié puis fermé, et le tampon annonce sa vraie taille.
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let (mut buf, mut len) = ([0u16; 1024], 1024);
            let ok = QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len) != 0;
            CloseHandle(process);
            let path = String::from_utf16_lossy(&buf[..len as usize]);
            ok.then(|| path.rsplit('\\').next().unwrap_or("").trim_end_matches(".exe").trim_end_matches(".EXE").to_lowercase())
        }
    }

    unsafe extern "system" fn collect(h: HWND, list: LPARAM) -> BOOL {
        (*(list as *mut Vec<HWND>)).push(h);
        1
    }

    pub fn windows() -> Vec<Window> {
        let mut all: Vec<HWND> = vec![];
        // SAFETY : `collect` ne vit que pendant l'appel, et `all` lui survit.
        unsafe { EnumWindows(Some(collect), &mut all as *mut _ as LPARAM) };
        all.into_iter().filter_map(describe).collect()
    }

    fn describe(h: HWND) -> Option<Window> {
        // SAFETY : lectures simples ; chaque tampon annonce sa vraie taille.
        unsafe {
            let mut cloaked = 0u32;
            DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, &mut cloaked as *mut _ as *mut c_void, 4);
            let tool = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0;
            if IsWindowVisible(h) == 0 || cloaked != 0 || tool {
                return None;
            }
            let mut buf = [0u16; 512];
            let len = GetWindowTextW(h, buf.as_mut_ptr(), 512) as usize;
            let title = String::from_utf16_lossy(&buf[..len]).trim().to_string();
            let owner = pid(h);
            if title.is_empty() || owner == GetCurrentProcessId() {
                return None;
            }
            let mut app = app_name(owner)?;
            if app == "applicationframehost" {
                // Cadre commun aux applications du Store : l'accord doit nommer la vraie application.
                let mut children: Vec<HWND> = vec![];
                EnumChildWindows(h, Some(collect), &mut children as *mut _ as LPARAM);
                app = children.into_iter().map(pid).find(|p| *p != owner).and_then(app_name)?;
            }
            (app != "explorer" || title != "Program Manager").then_some(Window { id: h as isize, app, title })
        }
    }

    fn rect(w: &Window) -> Result<RECT, String> {
        let mut r: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY : `r` est une structure valide.
        if unsafe { GetWindowRect(hwnd(w), &mut r) } == 0 || r.right <= r.left || r.bottom <= r.top {
            return Err(tr!("La fenêtre a disparu.", "The window is gone.").into());
        }
        Ok(r)
    }

    /// Même programme : une boîte de dialogue ouverte par l'application compte comme elle.
    fn belongs(h: HWND, w: &Window) -> bool {
        !h.is_null() && pid(h) == pid(hwnd(w))
    }

    fn in_front(w: &Window) -> bool {
        // SAFETY : aucun argument.
        belongs(unsafe { GetForegroundWindow() }, w)
    }

    pub fn focus(w: &Window) -> Result<(), String> {
        // SAFETY : une fenêtre disparue fait seulement échouer ces appels.
        unsafe {
            if IsIconic(hwnd(w)) != 0 {
                ShowWindow(hwnd(w), SW_RESTORE);
            }
            if !in_front(w) {
                // Windows ne laisse passer au premier plan que le programme qui vient de recevoir une touche.
                send(&[keyboard(VK_MENU, 0, 0)]);
                SetForegroundWindow(hwnd(w));
                send(&[keyboard(VK_MENU, 0, KEYEVENTF_KEYUP)]);
            }
        }
        for _ in 0..20 {
            if in_front(w) {
                return Ok(());
            }
            sleep(Duration::from_millis(50));
        }
        Err(tr!("Windows n'a pas laissé cette fenêtre passer au premier plan.", "Windows did not let this window come to the front.").into())
    }

    pub fn look(w: &Window) -> Result<Look, String> {
        let r = rect(w)?;
        let (width, height) = (r.right - r.left, r.bottom - r.top);
        let mut rgb = Vec::with_capacity((width * height * 3) as usize);
        // SAFETY : l'image de `width * height` pixels de 4 octets est allouée par Windows, lue avant
        // sa libération, et chaque objet créé est libéré.
        unsafe {
            let dc = CreateCompatibleDC(ptr::null_mut());
            let mut info: BITMAPINFO = mem::zeroed();
            info.bmiHeader.biSize = mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = width;
            info.bmiHeader.biHeight = -height;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut bits: *mut c_void = ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
            let drawn = !bitmap.is_null() && !bits.is_null() && {
                let before = SelectObject(dc, bitmap);
                // 2 : PW_RENDERFULLCONTENT, nécessaire pour les navigateurs.
                let ok = PrintWindow(hwnd(w), dc, 2 as PRINT_WINDOW_FLAGS) != 0;
                GdiFlush();
                if ok {
                    for px in std::slice::from_raw_parts(bits as *const u8, (width * height * 4) as usize).chunks_exact(4) {
                        rgb.extend([px[2], px[1], px[0]]);
                    }
                }
                SelectObject(dc, before);
                ok
            };
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            DeleteDC(dc);
            if !drawn {
                return Err(tr!("Cette fenêtre ne peut pas être capturée.", "This window cannot be captured.").into());
            }
        }
        let image = image::RgbImage::from_raw(width as u32, height as u32, rgb).expect("taille exacte");
        let k = scale(width, height);
        let small = |v: i32| ((f64::from(v) * k).round() as u32).max(1);
        let image = if k < 1.0 { image::imageops::resize(&image, small(width), small(height), image::imageops::FilterType::Triangle) } else { image };
        let encode = |format| {
            let mut out = std::io::Cursor::new(vec![]);
            image.write_to(&mut out, format).map(|_| out.into_inner()).map_err(|e| e.to_string())
        };
        let (mut media_type, mut data) = ("image/png", encode(image::ImageFormat::Png)?);
        if data.len() > 1_000_000 {
            (media_type, data) = ("image/jpeg", encode(image::ImageFormat::Jpeg)?);
        }
        let picture = Picture { media_type: media_type.into(), data: base64::engine::general_purpose::STANDARD.encode(data) };
        Ok(Look { picture, width: image.width(), height: image.height() })
    }

    fn send(inputs: &[INPUT]) {
        // SAFETY : le tableau est valide pendant l'appel et annonce la taille réelle de ses éléments.
        unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), mem::size_of::<INPUT>() as i32) };
    }

    fn keyboard(code: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: code, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
    }

    fn mouse(flags: MOUSE_EVENT_FLAGS, data: i32) -> INPUT {
        INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
    }

    /// Place la souris sur un point de la dernière capture, si c'est bien la fenêtre visée qui s'y trouve.
    fn point_at(w: &Window, x: i64, y: i64) -> Result<(), String> {
        let r = rect(w)?;
        let (width, height) = (r.right - r.left, r.bottom - r.top);
        let k = scale(width, height);
        let (px, py) = ((x as f64 / k) as i64, (y as f64 / k) as i64);
        if x < 0 || y < 0 || px >= i64::from(width) || py >= i64::from(height) {
            return Err(tr!("Ce point est en dehors de la fenêtre.", "This point is outside the window.").into());
        }
        let p = POINT { x: r.left + px as i32, y: r.top + py as i32 };
        // SAFETY : appels sans pointeur.
        unsafe {
            if !belongs(GetAncestor(WindowFromPoint(p), GA_ROOT), w) && !belongs(WindowFromPoint(p), w) {
                return Err(tr!("Une autre fenêtre recouvre ce point. Rien n'a été cliqué.", "Another window covers this point. Nothing was clicked.").into());
            }
            SetCursorPos(p.x, p.y);
        }
        sleep(Duration::from_millis(40));
        Ok(())
    }

    pub fn click(w: &Window, x: i64, y: i64, button: Button) -> Result<(), String> {
        point_at(w, x, y)?;
        let (down, up) = if button == Button::Right { (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP) } else { (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP) };
        for _ in 0..if button == Button::Double { 2 } else { 1 } {
            send(&[mouse(down, 0), mouse(up, 0)]);
        }
        Ok(())
    }

    pub fn scroll(w: &Window, x: i64, y: i64, notches: i32) -> Result<(), String> {
        point_at(w, x, y)?;
        send(&[mouse(MOUSEEVENTF_WHEEL, notches * WHEEL_DELTA as i32)]);
        Ok(())
    }

    fn lost() -> String {
        tr!("Une autre fenêtre est passée au premier plan. La saisie s'est arrêtée.", "Another window came to the front. Typing has stopped.").into()
    }

    pub fn press(w: &Window, key: Key) -> Result<(), String> {
        if !in_front(w) {
            return Err(lost());
        }
        let held: Vec<u16> = [(key.ctrl, VK_CONTROL), (key.shift, VK_SHIFT)].into_iter().filter(|(on, _)| *on).map(|(_, k)| k).collect();
        let mut all: Vec<INPUT> = held.iter().map(|k| keyboard(*k, 0, 0)).collect();
        all.extend([keyboard(key.code, 0, 0), keyboard(key.code, 0, KEYEVENTF_KEYUP)]);
        all.extend(held.iter().map(|k| keyboard(*k, 0, KEYEVENTF_KEYUP)));
        send(&all);
        Ok(())
    }

    /// Le champ actif est-il un mot de passe ? `false` si l'application ne le dit pas.
    fn in_password_field() -> bool {
        use windows::Win32::{
            System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED},
            UI::Accessibility::{CUIAutomation, IUIAutomation},
        };
        // SAFETY : appels COM ordinaires ; une initialisation déjà faite sur ce fil est sans effet.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                .and_then(|a| a.GetFocusedElement())
                .and_then(|e| e.CurrentIsPassword())
                .is_ok_and(|p| p.as_bool())
        }
    }

    pub fn type_text(w: &Window, text: &str, enter: bool) -> Result<(), String> {
        if in_password_field() {
            return Err(tr!("Le champ actif est un mot de passe. MOCHI n'en tape jamais : demande à l'utilisateur de le faire.", "The active field is a password. MOCHI never types one: ask the user to do it.").into());
        }
        for part in text.replace("\r\n", "\n").chars().collect::<Vec<_>>().chunks(20) {
            if !in_front(w) {
                return Err(lost());
            }
            for c in part {
                if *c == '\n' {
                    // Entrée seule enverrait un message à moitié écrit.
                    press(w, Key { code: VK_RETURN, ctrl: false, shift: true })?;
                    continue;
                }
                for unit in c.encode_utf16(&mut [0; 2]) {
                    send(&[keyboard(0, *unit, KEYEVENTF_UNICODE), keyboard(0, *unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]);
                }
            }
            sleep(Duration::from_millis(15));
        }
        if enter {
            press(w, Key { code: VK_RETURN, ctrl: false, shift: false })?;
        }
        Ok(())
    }

    /// Écoute Ctrl+Alt+S dans tout Windows. `false` si un autre programme l'utilise.
    pub fn listen(stop: impl Fn() + Send + 'static) -> bool {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // SAFETY : le raccourci et sa file de messages appartiennent à ce fil.
            unsafe {
                let ok = RegisterHotKey(ptr::null_mut(), 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, u32::from(b'S')) != 0;
                let _ = tx.send(ok);
                let mut m: MSG = mem::zeroed();
                while ok && GetMessageW(&mut m, ptr::null_mut(), 0, 0) > 0 {
                    if m.message == WM_HOTKEY {
                        stop();
                    }
                }
            }
        });
        rx.recv().unwrap_or(false)
    }
}

#[cfg(not(windows))]
mod sys {
    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq)]
    pub enum Button {
        Left,
        Right,
        Double,
    }

    fn unsupported<T>() -> Result<T, String> {
        Err(tr!("Le contrôle de l'écran n'existe que sous Windows.", "Screen control only exists on Windows.").into())
    }
    pub fn windows() -> Vec<Window> {
        vec![]
    }
    pub fn focus(_: &Window) -> Result<(), String> {
        unsupported()
    }
    pub fn look(_: &Window) -> Result<Look, String> {
        unsupported()
    }
    pub fn click(_: &Window, _: i64, _: i64, _: Button) -> Result<(), String> {
        unsupported()
    }
    pub fn scroll(_: &Window, _: i64, _: i64, _: i32) -> Result<(), String> {
        unsupported()
    }
    pub fn press(_: &Window, _: Key) -> Result<(), String> {
        unsupported()
    }
    pub fn type_text(_: &Window, _: &str, _: bool) -> Result<(), String> {
        unsupported()
    }
    pub fn listen(_: impl Fn() + Send + 'static) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touches_permises() {
        assert_eq!(key("Enter"), Some(Key { code: 0x0D, ctrl: false, shift: false }));
        assert_eq!(key("ctrl+L"), Some(Key { code: 0x4C, ctrl: true, shift: false }));
        // Collage, menu Démarrer, fermeture, et un texte déguisé en touche.
        for bad in ["ctrl+v", "ctrl+w", "win", "win+r", "alt+f4", "ctrl+alt+s", "a", "ctrl+", ""] {
            assert!(key(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn repere_un_numero_de_carte() {
        for card in ["4242424242424242", "carte : 4242 4242 4242 4242, merci", "5555-5555-5555-4444"] {
            assert!(has_card_number(card), "{card}");
        }
        for ok in ["Rendez-vous le 12 à 18 h", "06 12 34 56 78", "4242424242424241", "commande 123456789012"] {
            assert!(!has_card_number(ok), "{ok}");
        }
    }

    #[test]
    fn programmes_exclus() {
        assert!(is_excluded("powershell") && is_excluded("keepassxc") && !is_excluded("firefox"));
        assert_eq!((scale(3136, 1000), scale(800, 600)), (0.5, 1.0));
    }

    #[test]
    fn pas_de_controle_sans_raccourci_d_arret() {
        // Aucune application n'a donné d'arrêt dans ce test.
        assert!(arm().is_err());
    }
}
