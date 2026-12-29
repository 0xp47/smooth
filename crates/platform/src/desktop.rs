//! Intercepting right-clicks on the Windows desktop so Smooth can show its own glass menu,
//! without injecting into Explorer. Hold Shift while right-clicking to open Windows' own menu.
use crate::Post;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{AccessibleObjectFromPoint, IAccessible, ROLE_SYSTEM_LISTITEM};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub static ENABLED: AtomicBool = AtomicBool::new(false);
/// When true, double-clicking a folder or Recycle Bin on the desktop opens it in Smooth Files instead of Windows Explorer.
pub static INTERCEPT_OPEN: AtomicBool = AtomicBool::new(false);
static PASS_ONE: AtomicBool = AtomicBool::new(false);
static THREAD: AtomicU32 = AtomicU32::new(0);

const OURS: usize = 0x534d_444b;

#[derive(Clone, Debug)]
pub enum DesktopEvent {
    Menu(i32, i32, Option<String>),
    Open(crate::fs::DesktopTarget),
}

type MenuPost = Post<DesktopEvent>;

#[derive(Default)]
struct HookState {
    swallow: Option<(POINT, Option<String>)>,
    last_left: Option<(POINT, u32, String)>,
    swallow_left: bool,
    post: Option<MenuPost>,
}

thread_local! {
    static STATE: RefCell<HookState> = const { RefCell::new(HookState { swallow: None, last_left: None, swallow_left: false, post: None }) };
}

/// Whether the window ancestry at a click point is the Windows desktop (`FolderView` inside `Progman`/`WorkerW`).
fn is_desktop_chain(class: &str, parent: &str, grand: &str) -> bool {
    let shell_parent = |s: &str| s == "Progman" || s == "WorkerW";
    (class == "SysListView32" && parent == "SHELLDLL_DefView" && shell_parent(grand)) || (class == "SHELLDLL_DefView" && shell_parent(parent)) || shell_parent(class)
}

unsafe fn class_of(h: HWND) -> String {
    if h.0.is_null() {
        return String::new();
    }
    let mut buf = [0u16; 64];
    let n = GetClassNameW(h, &mut buf) as usize;
    String::from_utf16_lossy(&buf[..n])
}

unsafe fn on_desktop(pt: POINT) -> bool {
    let h = WindowFromPoint(pt);
    if h.0.is_null() {
        return false;
    }
    let p = GetParent(h).unwrap_or_default();
    let g = if p.0.is_null() { HWND::default() } else { GetParent(p).unwrap_or_default() };
    if is_desktop_chain(&class_of(h), &class_of(p), &class_of(g)) {
        return true;
    }
    let root = GetAncestor(h, GA_ROOT);
    let rc = class_of(root);
    rc == "Progman" || (rc == "WorkerW" && FindWindowExW(Some(root), None, windows::core::w!("SHELLDLL_DefView"), None).is_ok())
}

/// Returns the display name of the desktop icon (file, folder, shortcut, Recycle Bin) under `pt`,
/// or `None` when `pt` lies on empty desktop background.
unsafe fn desktop_icon_name(pt: POINT) -> Option<String> {
    let mut acc: Option<IAccessible> = None;
    let mut child = VARIANT::default();
    if AccessibleObjectFromPoint(pt, &mut acc, &mut child).is_err() {
        return None;
    }
    let a = acc?;
    let child_id = i32::try_from(&child).unwrap_or(0);
    let is_item = child_id > 0 || a.get_accRole(&child).ok().and_then(|r| i32::try_from(&r).ok()) == Some(ROLE_SYSTEM_LISTITEM as i32);
    if !is_item {
        return None;
    }
    let name = a.get_accName(&child).ok()?.to_string();
    let trimmed = name.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let m = &*(l.0 as *const MSLLHOOKSTRUCT);
            let injected = (m.flags & LLMHF_INJECTED) != 0 || m.dwExtraInfo == OURS;
            if !injected {
                match w.0 as u32 {
                    WM_LBUTTONDOWN if INTERCEPT_OPEN.load(Relaxed) => {
                        let shift = GetAsyncKeyState(VK_SHIFT.0 as i32) < 0;
                        let ctrl = GetAsyncKeyState(VK_CONTROL.0 as i32) < 0;
                        let alt = GetAsyncKeyState(VK_MENU.0 as i32) < 0;
                        if !shift && !ctrl && !alt && on_desktop(m.pt) {
                            if let Some(name) = desktop_icon_name(m.pt) {
                                let openable = crate::fs::resolve_desktop_item(&name)
                                    .filter(|t| matches!(t, crate::fs::DesktopTarget::RecycleBin | crate::fs::DesktopTarget::ThisPc | crate::fs::DesktopTarget::Item { is_dir: true, .. }));
                                if let Some(target) = openable {
                                    let dbl_ms = GetDoubleClickTime().max(200);
                                    let max_dx = (GetSystemMetrics(SM_CXDOUBLECLK) / 2).max(6);
                                    let max_dy = (GetSystemMetrics(SM_CYDOUBLECLK) / 2).max(6);
                                    let is_dbl = STATE.with_borrow_mut(|s| {
                                        let matched = s.last_left.as_ref().is_some_and(|(pt, t, prev)| {
                                            prev.eq_ignore_ascii_case(&name) && m.time.wrapping_sub(*t) <= dbl_ms && (m.pt.x - pt.x).abs() <= max_dx && (m.pt.y - pt.y).abs() <= max_dy
                                        });
                                        if matched {
                                            s.last_left = None;
                                            s.swallow_left = true;
                                            true
                                        } else {
                                            s.last_left = Some((m.pt, m.time, name));
                                            false
                                        }
                                    });
                                    if is_dbl {
                                        STATE.with_borrow(|s| {
                                            if let Some(p) = &s.post {
                                                p(DesktopEvent::Open(target));
                                            }
                                        });
                                        return LRESULT(1);
                                    }
                                } else {
                                    STATE.with_borrow_mut(|s| s.last_left = None);
                                }
                            } else {
                                STATE.with_borrow_mut(|s| s.last_left = None);
                            }
                        } else {
                            STATE.with_borrow_mut(|s| s.last_left = None);
                        }
                    }
                    WM_LBUTTONUP => {
                        let eat = STATE.with_borrow_mut(|s| std::mem::take(&mut s.swallow_left));
                        if eat {
                            return LRESULT(1);
                        }
                    }
                    WM_RBUTTONDOWN if ENABLED.load(Relaxed) => {
                        let shift = GetAsyncKeyState(VK_SHIFT.0 as i32) < 0;
                        if !shift && !PASS_ONE.swap(false, Relaxed) && on_desktop(m.pt) {
                            let icon = desktop_icon_name(m.pt);
                            STATE.with_borrow_mut(|s| s.swallow = Some((m.pt, icon)));
                            return LRESULT(1);
                        }
                    }
                    WM_RBUTTONUP => {
                        // Always clear `swallow` even if `ENABLED` flipped false mid-click.
                        let down = STATE.with_borrow_mut(|s| s.swallow.take());
                        if let Some((start, icon)) = down {
                            let dx = (m.pt.x - start.x).abs();
                            let dy = (m.pt.y - start.y).abs();
                            let drag_x = GetSystemMetrics(SM_CXDRAG).max(6);
                            let drag_y = GetSystemMetrics(SM_CYDRAG).max(6);
                            if ENABLED.load(Relaxed) && dx <= drag_x && dy <= drag_y && on_desktop(m.pt) {
                                STATE.with_borrow(|s| {
                                    if let Some(p) = &s.post {
                                        p(DesktopEvent::Menu(m.pt.x, m.pt.y, icon));
                                    }
                                });
                            }
                            return LRESULT(1);
                        }
                    }
                    _ => {}
                }
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}

/// Install the desktop hook on a high-priority STA thread of its own.
pub fn start(post: Post<DesktopEvent>) {
    if THREAD.load(Relaxed) != 0 {
        return;
    }
    let (tx, rx) = std::sync::mpsc::sync_channel(0);
    crate::util::sta_thread("desktop-menu", move || unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
        THREAD.store(GetCurrentThreadId(), Relaxed);
        STATE.with_borrow_mut(|s| {
            s.swallow = None;
            s.last_left = None;
            s.swallow_left = false;
            s.post = Some(post);
        });
        let Ok(h) = SetWindowsHookExW(WH_MOUSE_LL, Some(hook), None, 0) else {
            THREAD.store(0, Relaxed);
            let _ = tx.send(());
            return;
        };
        let _ = tx.send(());
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
        let _ = UnhookWindowsHookEx(h);
        STATE.with_borrow_mut(|s| {
            s.swallow = None;
            s.last_left = None;
            s.swallow_left = false;
            s.post = None;
        });
        THREAD.store(0, Relaxed);
    });
    let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
}

pub fn stop() {
    let t = THREAD.load(Relaxed);
    if t != 0 {
        unsafe {
            let _ = PostThreadMessageW(t, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        for _ in 0..50 {
            if THREAD.load(Relaxed) == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
}

/// Replay a real right-click at `(x, y)` so Explorer opens the native Windows desktop menu.
pub fn replay_right_click(x: i32, y: i32) {
    PASS_ONE.store(true, Relaxed);
    crate::util::thread("desktop-native", move || unsafe {
        std::thread::sleep(std::time::Duration::from_millis(80));
        let _ = SetCursorPos(x, y);
        let mk = |flags| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flags, dwExtraInfo: OURS, ..Default::default() } } };
        SendInput(&[mk(MOUSEEVENTF_RIGHTDOWN), mk(MOUSEEVENTF_RIGHTUP)], size_of::<INPUT>() as i32);
        PASS_ONE.store(false, Relaxed);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_only_the_desktop_window_chain() {
        assert!(is_desktop_chain("SysListView32", "SHELLDLL_DefView", "Progman"));
        assert!(is_desktop_chain("SysListView32", "SHELLDLL_DefView", "WorkerW"));
        assert!(is_desktop_chain("SHELLDLL_DefView", "WorkerW", ""));
        assert!(is_desktop_chain("Progman", "", ""));
        assert!(!is_desktop_chain("SysListView32", "DirectUIHWND", "CabinetWClass"));
        assert!(!is_desktop_chain("Chrome_RenderWidgetHostHWND", "Chrome_WidgetWin_1", ""));
    }
}
