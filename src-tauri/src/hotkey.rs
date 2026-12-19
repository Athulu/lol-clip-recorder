//! Globalny klawisz powtórki. Używa wyłącznie `RegisterHotKey`: nie ingeruje w grę i nie
//! podsłuchuje innych klawiszy.

use std::mem;
use std::ptr;
use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT, VK_F1,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetMessageW, PostThreadMessageW, MSG, WM_HOTKEY, WM_QUIT,
};

const HOTKEY_ID: i32 = 1;

/// Kod klawisza dla nazw od `F1` do `F11`. `F12` rezerwuje system dla debuggerów.
pub fn parse_key(name: &str) -> Option<u32> {
    let number: u32 = name.strip_prefix('F')?.parse().ok()?;
    let canonical = (1..=11).contains(&number) && name == format!("F{number}");
    canonical.then(|| u32::from(VK_F1) + number - 1)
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
        Self::register_code(parse_key(name)?)
    }

    fn register_code(key: u32) -> Option<Self> {
        let presses = Arc::new(Mutex::new(Vec::new()));
        let thread_presses = Arc::clone(&presses);
        let (registered_tx, registered_rx) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("replay-hotkey".to_string())
            .spawn(move || {
                // SAFETY: bez okna komunikaty trafiają do kolejki tego wątku, którą
                // `RegisterHotKey` tworzy, jeśli jeszcze nie istnieje.
                let registered =
                    unsafe { RegisterHotKey(ptr::null_mut(), HOTKEY_ID, MOD_NOREPEAT, key) } != 0;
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
    fn only_f1_to_f11_are_accepted() {
        assert_eq!(parse_key("F1"), Some(0x70));
        assert_eq!(parse_key("F3"), Some(0x72));
        assert_eq!(parse_key("F11"), Some(0x7A));
        for name in ["F0", "F12", "F03", "f3", "3", "F", "", "Ctrl"] {
            assert_eq!(parse_key(name), None, "{name}");
        }
    }

    /// F24 nie ma na zwykłych klawiaturach, więc test nikomu nie zabiera klawisza.
    #[test]
    fn presses_are_collected_and_key_is_released() {
        let key = u32::from(VK_F24);
        let hotkey = ReplayHotkey::register_code(key).unwrap();
        assert!(ReplayHotkey::register_code(key).is_none());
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
        assert!(ReplayHotkey::register_code(key).is_some());
    }
}
