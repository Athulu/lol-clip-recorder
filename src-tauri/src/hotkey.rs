//! Globalny skrót powtórki. Używa wyłącznie `RegisterHotKey`: nie ingeruje w grę i nie
//! podsłuchuje innych klawiszy.

use std::mem;
use std::ops::RangeInclusive;
use std::ptr;
use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, VK_F1,
    VK_NUMPAD0,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetMessageW, PostThreadMessageW, MSG, WM_HOTKEY, WM_QUIT,
};

const HOTKEY_ID: i32 = 1;

/// Te same nazwy i kody zna `src/hotkey.ts`.
const NAMED_KEYS: [(&str, u32); 23] = [
    ("Pause", 19),
    ("Space", 32),
    ("PageUp", 33),
    ("PageDown", 34),
    ("End", 35),
    ("Home", 36),
    ("Left", 37),
    ("Up", 38),
    ("Right", 39),
    ("Down", 40),
    ("Insert", 45),
    ("Delete", 46),
    (";", 186),
    ("=", 187),
    (",", 188),
    ("-", 189),
    (".", 190),
    ("/", 191),
    ("`", 192),
    ("[", 219),
    ("\\", 220),
    ("]", 221),
    ("'", 222),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    modifiers: u32,
    key: u32,
}

/// Skrót taki jak `F3` albo `Ctrl+Alt+Shift+K`, z modyfikatorami w tej kolejności.
pub fn parse(name: &str) -> Option<Shortcut> {
    let mut key = name;
    let mut modifiers = 0;
    for (prefix, flag) in [
        ("Ctrl+", MOD_CONTROL),
        ("Alt+", MOD_ALT),
        ("Shift+", MOD_SHIFT),
    ] {
        if let Some(rest) = key.strip_prefix(prefix) {
            key = rest;
            modifiers |= flag;
        }
    }
    Some(Shortcut {
        modifiers,
        key: parse_key(key)?,
    })
}

/// `F12` rezerwuje system dla debuggerów.
fn parse_key(name: &str) -> Option<u32> {
    if let [key @ (b'A'..=b'Z' | b'0'..=b'9')] = name.as_bytes() {
        return Some(u32::from(*key));
    }
    let numbered = |prefix: &str, range: RangeInclusive<u32>, first: u32| {
        let number = name.strip_prefix(prefix)?.parse().ok()?;
        let canonical = range.contains(&number) && name == format!("{prefix}{number}");
        canonical.then(|| first + number - range.start())
    };
    numbered("F", 1..=11, u32::from(VK_F1))
        .or_else(|| numbered("Num", 0..=9, u32::from(VK_NUMPAD0)))
        .or_else(|| {
            NAMED_KEYS
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, code)| *code)
        })
}

/// Zarejestrowany klawisz. Porzucenie zwalnia go dla innych programów.
pub struct ReplayHotkey {
    presses: Arc<Mutex<Vec<Instant>>>,
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl ReplayHotkey {
    /// `None`, gdy nazwa jest niepoprawna albo klawisz zajmuje inny program.
    pub fn register(name: &str) -> Option<Self> {
        Self::register_shortcut(parse(name)?)
    }

    fn register_shortcut(shortcut: Shortcut) -> Option<Self> {
        let presses = Arc::new(Mutex::new(Vec::new()));
        let thread_presses = Arc::clone(&presses);
        let (registered_tx, registered_rx) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("replay-hotkey".to_string())
            .spawn(move || {
                let modifiers = shortcut.modifiers | MOD_NOREPEAT;
                // SAFETY: bez okna komunikaty trafiają do kolejki tego wątku, którą
                // `RegisterHotKey` tworzy, jeśli jeszcze nie istnieje.
                let registered =
                    unsafe { RegisterHotKey(ptr::null_mut(), HOTKEY_ID, modifiers, shortcut.key) }
                        != 0;
                // SAFETY: funkcja nie ma warunków wstępnych.
                let thread_id = unsafe { GetCurrentThreadId() };
                let _ = registered_tx.send(registered.then_some(thread_id));
                if registered {
                    collect_presses(&thread_presses);
                    // SAFETY: zwalnia klawisz zarejestrowany wyżej przez ten sam wątek.
                    unsafe { UnregisterHotKey(ptr::null_mut(), HOTKEY_ID) };
                }
            })
            .ok()?;
        let thread_id = registered_rx.recv().ok()??;
        Some(Self {
            presses,
            thread_id,
            thread: Some(thread),
        })
    }

    /// Chwile naciśnięć od zarejestrowania klawisza.
    pub fn presses(&self) -> Vec<Instant> {
        let presses = self.presses.lock();
        presses.unwrap_or_else(PoisonError::into_inner).clone()
    }
}

/// Działa do komunikatu `WM_QUIT`.
fn collect_presses(presses: &Mutex<Vec<Instant>>) {
    // SAFETY: `MSG` składa się z liczb i uchwytów, dla których zera są poprawne.
    let mut message: MSG = unsafe { mem::zeroed() };
    // SAFETY: wskaźnik prowadzi do zainicjowanej struktury na stosie.
    while unsafe { GetMessageW(&mut message, ptr::null_mut(), 0, 0) } > 0 {
        if message.message == WM_HOTKEY {
            let mut presses = presses.lock().unwrap_or_else(PoisonError::into_inner);
            presses.push(Instant::now());
        }
    }
}

impl Drop for ReplayHotkey {
    fn drop(&mut self) {
        // SAFETY: wątek żyje, dopóki nie dostanie tego komunikatu, i ma już swoją kolejkę.
        let posted = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) } != 0;
        if let (true, Some(thread)) = (posted, self.thread.take()) {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_F24;

    #[test]
    fn only_known_shortcuts_are_accepted() {
        let all = MOD_CONTROL | MOD_ALT | MOD_SHIFT;
        for (name, modifiers, key) in [
            ("F1", 0, 0x70),
            ("F11", 0, 0x7A),
            ("Ctrl+F3", MOD_CONTROL, 0x72),
            ("Ctrl+Alt+Shift+K", all, 0x4B),
            ("Alt+Shift+5", MOD_ALT | MOD_SHIFT, 0x35),
            ("Num7", 0, 0x67),
            ("Shift+PageUp", MOD_SHIFT, 0x21),
            ("Ctrl+\\", MOD_CONTROL, 0xDC),
        ] {
            assert_eq!(parse(name), Some(Shortcut { modifiers, key }), "{name}");
        }
        for name in [
            "F0",
            "F12",
            "F03",
            "f3",
            "",
            "Ctrl",
            "Ctrl+",
            "Shift+Ctrl+F3",
            "Win+K",
            "Num10",
            "Enter",
            "Ctrl + F3",
        ] {
            assert_eq!(parse(name), None, "{name}");
        }
    }

    /// F24 nie ma na zwykłych klawiaturach, więc test nikomu nie zabiera klawisza.
    #[test]
    fn presses_are_collected_and_key_is_released() {
        let key = Shortcut {
            modifiers: MOD_CONTROL,
            key: u32::from(VK_F24),
        };
        let without_ctrl = Shortcut {
            modifiers: 0,
            ..key
        };
        let hotkey = ReplayHotkey::register_shortcut(key).unwrap();
        assert!(ReplayHotkey::register_shortcut(key).is_none());
        assert!(ReplayHotkey::register_shortcut(without_ctrl).is_some());
        for _ in 0..2 {
            // SAFETY: komunikat bez wskaźników, taki jak po naciśnięciu klawisza.
            let sent = unsafe { PostThreadMessageW(hotkey.thread_id, WM_HOTKEY, 1, 0) };
            assert_ne!(sent, 0);
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while hotkey.presses().len() < 2 {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(10));
        }
        drop(hotkey);
        assert!(ReplayHotkey::register_shortcut(key).is_some());
    }
}
