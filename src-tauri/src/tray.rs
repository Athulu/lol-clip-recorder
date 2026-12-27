//! Ikona w zasobniku Windows. Zamknięcie okna tylko je chowa, aby nagrywanie działało dalej,
//! a całą aplikację kończy dopiero polecenie z menu ikony.

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Window, WindowEvent, Wry};

use crate::models::Language;

const TRAY: &str = "main";
const OPEN: &str = "open";
const QUIT: &str = "quit";

/// Zdarzenie dla frontendu: okno zniknęło, więc film nie może grać dalej w tle.
const WINDOW_HIDDEN: &str = "window-hidden";

pub fn create(app: &AppHandle, language: Language) -> tauri::Result<()> {
    TrayIconBuilder::with_id(TRAY)
        .icon(tauri::include_image!("icons/32x32-mala.png"))
        .tooltip("LoL Clip Recorder")
        .menu(&menu(app, language)?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            OPEN => show_window(app),
            QUIT => quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_window(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

fn menu(app: &AppHandle, language: Language) -> tauri::Result<Menu<Wry>> {
    let (open, quit) = match language {
        Language::Polish => ("Otwórz", "Zakończ"),
        Language::English => ("Open", "Quit"),
    };
    let item = |id, text| MenuItem::with_id(app, id, text, true, None::<&str>);
    Menu::with_items(app, &[&item(OPEN, open)?, &item(QUIT, quit)?])
}

pub fn set_language(app: &AppHandle, language: Language) {
    let Some(tray) = app.tray_by_id(TRAY) else {
        return;
    };
    let changed = menu(app, language).and_then(|menu| tray.set_menu(Some(menu)));
    if let Err(err) = changed {
        eprintln!("{err}");
    }
}

/// Pokazuje okno schowane, zminimalizowane albo zasłonięte.
pub fn show_window(app: &AppHandle) {
    for window in app.webview_windows().values() {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let WindowEvent::CloseRequested { api, .. } = event else {
        return;
    };
    // Bez ikony schowanego okna nie dałoby się ani otworzyć, ani zamknąć.
    if window.app_handle().tray_by_id(TRAY).is_none() || window.hide().is_err() {
        return;
    }
    api.prevent_close();
    let _ = window.emit(WINDOW_HIDDEN, ());
}

/// Okno i ikona znikają od razu, a trwające nagranie jest jeszcze zapisywane.
fn quit(app: &AppHandle) {
    for window in app.webview_windows().values() {
        let _ = window.hide();
    }
    if let Some(tray) = app.tray_by_id(TRAY) {
        let _ = tray.set_visible(false);
    }
    app.exit(0);
}
