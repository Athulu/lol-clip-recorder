//! Globalny skrót powtórki. Nie ingeruje w grę i nie podsłuchuje innych klawiszy.
//!
//! Naciśnięcia wykrywa na dwa sposoby. `RegisterHotKey` nie wystarcza, bo gra, która
//! przejmuje klawiaturę na wyłączność (DirectInput, tak jak League of Legends), wyłącza
//! skróty innych programów. Dlatego stan samych klawiszy skrótu jest też odczytywany
//! co kilka milisekund.

use std::mem;
use std::ops::RangeInclusive;
use std::ptr;
use std::sync::{mpsc, Arc, Mutex, OnceLock, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, VK_CONTROL, VK_F1, VK_LWIN, VK_MENU, VK_NUMPAD0, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MsgWaitForMultipleObjects, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, PM_REMOVE,
    QS_ALLINPUT, WM_HOTKEY, WM_QUIT,
};

const HOTKEY_ID: i32 = 1;
/// Naciśnięcie klawisza trwa zwykle ponad 50 ms, więc odczyt go nie przeoczy.
const POLL_MS: u32 = 10;
/// Oba sposoby zgłaszają to samo naciśnięcie niemal jednocześnie.
const SAME_PRESS: Duration = Duration::from_millis(150);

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

type PressHandler = Box<dyn Fn(&[Instant]) + Send + Sync>;

#[derive(Default)]
struct Shared {
    presses: Mutex<Vec<Instant>>,
    on_press: OnceLock<PressHandler>,
}

/// Śledzony skrót. Porzucenie kończy śledzenie i zwalnia klawisz dla innych programów.
pub struct ReplayHotkey {
    shared: Arc<Shared>,
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl ReplayHotkey {
    /// `None`, gdy nazwa jest niepoprawna albo klawisz zajmuje inny program.
    pub fn register(name: &str) -> Option<Self> {
        Self::register_shortcut(parse(name)?)
    }

    /// Skrót zajęty przez inny program: zareagują na niego oba programy.
    pub fn watch(name: &str) -> Option<Self> {
        Self::start(parse(name)?, false)
    }

    /// Wywołuje `handler` po każdym naciśnięciu, z chwilami wszystkich dotychczasowych.
    pub fn on_press(self, handler: impl Fn(&[Instant]) + Send + Sync + 'static) -> Self {
        let _ = self.shared.on_press.set(Box::new(handler));
        self
    }

    fn register_shortcut(shortcut: Shortcut) -> Option<Self> {
        Self::start(shortcut, true)
    }

    fn start(shortcut: Shortcut, register: bool) -> Option<Self> {
        let shared = Arc::new(Shared::default());
        let thread_shared = Arc::clone(&shared);
        let (registered_tx, registered_rx) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("replay-hotkey".to_string())
            .spawn(move || {
                let modifiers = shortcut.modifiers | MOD_NOREPEAT;
                // Tworzy kolejkę komunikatów, do której `drop` wysyła `WM_QUIT`.
                // SAFETY: `MSG` składa się z liczb i uchwytów, dla których zera są poprawne.
                unsafe { PeekMessageW(&mut mem::zeroed(), ptr::null_mut(), 0, 0, PM_NOREMOVE) };
                // SAFETY: bez okna komunikaty trafiają do kolejki tego wątku.
                let registered = register
                    && unsafe {
                        RegisterHotKey(ptr::null_mut(), HOTKEY_ID, modifiers, shortcut.key)
                    } != 0;
                let running = registered || !register;
                // SAFETY: funkcja nie ma warunków wstępnych.
                let thread_id = unsafe { GetCurrentThreadId() };
                let _ = registered_tx.send(running.then_some(thread_id));
                if running {
                    collect_presses(shortcut, &thread_shared);
                }
                if registered {
                    // SAFETY: zwalnia klawisz zarejestrowany wyżej przez ten sam wątek.
                    unsafe { UnregisterHotKey(ptr::null_mut(), HOTKEY_ID) };
                }
            })
            .ok()?;
        let thread_id = registered_rx.recv().ok()??;
        Some(Self {
            shared,
            thread_id,
            thread: Some(thread),
        })
    }

    /// Chwile naciśnięć od początku śledzenia.
    pub fn presses(&self) -> Vec<Instant> {
        self.shared.lock().clone()
    }
}

impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Instant>> {
        self.presses.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn add(&self, pressed: Instant) {
        let presses = {
            let mut presses = self.lock();
            presses.push(pressed);
            presses.clone()
        };
        if let Some(handler) = self.on_press.get() {
            handler(&presses);
        }
    }
}

/// Wykrywa naciśnięcie w kolejnych odczytach stanu klawiszy.
struct Poll {
    shortcut: Shortcut,
    was_down: bool,
}

impl Poll {
    /// Przytrzymany klawisz liczy się raz. Tak jak w `RegisterHotKey` modyfikatory muszą
    /// być wciśnięte przed klawiszem i nie może być innych.
    fn pressed(&mut self, down: bool, modifiers: impl FnOnce() -> Option<u32>) -> bool {
        let started = down && !self.was_down;
        self.was_down = down;
        started && modifiers() == Some(self.shortcut.modifiers)
    }
}

fn is_down(key: u32) -> bool {
    // SAFETY: funkcja nie ma warunków wstępnych. Najstarszy bit oznacza wciśnięty klawisz.
    unsafe { GetAsyncKeyState(key as i32) < 0 }
}

/// Wciśnięte modyfikatory. `None`, gdy jest wśród nich klawisz Windows.
fn held_modifiers() -> Option<u32> {
    if is_down(u32::from(VK_LWIN)) || is_down(u32::from(VK_RWIN)) {
        return None;
    }
    let held = [
        (VK_CONTROL, MOD_CONTROL),
        (VK_MENU, MOD_ALT),
        (VK_SHIFT, MOD_SHIFT),
    ]
    .into_iter()
    .filter(|(key, _)| is_down(u32::from(*key)))
    .fold(0, |all, (_, flag)| all | flag);
    Some(held)
}

/// Działa do komunikatu `WM_QUIT`.
fn collect_presses(shortcut: Shortcut, shared: &Shared) {
    let mut poll = Poll {
        shortcut,
        was_down: is_down(shortcut.key),
    };
    let (mut last_polled, mut last_message) = (None::<Instant>, None::<Instant>);
    let recent = |last: Option<Instant>, now: Instant| {
        last.is_some_and(|last| now.duration_since(last) < SAME_PRESS)
    };
    // SAFETY: `MSG` składa się z liczb i uchwytów, dla których zera są poprawne.
    let mut message: MSG = unsafe { mem::zeroed() };
    loop {
        // SAFETY: bez uchwytów funkcja czeka tylko na komunikat albo upływ czasu.
        unsafe { MsgWaitForMultipleObjects(0, ptr::null(), 0, POLL_MS, QS_ALLINPUT) };
        let now = Instant::now();
        if poll.pressed(is_down(shortcut.key), held_modifiers) {
            last_polled = Some(now);
            if !recent(last_message, now) {
                shared.add(now);
            }
        }
        // SAFETY: wskaźnik prowadzi do zainicjowanej struktury na stosie.
        while unsafe { PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
            if message.message == WM_QUIT {
                return;
            }
            if message.message == WM_HOTKEY {
                last_message = Some(now);
                if !recent(last_polled, now) {
                    shared.add(now);
                }
            }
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

    #[test]
    fn polling_counts_each_press_once() {
        let mut poll = Poll {
            shortcut: parse("Ctrl+F3").unwrap(),
            was_down: false,
        };
        let ctrl = || Some(MOD_CONTROL);
        assert!(!poll.pressed(false, ctrl));
        assert!(poll.pressed(true, ctrl));
        assert!(!poll.pressed(true, ctrl));
        assert!(!poll.pressed(false, ctrl));
        assert!(poll.pressed(true, ctrl));
        for other in [Some(0), Some(MOD_CONTROL | MOD_SHIFT), None] {
            assert!(!poll.pressed(false, || other));
            assert!(!poll.pressed(true, || other));
            // Ctrl wciśnięty dopiero po F3 to nie skrót.
            assert!(!poll.pressed(true, ctrl));
        }
    }

    #[test]
    fn taken_shortcut_can_still_be_watched() {
        // Skrót inny niż w pozostałych testach, bo działają równolegle.
        let name = "Ctrl+Alt+Shift+F11";
        let taken = ReplayHotkey::register(name).unwrap();
        assert!(ReplayHotkey::register(name).is_none());
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let watched = ReplayHotkey::watch(name).unwrap().on_press(move |presses| {
            tx.lock().unwrap().send(presses.len()).unwrap();
        });
        // SAFETY: komunikat bez wskaźników, taki jak po naciśnięciu klawisza.
        assert_ne!(
            unsafe { PostThreadMessageW(watched.thread_id, WM_HOTKEY, 1, 0) },
            0
        );
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(1));
        assert_eq!(watched.presses().len(), 1);
        assert!(taken.presses().is_empty());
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
