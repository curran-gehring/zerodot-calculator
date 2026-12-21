//! The system-wide show/hide hotkey (hold 0, press .): a low-level keyboard hook that feeds
//! each key event to [`Chord`] and does what it says.
//!
//! The hook runs on its own thread with its own message loop. Windows silently removes a
//! low-level hook that answers too slowly, so it must never wait on the window's thread
//! (a long calculation or a paint): the chord types F24, the window's own hotkey, or posts
//! the window a message when that hotkey couldn't be registered.

use std::cell::{Cell, RefCell};

use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;
use zerodot::hotkey::{Chord, Pad, Press, Role, Verdict};

/// Posted to the window when the chord is pressed and F24 isn't its hotkey.
pub const WM_APP_TOGGLE: u32 = WM_APP + 2;

/// A key event as the hook saw it, enough to type it again.
#[derive(Clone, Copy)]
struct Raw {
    vk: u16,
    scan: u16,
    extended: bool,
    up: bool,
}

thread_local! {
    static CHORD: RefCell<Chord<Raw>> = RefCell::new(Chord::new());
    /// The window to post WM_APP_TOGGLE to.
    static TARGET: Cell<isize> = const { Cell::new(0) };
    /// The window registered F24 as its hotkey: the chord types F24.
    static VIA_F24: Cell<bool> = const { Cell::new(false) };
}

/// Starts the hook thread for `hwnd`. Returns once the hook is installed (or failed to be).
pub fn start(hwnd: HWND, via_f24: bool) -> Result<()> {
    let target = hwnd.0 as isize;
    let (ready, installed) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("hotkey".into())
        .spawn(move || unsafe {
            TARGET.set(target);
            VIA_F24.set(via_f24);
            let hook = GetModuleHandleW(None).and_then(|module| {
                SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), Some(module.into()), 0)
            });
            let ok = hook.is_ok();
            let _ = ready.send(hook.map(|_| ()));
            if ok {
                // The hook is called from this loop; nothing is ever posted here.
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        })
        .map_err(|_| windows::core::Error::from_thread())?;
    installed
        .recv()
        .unwrap_or_else(|_| Err(windows::core::Error::from_thread()))
}

fn pad(extended: bool) -> Pad {
    // The dedicated Insert/Delete keys are "extended"; the numpad's (NumLock off) are not.
    if extended {
        Pad::Dedicated
    } else {
        Pad::Numpad
    }
}

unsafe extern "system" fn hook_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if code != HC_ACTION as i32 {
            return CallNextHookEx(None, code, wp, lp);
        }
        let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        // Typed by software (our own replays among them): leave it alone.
        if k.flags.contains(LLKHF_INJECTED) {
            return CallNextHookEx(None, code, wp, lp);
        }
        let extended = k.flags.contains(LLKHF_EXTENDED);
        let up = k.flags.contains(LLKHF_UP);
        let role = match VIRTUAL_KEY(k.vkCode as u16) {
            VK_NUMPAD0 => Role::Lead(Pad::Numpad),
            VK_DECIMAL => Role::Trigger(Pad::Numpad),
            VK_INSERT => Role::Lead(pad(extended)),
            VK_DELETE => Role::Trigger(pad(extended)),
            _ => Role::Other,
        };
        let modifiers = [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
            .iter()
            .any(|m| GetAsyncKeyState(i32::from(m.0)) < 0);
        let press = Press {
            role,
            down: !up,
            modifiers,
            raw: Raw {
                vk: k.vkCode as u16,
                scan: k.scanCode as u16,
                extended,
                up,
            },
        };
        match CHORD.with_borrow_mut(|chord| chord.press(press)) {
            Verdict::Pass => CallNextHookEx(None, code, wp, lp),
            Verdict::Swallow => LRESULT(1),
            Verdict::Toggle => {
                if VIA_F24.get() {
                    let f24 = |up| Raw {
                        vk: VK_F24.0,
                        scan: 0,
                        extended: false,
                        up,
                    };
                    type_again(&[f24(false), f24(true)]);
                } else {
                    let hwnd = HWND(TARGET.get() as *mut _);
                    let _ = PostMessageW(Some(hwnd), WM_APP_TOGGLE, WPARAM(0), LPARAM(0));
                }
                LRESULT(1)
            }
            Verdict::Replay(keys) => {
                type_again(&keys);
                LRESULT(1)
            }
        }
    }
}

/// Types `keys` as if pressed now; they come back to the hook marked injected and pass.
fn type_again(keys: &[Raw]) {
    let inputs: Vec<INPUT> = keys
        .iter()
        .map(|k| {
            let mut flags = KEYBD_EVENT_FLAGS(0);
            if k.extended {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            if k.up {
                flags |= KEYEVENTF_KEYUP;
            }
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(k.vk),
                        wScan: k.scan,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            }
        })
        .collect();
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}
