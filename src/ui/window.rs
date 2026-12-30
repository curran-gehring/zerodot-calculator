//! The window: message handling, input, and painting the approved layout.

use std::cell::RefCell;
use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, Result, w};
use zerodot::dates::Date;
use zerodot::{Angle, Calc, Editor, EditorView, MathLine, TapeLine, TapeSym};

mod history;
use super::gfx::{self, Align, Font, Gfx};
use super::hotkey::{self, WM_APP_TOGGLE};
use super::layout::{self, Action, KEYS, KeyKind, Rect};
use super::theme::{DARK, LIGHT, Theme, mix};
use zerodot::hotkey::{SHORTCUTS, Shortcut};

// A debug build runs beside the installed copy instead of handing off to it.
#[cfg(not(debug_assertions))]
const CLASS: PCWSTR = w!("ZeroDotCalculator");
#[cfg(not(debug_assertions))]
const INSTANCE: PCWSTR = w!("Local\\ZeroDotCalculator.SingleInstance");
#[cfg(debug_assertions)]
const CLASS: PCWSTR = w!("ZeroDotCalculatorDev");
#[cfg(debug_assertions)]
const INSTANCE: PCWSTR = w!("Local\\ZeroDotCalculator.SingleInstance.Dev");
const TIMER_CARET: usize = 1;
const TIMER_FLASH: usize = 2;
/// The id of the F24 hotkey the chord types (see `run`).
const HOTKEY_F24: i32 = 1;
/// Posted when a nested message was handled without the app state: re-read it then.
const WM_APP_SYNC: u32 = WM_APP + 1;
const FLASH: Duration = Duration::from_millis(110);
const CF_UNICODETEXT: u32 = 13;
const WM_MOUSELEAVE: u32 = 0x02A3;
/// Oldest tape lines are dropped past this many.
const TAPE_MAX: usize = 2000;
const LINE_H: f32 = 19.0;
/// Font sizes of the expression line and the tape (Bahnschrift, px).
const EXPR_PX: f32 = 15.0;
const TAPE_PX: f32 = 15.0;
/// The unit after an answer (`kcal/kg`, `days`): size and space before it.
const UNIT_PX: f32 = 20.0;
const UNIT_GAP: f32 = 6.0;
/// What a line of plain 15 px text (or one raised level) reaches above its baseline.
const PLAIN_ASCENT: f32 = 14.0;
const TOTAL_H: f32 = 22.0;
const GAP_H: f32 = 8.0;

#[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq)]
enum TapeItem {
    Line(TapeLine),
    Gap,
}

impl TapeItem {
    fn height(&self) -> f32 {
        match self {
            TapeItem::Gap => GAP_H,
            TapeItem::Line(l) => {
                let base = if l.sym == TapeSym::Total {
                    TOTAL_H
                } else {
                    LINE_H
                };
                base + tall_extra(l)
            }
        }
    }
}

/// Extra room above a tape line whose powers or roots reach higher than plain text.
fn tall_extra(l: &TapeLine) -> f32 {
    (gfx::math_ascent(&l.text, TAPE_PX) - PLAIN_ASCENT)
        .max(0.0)
        .ceil()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Key(usize),
    Tape(usize),
    Angle,
    Pin,
    Close,
}

struct App {
    hwnd: HWND,
    gfx: Gfx,
    calc: Calc,
    editor: Editor,
    angle: Angle,
    tape: Vec<TapeItem>,
    tape_scroll: f32,
    /// Tape lines drawn in the last frame that can be clicked: (rect, index into `tape`).
    tape_hits: Vec<(Rect, usize)>,
    theme: Theme,
    scale: f32,
    hover: Option<Target>,
    pressed: Option<Target>,
    clear: ClearHistory,
    flash: Option<(usize, Instant)>,
    pinned: bool,
    caret_on: bool,
    active: bool,
    tracking: bool,
    placed: bool,
}

pub fn fatal(msg: &str) {
    let text: Vec<u16> = msg.encode_utf16().chain([0]).collect();
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            w!("ZeroDot Calculator"),
            MB_ICONERROR,
        );
    }
}

pub fn run(background: bool) -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        // One copy only: a second launch shows the first one's window and exits.
        let _mutex = CreateMutexW(None, true, INSTANCE)?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if !background {
                // The first copy may still be creating its window: wait up to 2 s for it.
                for _ in 0..100 {
                    if let Ok(existing) = FindWindowW(CLASS, None) {
                        let how = if IsIconic(existing).as_bool() {
                            SW_RESTORE
                        } else {
                            SW_SHOW
                        };
                        let _ = ShowWindow(existing, how);
                        let _ = SetForegroundWindow(existing);
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
            return Ok(());
        }

        let hinstance = GetModuleHandleW(None)?;
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: app_icon(hinstance.into(), SM_CXICON),
            hIconSm: app_icon(hinstance.into(), SM_CXSMICON),
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassExW(&wc) == 0 {
            return Err(windows::core::Error::from_thread());
        }

        let app = Box::new(RefCell::new(App {
            hwnd: HWND::default(),
            gfx: Gfx::new()?,
            calc: Calc::new(),
            editor: Editor::new(),
            angle: Angle::Deg,
            tape: history::load(),
            tape_scroll: 0.0,
            tape_hits: Vec::new(),
            theme: read_theme(),
            scale: 1.0,
            hover: None,
            pressed: None,
            clear: ClearHistory::default(),
            flash: None,
            pinned: false,
            caret_on: true,
            active: false,
            tracking: false,
            placed: false,
        }));
        let raw: *mut RefCell<App> = Box::into_raw(app);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            CLASS,
            w!("Calculator"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            layout::W as i32,
            layout::H as i32,
            None,
            None,
            Some(hinstance.into()),
            Some(raw as *const c_void),
        )?;
        {
            let mut app = (*raw).borrow_mut();
            app.scale = GetDpiForWindow(hwnd) as f32 / 96.0;
            let dpi = 96.0 * app.scale;
            app.gfx.set_dpi(dpi);
            app.apply_frame_theme();
            // Windows fades a window out for about a third of a second after it hides, so
            // the hotkey's hide lagged its show; the window skips those animations.
            let off: BOOL = true.into();
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_TRANSITIONS_FORCEDISABLED,
                &off as *const BOOL as *const c_void,
                std::mem::size_of::<BOOL>() as u32,
            );
            app.size_window(None);
            if !background {
                app.show();
            }
        }
        // Windows lets a program take the front only in answer to input it was sent, such as
        // its own hotkey; the chord types F24 (no keyboard has it) to arrive that way. If F24
        // is taken, the chord posts instead and the window may open behind the app in front.
        let via_f24 = RegisterHotKey(Some(hwnd), HOTKEY_F24, MOD_NOREPEAT, VK_F24.0.into()).is_ok();
        if let Err(e) = hotkey::start(hwnd, via_f24) {
            fatal(&format!("The 0 + . hotkey could not start: {e}"));
        }

        let mut msg = MSG::default();
        // GetMessageW returns 0 on WM_QUIT and -1 on failure; stop on both.
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        drop(Box::from_raw(raw));
        Ok(())
    }
}

type Destination = (HWND, u32, u32);
thread_local! {
    static RETURN_TO: std::cell::Cell<Option<Destination>>=const {std::cell::Cell::new(None)};
}

fn destination(hwnd: HWND) -> Option<Destination> {
    unsafe {
        if hwnd.0.is_null() || !IsWindowVisible(hwnd).as_bool() {
            return None;
        }
        let mut pid = 0;
        let thread = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        (thread != 0 && pid != std::process::id()).then_some((hwnd, thread, pid))
    }
}

fn last_total(tape: &[TapeItem]) -> Option<&str> {
    tape.iter().rev().find_map(|item| match item {
        TapeItem::Line(l) if l.sym == TapeSym::Total => l.reuse.as_deref(),
        _ => None,
    })
}

/// Shows the window in front (restoring it if minimized).
fn show(hwnd: HWND) {
    unsafe {
        let previous = GetForegroundWindow();
        if previous != hwnd {
            RETURN_TO.set(destination(previous));
        }
        let how = if IsIconic(hwnd).as_bool() {
            SW_RESTORE
        } else {
            SW_SHOW
        };
        let _ = ShowWindow(hwnd, how);
        let _ = SetForegroundWindow(hwnd);
    }
}

/// The hotkey: hides the window when it is in front, otherwise brings it there.
fn toggle(hwnd: HWND) {
    unsafe {
        if IsWindowVisible(hwnd).as_bool() && GetForegroundWindow() == hwnd {
            let _ = ShowWindow(hwnd, SW_HIDE);
        } else {
            show(hwnd);
        }
    }
}

/// The embedded app icon (resource 1) drawn for one system icon size, not scaled from another.
fn app_icon(instance: HINSTANCE, size: SYSTEM_METRICS_INDEX) -> HICON {
    unsafe {
        let px = GetSystemMetrics(size);
        LoadImageW(
            Some(instance),
            PCWSTR(1 as _),
            IMAGE_ICON,
            px,
            px,
            LR_DEFAULTCOLOR,
        )
        .map(|h| HICON(h.0))
        .unwrap_or_default()
    }
}

fn read_theme() -> Theme {
    let mut light: u32 = 1;
    let mut size = std::mem::size_of::<u32>() as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut light as *mut u32 as *mut c_void),
            Some(&mut size),
        )
    };
    if r == ERROR_SUCCESS && light == 0 {
        DARK
    } else {
        LIGHT
    }
}

fn loword(v: usize) -> i32 {
    (v & 0xFFFF) as i16 as i32
}

fn hiword(v: usize) -> i32 {
    ((v >> 16) & 0xFFFF) as i16 as i32
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_ACTIVATE {
            if loword(wp.0) == WA_INACTIVE as i32 {
                RETURN_TO.set(None);
            } else if lp.0 != 0 {
                RETURN_TO.set(destination(HWND(lp.0 as *mut _)));
            }
        }
        if msg == WM_NCCREATE {
            let cs = &*(lp.0 as *const CREATESTRUCTW);
            let cell = cs.lpCreateParams as *const RefCell<App>;
            (*cell).borrow_mut().hwnd = hwnd;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cell as isize);
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<App>;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        // A Win32 call inside a handler (SetWindowPos, ShowWindow, DestroyWindow) can send
        // a message straight back here while the app is borrowed. The RefCell turns that
        // into a nested call that never touches app state, instead of a second `&mut App`.
        let Ok(mut app) = (*ptr).try_borrow_mut() else {
            return nested(hwnd, msg, wp, lp);
        };
        match app.handle(msg, wp, lp) {
            Some(r) => r,
            None => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

/// A message that arrived while the app was mid-handler. Only stateless handling happens
/// here; anything that depends on app state is redone by WM_APP_SYNC afterwards.
unsafe fn nested(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_NCCALCSIZE if wp.0 != 0 => LRESULT(0),
            WM_ERASEBKGND => LRESULT(1),
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            WM_CLOSE => {
                let _ = ShowWindow(hwnd, SW_HIDE);
                LRESULT(0)
            }
            // A modal loop (dragging the window) can deliver the hotkey here.
            WM_APP_TOGGLE | WM_HOTKEY => {
                toggle(hwnd);
                LRESULT(0)
            }
            WM_DPICHANGED => {
                // Move to the rectangle Windows suggests; sync() then rescales.
                let r = &*(lp.0 as *const RECT);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                let _ = PostMessageW(Some(hwnd), WM_APP_SYNC, WPARAM(0), LPARAM(0));
                LRESULT(0)
            }
            _ => {
                if matches!(msg, WM_SIZE | WM_SHOWWINDOW | WM_ACTIVATE | WM_PAINT) {
                    let _ = PostMessageW(Some(hwnd), WM_APP_SYNC, WPARAM(0), LPARAM(0));
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
        }
    }
}

impl App {
    /// After nested messages: re-reads size, activation and placement, and redraws.
    fn sync(&mut self) {
        // A DPI change may have arrived nested; take the window's DPI as it is now.
        let scale = unsafe { GetDpiForWindow(self.hwnd) } as f32 / 96.0;
        if scale != self.scale {
            self.scale = scale;
            self.gfx.set_dpi(96.0 * scale);
            self.size_window(None);
        }
        self.gfx.resize(self.hwnd);
        let active = unsafe { GetActiveWindow() } == self.hwnd;
        if active != self.active {
            self.set_active(active);
        }
        if unsafe { IsWindowVisible(self.hwnd) }.as_bool() && !self.placed {
            self.center_on_cursor_monitor();
        }
        self.redraw();
    }

    fn set_active(&mut self, active: bool) {
        self.clear.before_dot = None;
        self.active = active;
        self.caret_on = true;
        unsafe {
            if active {
                SetTimer(Some(self.hwnd), TIMER_CARET, GetCaretBlinkTime(), None);
            } else {
                let _ = KillTimer(Some(self.hwnd), TIMER_CARET);
            }
        }
        self.redraw();
    }

    fn handle(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        unsafe {
            match msg {
                // The whole window is client area; DWM still draws the shadow and rounded corners.
                WM_NCCALCSIZE if wp.0 != 0 => Some(LRESULT(0)),
                WM_NCHITTEST => {
                    let (x, y) =
                        self.screen_to_logical(loword(lp.0 as usize), hiword(lp.0 as usize));
                    let caption = y < layout::TITLE_H
                        && !layout::PIN.contains(x, y)
                        && !layout::CLOSE.contains(x, y);
                    Some(LRESULT(if caption { HTCAPTION } else { HTCLIENT } as isize))
                }
                WM_ERASEBKGND => Some(LRESULT(1)),
                WM_PAINT => {
                    let mut ps = PAINTSTRUCT::default();
                    BeginPaint(self.hwnd, &mut ps);
                    if let Err(e) = self.paint() {
                        eprintln!("paint failed: {e}");
                    }
                    let _ = EndPaint(self.hwnd, &ps);
                    Some(LRESULT(0))
                }
                WM_SIZE => {
                    self.gfx.resize(self.hwnd);
                    None
                }
                WM_DPICHANGED => {
                    self.scale = hiword(wp.0) as f32 / 96.0;
                    self.gfx.set_dpi(96.0 * self.scale);
                    let r = &*(lp.0 as *const RECT);
                    self.size_window(Some((r.left, r.top)));
                    Some(LRESULT(0))
                }
                WM_SETTINGCHANGE => {
                    if lp.0 == 0 {
                        return None;
                    }
                    let name = PCWSTR(lp.0 as *const u16).to_string().unwrap_or_default();
                    if name == "ImmersiveColorSet" {
                        self.theme = read_theme();
                        self.apply_frame_theme();
                        self.redraw();
                    }
                    None
                }
                WM_ACTIVATE => {
                    self.set_active(loword(wp.0) != WA_INACTIVE as i32);
                    None
                }
                WM_APP_SYNC => {
                    self.sync();
                    Some(LRESULT(0))
                }
                WM_APP_TOGGLE => {
                    toggle(self.hwnd);
                    Some(LRESULT(0))
                }
                WM_HOTKEY if wp.0 == HOTKEY_F24 as usize => {
                    toggle(self.hwnd);
                    Some(LRESULT(0))
                }
                WM_SHOWWINDOW if wp.0 != 0 => {
                    if !self.placed {
                        self.center_on_cursor_monitor();
                    }
                    None
                }
                WM_TIMER => {
                    match wp.0 {
                        TIMER_CARET => self.caret_on = !self.caret_on,
                        TIMER_FLASH => {
                            if self.flash.is_some_and(|(_, t)| t.elapsed() >= FLASH) {
                                self.flash = None;
                                let _ = KillTimer(Some(self.hwnd), TIMER_FLASH);
                            }
                        }
                        _ => return None,
                    }
                    self.redraw();
                    Some(LRESULT(0))
                }
                // × and Alt+F4 hide the window; it stays loaded so the next show is instant.
                WM_CLOSE => {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                    Some(LRESULT(0))
                }
                WM_DESTROY => {
                    PostQuitMessage(0);
                    Some(LRESULT(0))
                }
                hotkey::WM_APP_SHORTCUT => {
                    if GetForegroundWindow() == self.hwnd
                        && let Some(&key) = SHORTCUTS.get(wp.0)
                    {
                        self.shortcut(key);
                    }
                    Some(LRESULT(0))
                }
                WM_KEYDOWN if wp.0 == VK_RETURN.0 as usize && lp.0 & (1 << 30) != 0 => {
                    Some(LRESULT(0))
                }
                WM_KEYDOWN => self.key_down(wp.0 as u16),
                WM_CHAR => {
                    let c = char::from_u32(wp.0 as u32)?;
                    if c < ' ' || (c == '=' && lp.0 & (1 << 30) != 0) {
                        return Some(LRESULT(0));
                    }
                    // WM_CHAR bit 30 distinguishes a held key from a second tap.
                    let repeat = lp.0 & (1 << 30) != 0;
                    if let Some(action) = self.clear.typed(&self.editor, c, repeat) {
                        self.act(action, true);
                    }
                    Some(LRESULT(0))
                }
                WM_MOUSEMOVE => {
                    let (x, y) = self.client_to_logical(lp);
                    if !self.tracking {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: self.hwnd,
                            dwHoverTime: 0,
                        };
                        let _ = TrackMouseEvent(&mut tme);
                        self.tracking = true;
                    }
                    let t = self.target_at(x, y);
                    if t != self.hover {
                        self.hover = t;
                        self.redraw();
                    }
                    Some(LRESULT(0))
                }
                WM_MOUSELEAVE => {
                    self.tracking = false;
                    self.hover = None;
                    self.redraw();
                    Some(LRESULT(0))
                }
                WM_LBUTTONDOWN => {
                    self.clear.before_dot = None;
                    let (x, y) = self.client_to_logical(lp);
                    self.pressed = self.target_at(x, y);
                    if self.pressed.is_some() {
                        SetCapture(self.hwnd);
                    }
                    self.redraw();
                    Some(LRESULT(0))
                }
                WM_LBUTTONUP => {
                    let (x, y) = self.client_to_logical(lp);
                    let _ = ReleaseCapture();
                    let was = self.pressed.take();
                    if was.is_some() && was == self.target_at(x, y) {
                        self.click(was.unwrap());
                    }
                    self.redraw();
                    Some(LRESULT(0))
                }
                WM_MOUSEWHEEL => {
                    let (x, y) =
                        self.screen_to_logical(loword(lp.0 as usize), hiword(lp.0 as usize));
                    if layout::TAPE.contains(x, y) {
                        let notches = hiword(wp.0) as f32 / 120.0;
                        self.scroll_tape(notches * 3.0 * LINE_H);
                    }
                    Some(LRESULT(0))
                }
                _ => None,
            }
        }
    }

    fn key_down(&mut self, vk: u16) -> Option<LRESULT> {
        let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
        let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        let vk = VIRTUAL_KEY(vk);
        if !matches!(vk, VK_DECIMAL | VK_OEM_PERIOD) {
            self.clear.before_dot = None;
        }
        match vk {
            VK_RETURN => self.act(Action::Equals, true),
            VK_BACK => self.act(Action::Backspace, true),
            VK_DELETE if ctrl && shift => {
                self.tape.clear();
                self.save_tape();
                self.tape_scroll = 0.0;
                self.redraw();
            }
            VK_DELETE => self.act(Action::ClearEntry, true),
            VK_ESCAPE => self.act(Action::ClearAll, true),
            VK_F9 => self.act(Action::Negate, true),
            VK_F2 => self.toggle_angle(),
            VK_F1 => unsafe {
                let _ = MessageBoxW(
                    Some(self.hwnd),
                    w!(
                        "Hold numpad 0 briefly, then press\n\nEnter     Copy answer and hide\n9             Paste answer into previous window\n7             Undo clear\n+             Recall last tape total\n−             Backspace\n×             Pin or unpin\n÷             Clear entry\n.              Show or hide (works anywhere)\n\nTap . twice or press Esc to clear.\nEnter repeats the last operation.\nCtrl+Z undoes a clear.\nCtrl+Shift+Del erases saved tape."
                    ),
                    w!("ZeroDot shortcuts"),
                    MB_OK,
                );
            },
            VK_LEFT => self.edit(|e| e.left()),
            VK_RIGHT => self.edit(|e| e.right()),
            VK_HOME => self.edit(|e| e.home()),
            VK_END => self.edit(|e| e.end()),
            _ if ctrl && vk.0 == b'Z' as u16 => self.shortcut(Shortcut::Undo),
            _ if ctrl && vk.0 == b'C' as u16 => {
                self.copy();
            }
            _ if ctrl && vk.0 == b'V' as u16 => self.paste(),
            _ if ctrl && vk.0 == b'Q' as u16 => unsafe {
                let _ = DestroyWindow(self.hwnd);
            },
            _ => return None,
        }
        Some(LRESULT(0))
    }

    fn edit(&mut self, f: impl FnOnce(&mut Editor)) {
        f(&mut self.editor);
        self.caret_on = true;
        self.redraw();
    }

    fn act(&mut self, a: Action, from_keyboard: bool) {
        match a {
            Action::Char(c) => self.editor.insert_char(c),
            Action::Negate => self.editor.negate(),
            Action::ClearEntry => self.clear.clear_entry(&mut self.editor),
            Action::ClearAll => self.clear.clear_all(&mut self.editor),
            Action::Backspace => self.editor.backspace(),
            Action::Equals => {
                match self.editor.commit(&mut self.calc, self.angle) {
                    Ok(lines) => self.print(lines),
                    // The line shows what's wrong; the beep says Enter didn't take.
                    Err(_) => unsafe {
                        let _ = MessageBeep(MB_OK);
                    },
                }
            }
        }
        if from_keyboard {
            if let Some(k) = layout::key_for(a) {
                self.flash = Some((k, Instant::now()));
                unsafe { SetTimer(Some(self.hwnd), TIMER_FLASH, 30, None) };
            }
        }
        self.caret_on = true;
        self.redraw();
    }

    fn print(&mut self, lines: Vec<TapeLine>) {
        if lines.is_empty() {
            return;
        }
        if !self.tape.is_empty() {
            self.tape.push(TapeItem::Gap);
        }
        self.tape.extend(lines.into_iter().map(TapeItem::Line));
        if self.tape.len() > TAPE_MAX {
            let extra = self.tape.len() - TAPE_MAX;
            self.tape.drain(..extra);
        }
        self.tape_scroll = 0.0;
        self.save_tape();
    }

    fn save_tape(&self) {
        if history::save(&self.tape).is_err() {
            unsafe {
                let _ = MessageBeep(MB_OK);
            }
        }
    }

    fn scroll_tape(&mut self, by: f32) {
        let content: f32 = self.tape.iter().map(TapeItem::height).sum();
        let max = (content - (layout::TAPE.h - 20.0)).max(0.0);
        self.tape_scroll = (self.tape_scroll + by).clamp(0.0, max);
        self.redraw();
    }

    fn click(&mut self, t: Target) {
        match t {
            Target::Key(i) => self.act(KEYS[i].action, false),
            Target::Tape(i) => {
                if let Some(TapeItem::Line(TapeLine { reuse: Some(r), .. })) = self.tape.get(i) {
                    let r = r.clone();
                    self.edit(|e| e.insert_number(&r));
                }
            }
            Target::Angle => self.toggle_angle(),
            Target::Pin => {
                self.pinned = !self.pinned;
                unsafe {
                    let after = if self.pinned {
                        HWND_TOPMOST
                    } else {
                        HWND_NOTOPMOST
                    };
                    let _ =
                        SetWindowPos(self.hwnd, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
                }
            }
            Target::Close => unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            },
        }
    }

    fn toggle_angle(&mut self) {
        self.angle = if self.angle == Angle::Deg {
            Angle::Rad
        } else {
            Angle::Deg
        };
        self.redraw();
    }

    fn target_at(&self, x: f32, y: f32) -> Option<Target> {
        if layout::PIN.contains(x, y) {
            return Some(Target::Pin);
        }
        if layout::CLOSE.contains(x, y) {
            return Some(Target::Close);
        }
        if layout::ANGLE.contains(x, y) {
            return Some(Target::Angle);
        }
        if let Some(k) = layout::key_at(x, y) {
            return Some(Target::Key(k));
        }
        // Rows partly scrolled out are clipped to the tape, so only the visible part counts.
        if !layout::TAPE.contains(x, y) {
            return None;
        }
        self.tape_hits
            .iter()
            .find(|(r, _)| r.contains(x, y))
            .map(|&(_, i)| Target::Tape(i))
    }

    fn client_to_logical(&self, lp: LPARAM) -> (f32, f32) {
        (
            loword(lp.0 as usize) as f32 / self.scale,
            hiword(lp.0 as usize) as f32 / self.scale,
        )
    }

    fn screen_to_logical(&self, sx: i32, sy: i32) -> (f32, f32) {
        let mut pt = POINT { x: sx, y: sy };
        unsafe {
            let _ = ScreenToClient(self.hwnd, &mut pt);
        }
        (pt.x as f32 / self.scale, pt.y as f32 / self.scale)
    }

    fn redraw(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn show(&mut self) {
        show(self.hwnd);
    }

    fn apply_frame_theme(&self) {
        unsafe {
            let dark: BOOL = self.theme.dark.into();
            let _ = DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const BOOL as *const c_void,
                std::mem::size_of::<BOOL>() as u32,
            );
            let round = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &round as *const _ as *const c_void,
                std::mem::size_of_val(&round) as u32,
            );
        }
    }

    /// Sizes the window for the current DPI, optionally moving it.
    fn size_window(&self, pos: Option<(i32, i32)>) {
        let w = (layout::W * self.scale).round() as i32;
        let h = (layout::H * self.scale).round() as i32;
        let (x, y, flags) = match pos {
            Some((x, y)) => (x, y, SWP_NOZORDER | SWP_NOACTIVATE),
            None => (0, 0, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE),
        };
        unsafe {
            let _ = SetWindowPos(self.hwnd, None, x, y, w, h, flags | SWP_FRAMECHANGED);
        }
    }

    /// First show: centre on the monitor the mouse is on. Later shows keep the user's spot.
    fn center_on_cursor_monitor(&mut self) {
        self.placed = true;
        unsafe {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(mon, &mut mi).as_bool() {
                return;
            }
            let wa = mi.rcWork;
            let mut wr = RECT::default();
            let _ = GetWindowRect(self.hwnd, &mut wr);
            let (w, h) = (wr.right - wr.left, wr.bottom - wr.top);
            let x = wa.left + (wa.right - wa.left - w) / 2;
            let y = wa.top + (wa.bottom - wa.top - h) / 2;
            let _ = SetWindowPos(
                self.hwnd,
                None,
                x,
                y,
                0,
                0,
                SWP_NOZORDER | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    fn shortcut(&mut self, key: Shortcut) {
        self.clear.before_dot = None;
        match key {
            Shortcut::Back => self.act(Action::Backspace, true),
            Shortcut::ClearEntry => self.act(Action::ClearEntry, true),
            Shortcut::Pin => self.click(Target::Pin),
            Shortcut::Undo => {
                if let Some(old) = self.clear.undo.take() {
                    self.editor = old;
                }
            }
            Shortcut::Recall => {
                if let Some(n) = last_total(&self.tape) {
                    self.editor.insert_number(n);
                }
            }
            Shortcut::Copy | Shortcut::Paste => self.return_answer(key == Shortcut::Paste),
        }
        self.caret_on = true;
        self.redraw();
    }

    fn return_answer(&mut self, paste: bool) {
        let target = RETURN_TO.get();
        if !self.copy() {
            unsafe {
                let _ = MessageBeep(MB_OK);
            }
            return;
        }
        unsafe {
            let sequence = GetClipboardSequenceNumber();
            if GetForegroundWindow() != self.hwnd {
                return;
            }
            // Give the original window focus while we still own the foreground.
            if let Some((hwnd, thread, pid)) = target
                && destination(hwnd) == Some((hwnd, thread, pid))
            {
                let _ = SetForegroundWindow(hwnd);
            }
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            if !paste {
                return;
            }
            // Never paste into a fallback window or with another modifier held.
            let sent = target.is_some_and(|(hwnd, thread, pid)| {
                if destination(hwnd) != Some((hwnd, thread, pid)) {
                    return false;
                }
                ![VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
                    .iter()
                    .any(|vk| GetAsyncKeyState(vk.0 as i32) < 0)
                    && sequence == GetClipboardSequenceNumber()
                    && GetClipboardOwner().ok() == Some(self.hwnd)
                    && GetForegroundWindow() == hwnd
                    && hotkey::paste_answer()
            });
            if !sent {
                let _ = MessageBeep(MB_OK);
            }
        }
    }

    fn copy(&mut self) -> bool {
        let Some(text) = self.editor.answer_plain(&mut self.calc, self.angle) else {
            return false;
        };
        let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
        unsafe {
            let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2) else {
                return false;
            };
            let dst = GlobalLock(mem) as *mut u16;
            if dst.is_null() {
                let _ = GlobalFree(Some(mem));
                return false;
            }
            std::ptr::copy_nonoverlapping(units.as_ptr(), dst, units.len());
            let _ = GlobalUnlock(mem);
            let mut copied = false;
            if OpenClipboard(Some(self.hwnd)).is_ok() {
                copied = EmptyClipboard().is_ok()
                    && SetClipboardData(CF_UNICODETEXT, Some(HANDLE(mem.0))).is_ok();
                let _ = CloseClipboard();
            }
            if !copied {
                let _ = GlobalFree(Some(mem));
            }
            copied
        }
    }

    fn paste(&mut self) {
        let mut text = String::new();
        unsafe {
            if OpenClipboard(Some(self.hwnd)).is_err() {
                return;
            }
            if let Ok(h) = GetClipboardData(CF_UNICODETEXT) {
                let mem = HGLOBAL(h.0);
                let src = GlobalLock(mem) as *const u16;
                if !src.is_null() {
                    // Bounded read: the editor refuses anything over 200 chars anyway.
                    let cap = GlobalSize(mem) / 2;
                    let mut n = 0;
                    while n < cap.min(4096) && *src.add(n) != 0 {
                        n += 1;
                    }
                    text = String::from_utf16_lossy(std::slice::from_raw_parts(src, n));
                    let _ = GlobalUnlock(mem);
                }
            }
            let _ = CloseClipboard();
        }
        // Clipboard text the calculator can't read is refused with a beep.
        if self.editor.paste(&text) {
            self.caret_on = true;
            self.redraw();
        } else {
            unsafe {
                let _ = MessageBeep(MB_OK);
            }
        }
    }

    // ------------------------------------------------------------------ painting

    /// Draws one frame. The frame is always ended, even when a step fails, so one bad
    /// frame can't leave the render target stuck mid-draw for every frame after it.
    fn paint(&mut self) -> Result<()> {
        let th = self.theme;
        self.gfx.begin(self.hwnd, th.win)?;
        let drawn = self.paint_contents(&th);
        let ended = self.gfx.end();
        if !self.gfx.has_target() {
            // The device was lost and the target dropped: draw again on a new one.
            self.redraw();
        }
        drawn.and(ended)
    }

    fn paint_contents(&mut self, th: &Theme) -> Result<()> {
        self.paint_title(th)?;
        self.paint_tape(th)?;
        self.paint_display(th)?;
        self.paint_keys(th)?;
        let hints = Rect::new(
            layout::PAD + 2.0,
            layout::HINTS_Y,
            layout::W - 2.0 * layout::PAD - 4.0,
            16.0,
        );
        self.gfx.text(
            "Enter  =     Esc or ..  C     F1  shortcuts",
            Font::Hint,
            hints,
            Align::Left,
            th.hint,
        )?;
        self.gfx
            .text("0 + .  hides", Font::Hint, hints, Align::Right, th.hint)
    }

    fn hover_fill(&self, t: Target, base: u32, toward: u32) -> u32 {
        if self.pressed == Some(t) && self.hover == Some(t) {
            mix(base, toward, 0.16)
        } else if self.hover == Some(t) && self.pressed.is_none() {
            mix(base, toward, 0.08)
        } else {
            base
        }
    }

    fn paint_title(&mut self, th: &Theme) -> Result<()> {
        let g = &mut self.gfx;
        g.text(
            "Calculator",
            Font::Title,
            Rect::new(layout::PAD + 2.0, 0.0, 200.0, layout::TITLE_H),
            Align::Left,
            th.ink2,
        )?;
        for (t, r) in [(Target::Pin, layout::PIN), (Target::Close, layout::CLOSE)] {
            let bg = self.hover_fill(t, th.win, th.ink);
            let g = &mut self.gfx;
            if bg != th.win {
                g.fill(r, 4.0, bg);
            }
            let (ix, iy) = (r.x + (r.w - 14.0) / 2.0, r.y + (r.h - 14.0) / 2.0);
            match t {
                Target::Pin => {
                    let ink = if self.pinned { th.ink } else { th.ink2 };
                    let w = if self.pinned { 2.2 } else { 1.6 };
                    let head = [
                        (9.0, 3.5),
                        (15.0, 3.5),
                        (14.0, 9.5),
                        (17.5, 13.0),
                        (6.5, 13.0),
                        (10.0, 9.5),
                    ];
                    g.icon(&head, true, ix, iy, 14.0, w, ink)?;
                    g.icon(&[(12.0, 13.0), (12.0, 20.5)], false, ix, iy, 14.0, w, ink)?;
                }
                _ => {
                    g.icon(
                        &[(6.5, 6.5), (17.5, 17.5)],
                        false,
                        ix,
                        iy,
                        14.0,
                        1.6,
                        th.ink2,
                    )?;
                    g.icon(
                        &[(17.5, 6.5), (6.5, 17.5)],
                        false,
                        ix,
                        iy,
                        14.0,
                        1.6,
                        th.ink2,
                    )?;
                }
            }
        }
        Ok(())
    }

    fn paint_tape(&mut self, th: &Theme) -> Result<()> {
        let r = layout::TAPE;
        self.gfx.fill(r, 5.0, th.tape);
        if let Some(s) = th.stroke {
            self.gfx.outline(r, 5.0, s);
        }
        self.clipped(r, |app| app.paint_tape_lines(th))
    }

    /// Runs `f` with drawing clipped to `r`, and always removes the clip, even when `f` fails.
    fn clipped(&mut self, r: Rect, f: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        self.gfx.clip(r);
        let drawn = f(self);
        self.gfx.unclip();
        drawn
    }

    fn paint_tape_lines(&mut self, th: &Theme) -> Result<()> {
        let r = layout::TAPE;
        // Tear line along the top: the strip continues upward.
        let mut x = r.x + 2.0;
        while x < r.right() {
            self.gfx
                .fill(Rect::new(x, r.y, 3.5, 1.5), 0.0, th.tape_line);
            x += 7.0;
        }
        self.tape_hits.clear();
        let num_right = r.right() - 38.0;
        let mut bottom = r.bottom() - 10.0 + self.tape_scroll;
        for i in (0..self.tape.len()).rev() {
            let h = self.tape[i].height();
            let top = bottom - h;
            bottom = top;
            if top > r.bottom() {
                continue;
            }
            if top + h < r.y {
                break;
            }
            let TapeItem::Line(line) = &self.tape[i] else {
                continue;
            };
            let mut y = top + tall_extra(line);
            if line.sym == TapeSym::Total {
                self.gfx
                    .fill(Rect::new(num_right - 104.0, y, 104.0, 1.0), 0.0, th.ink3);
                y += 3.0;
            }
            let row = Rect::new(r.x + 4.0, y, r.w - 8.0, LINE_H);
            if line.reuse.is_some() {
                if self.hover == Some(Target::Tape(i)) {
                    self.gfx.fill(row, 3.0, mix(th.tape, th.ink, 0.06));
                }
                self.tape_hits.push((row, i));
            }
            let (font, ink) = match (line.sym, line.negative) {
                (_, true) => (
                    if line.sym == TapeSym::Total {
                        Font::TapeBold
                    } else {
                        Font::Tape
                    },
                    th.red,
                ),
                (TapeSym::Total, _) => (Font::TapeBold, th.ink),
                _ => (Font::Tape, th.ink2),
            };
            let text_rect = Rect::new(r.x + 12.0, y, num_right - r.x - 12.0, LINE_H);
            let bold = font == Font::TapeBold;
            let lay = self.gfx.math_layout(&line.text, TAPE_PX, bold)?;
            let baseline = self.gfx.baseline_in(text_rect, TAPE_PX, bold)?;
            self.gfx
                .draw_math(&lay, text_rect.right() - lay.width, baseline, ink)?;
            let sym = match line.sym {
                TapeSym::Plus => "+",
                TapeSym::Minus => "−",
                TapeSym::Total => "=",
                TapeSym::None => "",
            };
            let sym_ink = if line.negative { th.red } else { th.ink3 };
            self.gfx.text(
                sym,
                Font::Tape,
                Rect::new(r.right() - 30.0, y, 16.0, LINE_H),
                Align::Center,
                sym_ink,
            )?;
            if let Some(n) = line.count {
                self.gfx.text(
                    &format!("{n:03}"),
                    Font::Count,
                    Rect::new(r.x + 14.0, y, 60.0, LINE_H),
                    Align::Left,
                    th.ink3,
                )?;
            }
        }
        Ok(())
    }

    fn paint_display(&mut self, th: &Theme) -> Result<()> {
        // Angle unit badge.
        let a = layout::ANGLE;
        let bg = self.hover_fill(Target::Angle, th.win, th.ink);
        if bg != th.win {
            self.gfx.fill(a, 3.0, bg);
        }
        self.gfx.outline(a, 3.0, th.tape_line);
        let label = if self.angle == Angle::Deg {
            "DEG"
        } else {
            "RAD"
        };
        self.gfx
            .text(label, Font::Angle, a, Align::Center, th.ink2)?;

        // The answer, evaluated once. Readable size wins over digits: at 52 to 40 px show as
        // many digits as fit (16 down to 12), then shrink to 28 px, then drop digits.
        self.editor.set_today(local_today());
        let view = self.editor.view(&mut self.calc, self.angle, 16);
        // A date span's breakdown sits above the answer, which then takes the rest of the room.
        let (area, max_px) = match &view.detail {
            Some(d) => {
                let r = layout::RESULT;
                let band = Rect::new(r.x, r.y - 1.0, r.w, 18.0);
                self.gfx.text(
                    d,
                    Font::Math(EXPR_PX as u32 * 10, false),
                    band,
                    Align::Right,
                    th.ink2,
                )?;
                (Rect::new(r.x, r.y + 15.0, r.w, r.h - 15.0), 44)
            }
            None => (layout::RESULT, 52),
        };
        // The unit, smaller and grey, follows the number on its baseline.
        let unit = view.unit.as_deref().map(MathLine::plain);
        let unit_lay = match &unit {
            Some(u) => Some(self.gfx.math_layout(u, UNIT_PX, false)?),
            None => None,
        };
        let room = area.w - unit_lay.as_ref().map_or(0.0, |l| l.width + UNIT_GAP);
        let mut tries: Vec<(u32, usize)> = Vec::new();
        for px in [52u32, 48, 44, 40].into_iter().filter(|&px| px <= max_px) {
            tries.extend((12..=16).rev().map(|sig| (px, sig)));
        }
        tries.extend([36u32, 32, 28].map(|px| (px, 12)));
        tries.extend((6..12).rev().map(|sig| (28, sig)));
        let mut shown = (view.result.clone(), 28);
        for (px, sig) in tries {
            let s = self.editor.result_at(&mut self.calc, sig);
            if self.gfx.measure(&s, Font::Result(px))? <= room {
                shown = (s, px);
                break;
            }
        }
        match view.message {
            Some(msg) => self
                .gfx
                .text(msg, Font::Result(32), area, Align::Right, th.red)?,
            None => {
                let ink = if view.preview { th.ink2 } else { th.ink };
                let px = shown.1 as f32;
                let number = self.gfx.math_layout(&MathLine::plain(&shown.0), px, true)?;
                let baseline = self.gfx.baseline_in(area, px, true)?;
                let x = area.x + room - number.width;
                self.gfx.draw_math(&number, x, baseline, ink)?;
                if let Some(l) = &unit_lay {
                    self.gfx
                        .draw_math(l, area.x + room + UNIT_GAP, baseline, th.ink2)?;
                }
            }
        }

        // The expression line, right-aligned, with grey ghost parens and the caret.
        let left = a.right() + 8.0;
        let line = Rect::new(
            left,
            layout::EXPR.y,
            layout::EXPR.right() - left,
            layout::EXPR.h,
        );
        // Raised powers and root bars reach a little above the line.
        let above = line.y - layout::TAPE.bottom() - 1.0;
        let clip = Rect::new(line.x, line.y - above, line.w, line.h + above);
        self.clipped(clip, |app| app.paint_expression(th, &view, line))
    }

    fn paint_expression(&mut self, th: &Theme, view: &EditorView, line: Rect) -> Result<()> {
        let lay = self.gfx.math_layout(&view.expression, EXPR_PX, false)?;
        let ghost_lay = self.gfx.math_layout(&view.ghost, EXPR_PX, false)?;
        let baseline = self.gfx.baseline_in(line, EXPR_PX, false)?;
        // Right-aligned; a line too long to fit slides right so the caret stays in view.
        // 2 px inside the right edge so a caret at the end isn't clipped away.
        let mut x0 = line.right() - 2.0 - lay.width - ghost_lay.width;
        if let Some(c) = view.caret {
            x0 = x0.max(line.x + 2.0 - lay.xs[c]);
        }
        let expr_ink = if view.caret.is_some() {
            th.ink
        } else {
            th.ink2
        };
        self.gfx.draw_math(&lay, x0, baseline, expr_ink)?;
        if !view.ghost.is_empty() {
            self.gfx
                .draw_math(&ghost_lay, x0 + lay.width, baseline, th.ink3)?;
        }
        if let Some(span) = &view.error_at {
            let xs = lay.xs[span.start];
            let xe = lay.xs[span.end];
            self.gfx.line(
                x0 + xs,
                line.bottom() - 0.5,
                x0 + xe.max(xs + 4.0),
                line.bottom() - 0.5,
                1.5,
                th.red,
            );
        }
        if let (Some(c), true) = (view.caret, self.active && self.caret_on) {
            let r = lay.caret(c, view.caret_level, x0, baseline);
            self.gfx.fill(r, 0.0, th.ink);
        }
        Ok(())
    }

    fn paint_keys(&mut self, th: &Theme) -> Result<()> {
        let flashing = self
            .flash
            .filter(|(_, t)| t.elapsed() < FLASH)
            .map(|(k, _)| k);
        for (i, k) in KEYS.iter().enumerate() {
            let (base, label_ink) = match k.kind {
                KeyKind::Fn => (th.func, th.func_text),
                KeyKind::Op => (th.op, th.ink),
                KeyKind::Digit => (th.key, th.ink),
                KeyKind::Eq => (th.eq, th.eq_text),
            };
            let toward = if k.kind == KeyKind::Eq {
                th.win
            } else {
                th.ink
            };
            let mut bg = self.hover_fill(Target::Key(i), base, toward);
            if flashing == Some(i) {
                bg = mix(base, toward, 0.16);
            }
            self.gfx.fill(k.rect, 5.0, bg);
            if let (Some(s), false) = (th.stroke, k.kind == KeyKind::Eq) {
                self.gfx.outline(k.rect, 5.0, s);
            }
            if k.action == Action::Backspace {
                let (ix, iy) = (
                    k.rect.x + (k.rect.w - 20.0) / 2.0,
                    k.rect.y + (k.rect.h - 20.0) / 2.0,
                );
                let tag = [
                    (8.0, 5.0),
                    (21.0, 5.0),
                    (21.0, 19.0),
                    (8.0, 19.0),
                    (2.0, 12.0),
                ];
                self.gfx.icon(&tag, true, ix, iy, 20.0, 1.5, label_ink)?;
                self.gfx.icon(
                    &[(11.0, 9.0), (17.0, 15.0)],
                    false,
                    ix,
                    iy,
                    20.0,
                    1.5,
                    label_ink,
                )?;
                self.gfx.icon(
                    &[(17.0, 9.0), (11.0, 15.0)],
                    false,
                    ix,
                    iy,
                    20.0,
                    1.5,
                    label_ink,
                )?;
                continue;
            }
            let font = match k.kind {
                KeyKind::Fn => Font::FnKey,
                KeyKind::Digit => Font::Digit,
                _ if k.label == "C" => Font::Digit,
                _ => Font::Op,
            };
            self.gfx
                .text(k.label, font, k.rect, Align::Center, label_ink)?;
        }
        Ok(())
    }
}

/// Today's date on this PC's clock, for "today" and dates written without a year.
fn local_today() -> Date {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    Date {
        year: t.wYear as i32,
        month: t.wMonth as u8,
        day: t.wDay as u8,
    }
}

#[derive(Default)]
struct ClearHistory {
    before_dot: Option<Editor>,
    undo: Option<Editor>,
}

impl ClearHistory {
    fn typed(&mut self, editor: &Editor, c: char, repeat: bool) -> Option<Action> {
        if c == '.' {
            if repeat {
                return None;
            }
            if self.before_dot.is_some() {
                return Some(Action::ClearAll);
            }
            self.before_dot = Some(editor.clone());
        } else {
            self.before_dot = None;
        }
        Some(if c == '=' {
            Action::Equals
        } else {
            Action::Char(c)
        })
    }

    fn clear_all(&mut self, editor: &mut Editor) {
        let old = self.before_dot.take().unwrap_or_else(|| editor.clone());
        if old.is_committed() || !old.text().is_empty() {
            self.undo = Some(old);
        }
        editor.clear_all();
    }

    fn clear_entry(&mut self, editor: &mut Editor) {
        if editor.is_committed() || !editor.text().is_empty() {
            self.undo = Some(editor.clone());
        }
        editor.clear_entry();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_tap_undo_restores_committed_answer_and_repeat() {
        let mut e = Editor::new();
        let mut calc = Calc::new();
        let mut h = ClearHistory::default();
        for c in "5*2".chars() {
            e.insert_char(c);
        }
        e.commit(&mut calc, Angle::Deg).unwrap();
        assert_eq!(h.typed(&e, '.', false), Some(Action::Char('.')));
        e.insert_char('.');
        assert_eq!(h.typed(&e, '.', true), None);
        assert_eq!(h.typed(&e, '.', false), Some(Action::ClearAll));
        h.clear_all(&mut e);
        assert!(e.text().is_empty());
        assert_eq!(h.typed(&e, '.', true), None);
        let mut old = h.undo.take().unwrap();
        old.commit(&mut calc, Angle::Deg).unwrap();
        assert_eq!(
            old.answer_plain(&mut calc, Angle::Deg).as_deref(),
            Some("20")
        );
    }

    #[test]
    fn single_decimal_and_clear_entry() {
        let mut e = Editor::new();
        let mut h = ClearHistory::default();
        for c in "1.5+2.3".chars() {
            assert_eq!(h.typed(&e, c, false), Some(Action::Char(c)));
            e.insert_char(c);
        }
        h.clear_entry(&mut e);
        assert_eq!(e.text(), "1.5+");
        assert_eq!(h.undo.unwrap().text(), "1.5+2.3");
    }
}
