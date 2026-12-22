//! Kafelek z potwierdzeniem w prawym górnym rogu głównego ekranu.
//!
//! To zwykłe okno Windows nad grą: nie zabiera jej fokusu ani kliknięć i niczego do niej nie
//! wstrzykuje. Nie widać go na nagraniu.

use std::mem;
use std::ptr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Once;
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::core::w;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect, GetDC,
    GetTextExtentPoint32W, ReleaseDC, SelectObject, SetBkMode, SetTextColor, CLEARTYPE_QUALITY,
    DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FW_SEMIBOLD, HFONT, PAINTSTRUCT, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
    GetSystemMetrics, GetWindowLongPtrW, MsgWaitForMultipleObjects, PeekMessageW, RegisterClassW,
    SetLayeredWindowAttributes, SetWindowDisplayAffinity, SetWindowLongPtrW, ShowWindow,
    GWLP_USERDATA, LWA_ALPHA, MSG, PM_REMOVE, QS_ALLINPUT, SM_CXSCREEN, SW_SHOWNOACTIVATE,
    WDA_EXCLUDEFROMCAPTURE, WM_PAINT, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const VISIBLE: Duration = Duration::from_secs(2);
/// Kolory jak w oknie aplikacji, zapisane jako `0x00BBGGRR`.
const BACKGROUND: u32 = 0x0024_1B18;
const ACCENT: u32 = 0x005E_C522;
const TEXT: u32 = 0x00F0_E8E2;

/// Wymiary dla skali 100%.
const HEIGHT: i32 = 44;
const PADDING: i32 = 16;
const STRIPE: i32 = 4;
const FONT_HEIGHT: i32 = 17;
const MARGIN_RIGHT: i32 = 16;
/// Poniżej wyniku i zegara, które League of Legends pokazuje w samym rogu.
const MARGIN_TOP: i32 = 48;

/// Numer najnowszego kafelka; starszy znika od razu.
static NEWEST: AtomicU32 = AtomicU32::new(0);

struct Tile {
    text: Vec<u16>,
    font: HFONT,
    dpi: i32,
}

impl Tile {
    fn scaled(&self, size: i32) -> i32 {
        size * self.dpi / 96
    }
}

/// Pokazuje kafelek na 2 s i nie czeka, aż zniknie.
pub fn show(text: String) {
    let number = NEWEST.fetch_add(1, Ordering::SeqCst) + 1;
    // Bez kafelka powtórka i tak się zapisze, więc błąd nie jest zgłaszany.
    let _ = thread::Builder::new()
        .name("replay-tile".to_string())
        .spawn(move || run(&text, number));
}

fn run(text: &str, number: u32) {
    // SAFETY: funkcja nie ma warunków wstępnych.
    let dpi = unsafe { GetDpiForSystem() } as i32;
    // SAFETY: nazwa czcionki to stały napis zakończony zerem.
    let font = unsafe {
        CreateFontW(
            -FONT_HEIGHT * dpi / 96,
            0,
            0,
            0,
            FW_SEMIBOLD as i32,
            0,
            0,
            0,
            1, // DEFAULT_CHARSET, czyli także polskie znaki.
            0,
            0,
            u32::from(CLEARTYPE_QUALITY),
            0,
            w!("Segoe UI"),
        )
    };
    let tile = Tile {
        text: text.encode_utf16().collect(),
        font,
        dpi,
    };
    if let Some(window) = create_window(&tile) {
        pump_messages(number);
        // SAFETY: okno utworzył ten wątek i nikt inny go nie zamyka.
        unsafe { DestroyWindow(window) };
    }
    // SAFETY: okno, które używało czcionki, już nie istnieje.
    unsafe { DeleteObject(font) };
}

/// `tile` musi istnieć dłużej niż okno, które trzyma do niego wskaźnik.
fn create_window(tile: &Tile) -> Option<HWND> {
    const CLASS: *const u16 = w!("LolClipRecorderTile");
    static REGISTER: Once = Once::new();
    // SAFETY: `None` w miejscu nazwy oznacza plik tego procesu.
    let instance = unsafe { GetModuleHandleW(ptr::null()) };
    REGISTER.call_once(|| {
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: CLASS,
            // SAFETY: pozostałe pola to liczby i uchwyty, dla których zera są poprawne.
            ..unsafe { mem::zeroed() }
        };
        // SAFETY: struktura i nazwa klasy są poprawne w trakcie wywołania.
        unsafe { RegisterClassW(&class) };
    });
    let width = text_width(tile) + tile.scaled(STRIPE + 2 * PADDING);
    // SAFETY: funkcja nie ma warunków wstępnych.
    let left = unsafe { GetSystemMetrics(SM_CXSCREEN) } - width - tile.scaled(MARGIN_RIGHT);
    // SAFETY: klasa jest zarejestrowana, a napisy są stałe i zakończone zerem.
    let window = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW,
            CLASS,
            w!("LoL Clip Recorder"),
            WS_POPUP,
            left,
            tile.scaled(MARGIN_TOP),
            width,
            tile.scaled(HEIGHT),
            ptr::null_mut(),
            ptr::null_mut(),
            instance,
            ptr::null(),
        )
    };
    if window.is_null() {
        return None;
    }
    let corners = DWMWCP_ROUND;
    // SAFETY: okno należy do tego wątku, a wskaźniki do danych żyjących w trakcie wywołań;
    // `tile` żyje dłużej niż okno. Zaokrąglenie i ukrycie na nagraniu mogą się nie udać na
    // starszych systemach, co niczego nie psuje.
    unsafe {
        SetWindowLongPtrW(window, GWLP_USERDATA, ptr::from_ref(tile) as isize);
        DwmSetWindowAttribute(
            window,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            ptr::from_ref(&corners).cast(),
            mem::size_of_val(&corners) as u32,
        );
        SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE);
        SetLayeredWindowAttributes(window, 0, 240, LWA_ALPHA);
        ShowWindow(window, SW_SHOWNOACTIVATE);
    }
    Some(window)
}

/// Obsługuje okno, dopóki kafelek ma być widoczny.
fn pump_messages(number: u32) {
    let shown = Instant::now();
    // SAFETY: `MSG` składa się z liczb i uchwytów, dla których zera są poprawne.
    let mut message: MSG = unsafe { mem::zeroed() };
    while shown.elapsed() < VISIBLE && NEWEST.load(Ordering::SeqCst) == number {
        // SAFETY: bez uchwytów funkcja czeka tylko na komunikat albo upływ czasu.
        unsafe { MsgWaitForMultipleObjects(0, ptr::null(), 0, 30, QS_ALLINPUT) };
        // SAFETY: wskaźnik prowadzi do zainicjowanej struktury na stosie.
        while unsafe { PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
            // SAFETY: komunikat pochodzi z `PeekMessageW`.
            unsafe { DispatchMessageW(&message) };
        }
    }
}

fn text_width(tile: &Tile) -> i32 {
    let mut size = SIZE { cx: 0, cy: 0 };
    // SAFETY: kontekst ekranu jest zwalniany po pomiarze, a napis ma podaną długość.
    unsafe {
        let dc = GetDC(ptr::null_mut());
        let previous = SelectObject(dc, tile.font);
        GetTextExtentPoint32W(dc, tile.text.as_ptr(), tile.text.len() as i32, &mut size);
        SelectObject(dc, previous);
        ReleaseDC(ptr::null_mut(), dc);
    }
    size.cx
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_PAINT {
        // SAFETY: wskaźnik ustawia `create_window`, a `Tile` żyje dłużej niż okno.
        if let Some(tile) =
            unsafe { (GetWindowLongPtrW(window, GWLP_USERDATA) as *const Tile).as_ref() }
        {
            // SAFETY: okno jest poprawne, bo właśnie dostało komunikat.
            unsafe { paint(window, tile) };
            return 0;
        }
    }
    // SAFETY: argumenty pochodzą wprost od systemu.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// # Safety
/// `window` musi być oknem tego wątku w trakcie obsługi `WM_PAINT`.
unsafe fn paint(window: HWND, tile: &Tile) {
    // SAFETY: wszystkie uchwyty powstają i są zwalniane tutaj, a wskaźniki prowadzą do
    // zmiennych na stosie.
    unsafe {
        let mut painting: PAINTSTRUCT = mem::zeroed();
        let mut area: RECT = mem::zeroed();
        let dc = BeginPaint(window, &mut painting);
        GetClientRect(window, &mut area);
        let fill = |area: &RECT, color: u32| {
            let brush = CreateSolidBrush(color);
            FillRect(dc, area, brush);
            DeleteObject(brush);
        };
        fill(&area, BACKGROUND);
        let stripe = RECT {
            right: tile.scaled(STRIPE),
            ..area
        };
        fill(&stripe, ACCENT);
        let previous = SelectObject(dc, tile.font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, TEXT);
        area.left = tile.scaled(STRIPE + PADDING);
        let flags = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
        DrawTextW(
            dc,
            tile.text.as_ptr(),
            tile.text.len() as i32,
            &mut area,
            flags,
        );
        SelectObject(dc, previous);
        EndPaint(window, &painting);
    }
}
