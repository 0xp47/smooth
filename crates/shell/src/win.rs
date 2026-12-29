//! Windows and their messages. A window procedure only writes down what happened; the program
//! reads it later, so nothing is ever called back in the middle of something else.
use smooth_platform::util::{hwnd, id};
use std::cell::{Cell, RefCell};
use std::collections::{HashSet, VecDeque};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::*;
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::System::SystemServices::{GUID_ACTIVE_POWERSCHEME, GUID_CONSOLE_DISPLAY_STATE};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::Ime::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::{GetCurrentInputMessageSource, IMDT_TOUCHPAD, INPUT_MESSAGE_SOURCE};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ime {
    /// Text being composed inline, with the caret offset in characters.
    Preedit(String, usize),
    /// Final composed text to insert into the active field.
    Commit(String),
    /// The input method finished or cancelled composition.
    End,
}

/// What happened, in the order it happened. The first number is the window, points are desktop pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum Ev {
    Move(isize, i32, i32),
    Leave(isize),
    Press(isize, Button, i32, i32),
    Release(isize, Button, i32, i32),
    /// The mouse was taken away in the middle of a drag.
    Lost,
    Wheel(isize, Wheel, i32, i32),
    Key(u16),
    Char(char),
    Ime(Ime),
    Active(isize, bool),
    /// The shell hook: code and window.
    Shell(u32, isize),
    Clipboard,
    Settings(u32),
    Display,
    /// Woke up from sleep.
    Resumed,
    /// The screen went on or off, or the session was locked or unlocked.
    Visible(bool),
    Power,
    /// Another power plan is in use.
    Plan,
    Explorer,
    /// Explorer reported that appbar positions changed (`ABN_POSCHANGED`).
    Strip,
    /// Explorer reported a fullscreen state change (`ABN_FULLSCREENAPP`).
    Look,
    /// The session ends; keep what must be kept.
    Ending,
    /// Another instance was started with this request.
    Call(Call),
    /// Files or text dragged over a window; `None` when it leaves.
    Drag(isize, Option<(i32, i32)>),
    Drop(isize, Vec<String>, Option<String>),
    /// A screen reader or another tool wants something from the place with this number.
    Ask(isize, usize, crate::uia::Ask),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    Show = 1,
    Quit = 2,
    Files = 3,
}

/// A turn of the wheel, or two fingers on a touchpad.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wheel {
    pub delta: i32,
    /// Not in whole notches.
    pub fine: bool,
}
impl Wheel {
    fn new(delta: i32) -> Self {
        // Some touchpads pass for a mouse, but those do not keep to whole notches.
        let mut from = INPUT_MESSAGE_SOURCE::default();
        let touchpad = unsafe { GetCurrentInputMessageSource(&mut from).is_ok() } && from.deviceType == IMDT_TOUCHPAD;
        Self { delta, fine: touchpad || delta % WHEEL_DELTA as i32 != 0 }
    }
    /// How far to scroll a list `h` high. `lines` for each notch, as set in Windows; there `u32::MAX` means a whole page.
    pub fn distance(self, lines: u32, h: f32) -> f32 {
        -(self.delta as f32) / WHEEL_DELTA as f32 * (lines as f32 * LINE).min(h)
    }
}
/// With the three lines Windows starts with, a notch moves about two rows.
const LINE: f32 = 92.0 / 3.0;
pub fn wheel_lines() -> u32 {
    LINES.get().unwrap_or_else(|| {
        let mut n = 3u32;
        unsafe {
            let _ = SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, Some(&mut n as *mut _ as _), Default::default());
        }
        LINES.set(Some(n));
        n
    })
}

thread_local! {
    /// Asked once, until a setting of Windows changes.
    static LINES: Cell<Option<u32>> = const { Cell::new(None) };
    static QUEUE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    static TEXT_CURSOR: Cell<bool> = const { Cell::new(false) };
    static HIGH: Cell<u16> = const { Cell::new(0) };
    static CALLED: Cell<bool> = const { Cell::new(false) };
    static WATCHED: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
    static HOST_HWND: Cell<isize> = const { Cell::new(0) };
    static IDS: Cell<[u32; 3]> = const { Cell::new([0; 3]) };
    static STACKING: Cell<bool> = const { Cell::new(false) };
}

const DESKTOP_WIDGET: PCWSTR = w!("SmoothDesktopWidget");
const SHEET_PEER: PCWSTR = w!("SmoothSheetPeer");

pub const WAKE: u32 = WM_APP + 1;
/// Callback of the reserved strips.
pub const STRIP: u32 = WM_APP + 2;

fn queue(q: &mut VecDeque<Ev>, e: Ev) {
    match (&e, q.back_mut()) {
        (Ev::Move(a, ..), Some(Ev::Move(b, ..))) if a == b => {
            q.pop_back();
        }
        // Painted once for all the small steps that have come together, but turning back is a step of its own.
        (Ev::Wheel(a, new, x, y), Some(Ev::Wheel(b, was, u, v))) if (a, x, y) == (b, u, v) && was.delta.signum() == new.delta.signum() => {
            *was = Wheel { delta: was.delta + new.delta, fine: was.fine || new.fine };
            return;
        }
        _ => {}
    }
    q.push_back(e);
}
pub fn push(e: Ev) {
    QUEUE.with_borrow_mut(|q| queue(q, e));
    // Many messages are sent, not posted, and `GetMessageW` handles those without returning. A
    // posted one makes it return, so that the event is not left until something else happens.
    if !CALLED.replace(true) {
        unsafe {
            let _ = PostThreadMessageW(GetCurrentThreadId(), WM_NULL, WPARAM(0), LPARAM(0));
        }
    }
}
pub fn next() -> Option<Ev> {
    let e = QUEUE.with_borrow_mut(|q| q.pop_front());
    if e.is_none() {
        CALLED.set(false);
    }
    e
}
/// The pointer over text: a text cursor.
pub fn text_cursor(on: bool) {
    if TEXT_CURSOR.replace(on) != on {
        unsafe {
            if let Ok(c) = LoadCursorW(None, if on { IDC_IBEAM } else { IDC_ARROW }) {
                SetCursor(Some(c));
            }
        }
    }
}

fn call_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("SmoothShellCall")) }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let me = id(h);
        let (x, y) = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
        let screen = |x: i32, y: i32| {
            let mut p = POINT { x, y };
            let _ = ClientToScreen(h, &mut p);
            (p.x, p.y)
        };
        let [shell, explorer, call] = IDS.get();
        match m {
            WM_MOUSEMOVE => {
                if WATCHED.with_borrow_mut(|w| w.insert(me)) {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut t);
                }
                let (sx, sy) = screen(x, y);
                push(Ev::Move(me, sx, sy));
            }
            // WM_MOUSELEAVE
            0x02A3 => {
                WATCHED.with_borrow_mut(|w| w.remove(&me));
                push(Ev::Leave(me));
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let (sx, sy) = screen(x, y);
                push(Ev::Press(me, Button::Left, sx, sy));
            }
            WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => {
                let (sx, sy) = screen(x, y);
                push(Ev::Press(me, Button::Right, sx, sy));
            }
            WM_MBUTTONDOWN | WM_MBUTTONDBLCLK => {
                let (sx, sy) = screen(x, y);
                push(Ev::Press(me, Button::Middle, sx, sy));
            }
            WM_LBUTTONUP => {
                let (sx, sy) = screen(x, y);
                push(Ev::Release(me, Button::Left, sx, sy));
            }
            WM_RBUTTONUP => {
                let (sx, sy) = screen(x, y);
                push(Ev::Release(me, Button::Right, sx, sy));
            }
            WM_MBUTTONUP => {
                let (sx, sy) = screen(x, y);
                push(Ev::Release(me, Button::Middle, sx, sy));
            }
            WM_CAPTURECHANGED => push(Ev::Lost),
            WM_MOUSEWHEEL => {
                push(Ev::Wheel(me, Wheel::new((w.0 >> 16) as i16 as i32), x, y));
            }
            WM_SETCURSOR => {
                if let Ok(c) = LoadCursorW(None, if TEXT_CURSOR.get() { IDC_IBEAM } else { IDC_ARROW }) {
                    SetCursor(Some(c));
                }
                return LRESULT(1);
            }
            WM_MOUSEACTIVATE => {
                // Sheet input windows (Files, Settings) behave like real Windows app windows: clicking activates
                // and raises them above other normal apps. Bar/menu/desktop widget windows stay non-activating.
                if !GetPropW(h, SHEET_PEER).is_invalid() {
                    return LRESULT(MA_ACTIVATE as isize);
                }
                return LRESULT(MA_NOACTIVATE as isize);
            }
            WM_WINDOWPOSCHANGED => {
                let peer = GetPropW(h, SHEET_PEER);
                if !peer.is_invalid() {
                    let sh = HWND(peer.0);
                    if IsWindowVisible(sh).as_bool() {
                        let _ = SetWindowPos(sh, Some(h), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
                    }
                }
                return DefWindowProcW(h, m, w, l);
            }
            WM_WINDOWPOSCHANGING => {
                if !STACKING.get() && !GetPropW(h, DESKTOP_WIDGET).is_invalid() {
                    let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
                    if ex & WS_EX_TOPMOST.0 == 0 {
                        let wp = &mut *(l.0 as *mut WINDOWPOS);
                        if (wp.flags & SWP_NOZORDER).0 == 0 && desktop_anchor().is_some() {
                            // Keep desktop-pinned widgets anchored below normal app windows when clicked or interacted with,
                            // while still allowing Win+D (no normal windows above Progman) to lift them with the desktop.
                            wp.flags |= SWP_NOZORDER;
                        }
                    }
                }
                return DefWindowProcW(h, m, w, l);
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                // Keys consumed by an input method arrive as VK_PROCESSKEY; do not fire shell shortcuts for them.
                if w.0 as u16 != VK_PROCESSKEY.0 {
                    push(Ev::Key(w.0 as u16));
                }
                // Alt+F4 must reach nobody, F10 must not open a menu.
                if m == WM_KEYDOWN {
                    return LRESULT(0);
                }
            }
            WM_SYSCOMMAND | WM_CLOSE => return LRESULT(0),
            WM_IME_SETCONTEXT => {
                // We draw the composition string inline; keep only the candidate list window.
                let flags = l.0 & !(ISC_SHOWUICOMPOSITIONWINDOW as isize);
                return DefWindowProcW(h, m, w, LPARAM(flags));
            }
            WM_IME_STARTCOMPOSITION => {}
            WM_IME_COMPOSITION => {
                let flags = l.0 as u32;
                let c = ImmGetContext(h);
                if !c.is_invalid() {
                    if flags & GCS_RESULTSTR.0 != 0 {
                        if let Some(s) = ime_string(c, GCS_RESULTSTR) {
                            push(Ev::Ime(Ime::Commit(s)));
                        }
                    }
                    if flags & GCS_COMPSTR.0 != 0 {
                        if let Some(s) = ime_string(c, GCS_COMPSTR) {
                            let cur = ime_cursor(c, &s);
                            push(Ev::Ime(Ime::Preedit(s, cur)));
                        }
                    } else if flags == 0 {
                        push(Ev::Ime(Ime::Preedit(String::new(), 0)));
                    }
                    let _ = ImmReleaseContext(h, c);
                }
            }
            WM_IME_ENDCOMPOSITION => push(Ev::Ime(Ime::End)),
            WM_CHAR => {
                let u = w.0 as u16;
                if (0xD800..0xDC00).contains(&u) {
                    HIGH.set(u);
                } else {
                    let pair = [HIGH.take(), u];
                    let s = if (0xDC00..0xE000).contains(&u) { &pair[..] } else { &pair[1..] };
                    if let Some(Ok(c)) = char::decode_utf16(s.iter().copied()).next() {
                        push(Ev::Char(c));
                    }
                }
            }
            WM_ACTIVATE => {
                push(Ev::Active(me, w.0 & 0xffff != WA_INACTIVE as usize));
                // This is what gives the window the keyboard.
                return DefWindowProcW(h, m, w, l);
            }
            WM_CLIPBOARDUPDATE => push(Ev::Clipboard),
            WM_SETTINGCHANGE if me == HOST_HWND.get() => {
                LINES.set(None);
                push(Ev::Settings(w.0 as u32));
            }
            WM_DISPLAYCHANGE if me == HOST_HWND.get() => push(Ev::Display),
            WM_DPICHANGED => push(Ev::Display),
            WM_POWERBROADCAST if me == HOST_HWND.get() => match w.0 as u32 {
                PBT_APMRESUMEAUTOMATIC => push(Ev::Resumed),
                PBT_POWERSETTINGCHANGE => {
                    let s = &*(l.0 as *const POWERBROADCAST_SETTING);
                    if s.PowerSetting == GUID_CONSOLE_DISPLAY_STATE {
                        push(Ev::Visible(s.Data[0] != 0));
                    } else if s.PowerSetting == GUID_ACTIVE_POWERSCHEME {
                        push(Ev::Plan);
                    }
                }
                _ => push(Ev::Power),
            },
            WM_WTSSESSION_CHANGE if me == HOST_HWND.get() => match w.0 as u32 {
                WTS_SESSION_LOCK => push(Ev::Visible(false)),
                WTS_SESSION_UNLOCK => push(Ev::Visible(true)),
                _ => {}
            },
            WM_QUERYENDSESSION => {
                if me == HOST_HWND.get() {
                    push(Ev::Ending);
                }
                return LRESULT(1);
            }
            WM_ENDSESSION if w.0 != 0 && me == HOST_HWND.get() => smooth_platform::taskbar::give_back(std::time::Duration::from_secs(2)),
            WM_GETOBJECT => {
                if let Some(r) = crate::uia::answer(h, w, l) {
                    return r;
                }
                return DefWindowProcW(h, m, w, l);
            }
            // ABN_POSCHANGED (1): Explorer recalculated the work area; check our strip.
            // ABN_FULLSCREENAPP (2) and friends: re-evaluate fullscreen coverage without raising the bar.
            STRIP if w.0 == 1 => push(Ev::Strip),
            STRIP => push(Ev::Look),
            _ if m == shell && shell != 0 => push(Ev::Shell(w.0 as u32, l.0)),
            _ if m == explorer && explorer != 0 && me == HOST_HWND.get() => push(Ev::Explorer),
            _ if m == call && call != 0 => push(Ev::Call(match w.0 {
                x if x == Call::Quit as usize => Call::Quit,
                x if x == Call::Files as usize => Call::Files,
                _ => Call::Show,
            })),
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

pub const CLASS: PCWSTR = w!("SmoothShell");
const HOST: PCWSTR = w!("SmoothShellHost");

pub fn register() -> Result<()> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        IDS.set([RegisterWindowMessageW(w!("SHELLHOOK")), RegisterWindowMessageW(w!("TaskbarCreated")), call_message()]);
        for name in [CLASS, HOST] {
            let wc = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: name, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
            if RegisterClassW(&wc) == 0 {
                return Err(Error::from_thread());
            }
        }
        Ok(())
    }
}

/// Instances with different data are different programs.
fn home() -> HSTRING {
    smooth_platform::util::data_dir().as_os_str().into()
}
/// The window that hears about the system. Never shown.
pub fn host() -> Result<isize> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, HOST, &home(), WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None)?;
        HOST_HWND.set(id(h));
        let _ = RegisterShellHookWindow(h);
        for what in [GUID_CONSOLE_DISPLAY_STATE, GUID_ACTIVE_POWERSCHEME] {
            let _ = RegisterPowerSettingNotification(h.into(), &what, DEVICE_NOTIFY_WINDOW_HANDLE);
        }
        let _ = WTSRegisterSessionNotification(h, NOTIFY_FOR_THIS_SESSION);
        // Another instance may run without our rights, or with more, and Explorer always runs without those of an administrator.
        for m in IDS.get() {
            let _ = ChangeWindowMessageFilterEx(h, m, MSGFLT_ALLOW, None);
        }
        smooth_platform::clipboard::watch(id(h));
        Ok(id(h))
    }
}

/// A pair of windows for one screen: one covering it that shows things and lets every click through,
/// and one invisible window sized tightly to its active region so fullscreen detectors (such as live
/// wallpaper engines and Windows itself) do not mistake a focused panel for a fullscreen app.
pub fn pair(x: i32, y: i32, w: i32, h: i32) -> Result<(isize, isize)> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let common = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        let show = CreateWindowExW(common | WS_EX_TRANSPARENT | WS_EX_LAYERED, CLASS, w!(""), WS_POPUP, x, y, w, h, None, None, Some(hi.into()), None)?;
        let _ = SetLayeredWindowAttributes(show, COLORREF(0), 255, LWA_ALPHA);
        // From Explorer, see `host`.
        let _ = ChangeWindowMessageFilterEx(show, STRIP, MSGFLT_ALLOW, None);
        let input = CreateWindowExW(common, CLASS, &HSTRING::from(smooth_core::APP), WS_POPUP, x, y, 1, 1, None, None, Some(hi.into()), None).inspect_err(|_| destroy(id(show)))?;
        SetWindowRgn(input, Some(CreateRectRgn(0, 0, 0, 0)), false);
        for h in [show, input] {
            // They cover the whole screen, but are not a program in full screen. Without this mark Windows takes them for one,
            // turns on "do not disturb" by itself, and notifications arrive without a sound.
            let _ = SetPropW(h, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
            let on = BOOL(1);
            use windows::Win32::Graphics::Dwm::*;
            let _ = DwmSetWindowAttribute(h, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4);
            // Neither shows up in Win+Tab, and "show desktop" leaves them alone.
            let _ = DwmSetWindowAttribute(h, DWMWA_EXCLUDED_FROM_PEEK, &on as *const _ as _, 4);
        }
        Ok((id(show), id(input)))
    }
}
fn desktop_owner() -> Option<HWND> {
    smooth_platform::wins::desktop_host()
}
fn is_cloaked(h: HWND) -> bool {
    use windows::Win32::Graphics::Dwm::*;
    let mut cloaked = 0u32;
    unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4).is_ok() && cloaked != 0 }
}
fn is_desktop_class(h: HWND) -> bool {
    let mut buf = [0u16; 32];
    let n = unsafe { GetClassNameW(h, &mut buf) } as usize;
    matches!(String::from_utf16_lossy(&buf[..n]).as_str(), "Progman" | "WorkerW")
}
/// The lowest visible, uncloaked non-topmost window sitting directly above the desktop (`WorkerW`/`Progman`),
/// skipping our own desktop widget windows and desktop shell helper classes. Returns `None` on a clean desktop
/// or during Show Desktop (`Win+D`).
fn desktop_anchor() -> Option<HWND> {
    unsafe {
        let shell = desktop_owner()?;
        let mut cur = GetWindow(shell, GW_HWNDPREV).ok()?;
        while !cur.is_invalid() {
            if IsWindowVisible(cur).as_bool() && GetPropW(cur, DESKTOP_WIDGET).is_invalid() && !is_desktop_class(cur) && !is_cloaked(cur) {
                let ex = GetWindowLongW(cur, GWL_EXSTYLE) as u32;
                return (ex & WS_EX_TOPMOST.0 == 0).then_some(cur);
            }
            cur = match GetWindow(cur, GW_HWNDPREV) {
                Ok(next) if !next.is_invalid() => next,
                _ => break,
            };
        }
        None
    }
}
/// Next visible window above `h` in Z-order.
fn prev_visible(mut h: HWND) -> Option<HWND> {
    unsafe {
        while let Ok(prev) = GetWindow(h, GW_HWNDPREV) {
            if prev.is_invalid() {
                break;
            }
            if IsWindowVisible(prev).as_bool() {
                return Some(prev);
            }
            h = prev;
        }
        None
    }
}
/// A normal non-topmost window pair for Smooth's persistent app-like sheets (File Explorer, Settings, Welcome)
/// so they behave like real Windows windows: normal apps can cover them when clicked, clicking them raises them
/// back in front, Win+D minimizes them, and Smooth's topmost Start menu / bar / context menus float cleanly above them.
pub fn sheet_pair(x: i32, y: i32, w: i32, h: i32) -> Result<(isize, isize)> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let show = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED,
            CLASS,
            w!(""),
            WS_POPUP,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(hi.into()),
            None,
        )?;
        let _ = SetLayeredWindowAttributes(show, COLORREF(0), 255, LWA_ALPHA);
        let input =
            CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW, CLASS, w!("Smooth Window"), WS_POPUP, x, y, 1, 1, None, None, Some(hi.into()), None).inspect_err(|_| destroy(id(show)))?;
        SetWindowRgn(input, Some(CreateRectRgn(0, 0, 0, 0)), false);
        let _ = SetPropW(input, SHEET_PEER, Some(HANDLE(show.0)));
        for h in [show, input] {
            let _ = SetPropW(h, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
            let on = BOOL(1);
            use windows::Win32::Graphics::Dwm::*;
            let _ = DwmSetWindowAttribute(h, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4);
        }
        Ok((id(show), id(input)))
    }
}
/// Raise a normal sheet window pair to the top of non-topmost windows (strictly below Smooth's topmost bar/Start/menus).
pub fn raise_sheet(sshow: isize, sinput: isize) {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
    unsafe {
        let (ss, si) = (hwnd(sshow), hwnd(sinput));
        let _ = SetWindowPos(si, Some(HWND_TOP), 0, 0, 0, 0, flags);
        let _ = SetWindowPos(ss, Some(si), 0, 0, 0, 0, flags);
    }
}
/// Keep the sheet's visual surface directly behind its input window after Z-order changes.
pub fn sync_sheet(sshow: isize, sinput: isize) {
    unsafe {
        let _ = SetWindowPos(hwnd(sshow), Some(hwnd(sinput)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
    }
}
/// A non-topmost window pair owned by the desktop shell (`WorkerW`/`Progman`) so desktop widgets behave like
/// real Windows desktop widgets: always above the wallpaper & icons (including on Win+D and desktop clicks),
/// always strictly below every normal application window, never stealing focus or showing in Alt+Tab.
pub fn desktop_pair(x: i32, y: i32, w: i32, h: i32) -> Result<(isize, isize)> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let owner = desktop_owner();
        let common = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let show = CreateWindowExW(common | WS_EX_TRANSPARENT | WS_EX_LAYERED, CLASS, w!(""), WS_POPUP, x, y, w, h, owner, None, Some(hi.into()), None)?;
        let _ = SetLayeredWindowAttributes(show, COLORREF(0), 255, LWA_ALPHA);
        let input = CreateWindowExW(common, CLASS, w!("Smooth Widgets"), WS_POPUP, x, y, 1, 1, owner, None, Some(hi.into()), None).inspect_err(|_| destroy(id(show)))?;
        SetWindowRgn(input, Some(CreateRectRgn(0, 0, 0, 0)), false);
        for h in [show, input] {
            let _ = SetPropW(h, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
            let _ = SetPropW(h, DESKTOP_WIDGET, Some(HANDLE(1 as _)));
            let on = BOOL(1);
            use windows::Win32::Graphics::Dwm::*;
            let _ = DwmSetWindowAttribute(h, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4);
            let _ = DwmSetWindowAttribute(h, DWMWA_EXCLUDED_FROM_PEEK, &on as *const _ as _, 4);
        }
        Ok((id(show), id(input)))
    }
}
/// Keep the desktop widget pair anchored directly above the desktop host and strictly below every visible normal
/// application window (or topmost immediately below Smooth's own bar/panels `bar_show` when `topmost` is set).
pub fn stack_widgets(wshow: isize, winput: isize, bar_show: isize, topmost: bool) {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
    let was = STACKING.replace(true);
    unsafe {
        let (ws, wi) = (hwnd(wshow), hwnd(winput));
        if topmost {
            // Ensure topmost, then sit directly below Smooth's own bar/panels so menus & Start never hide behind widgets.
            for h in [ws, wi] {
                if GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0 {
                    let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
                }
            }
            let bs = hwnd(bar_show);
            if !bs.is_invalid() && IsWindowVisible(bs).as_bool() {
                if prev_visible(wi) != Some(bs) || prev_visible(ws) != Some(wi) {
                    let _ = SetWindowPos(wi, Some(bs), 0, 0, 0, 0, flags);
                    let _ = SetWindowPos(ws, Some(wi), 0, 0, 0, 0, flags);
                }
            } else {
                let _ = SetWindowPos(wi, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
                let _ = SetWindowPos(ws, Some(wi), 0, 0, 0, 0, flags);
            }
            STACKING.set(was);
            return;
        }
        // Keep ownership tied to the current desktop host so Win+D and desktop clicks never bury widgets.
        if let Some(shell) = desktop_owner() {
            for h in [ws, wi] {
                if GetWindow(h, GW_OWNER).ok() != Some(shell) {
                    let _ = SetWindowLongPtrW(h, GWLP_HWNDPARENT, shell.0 as isize);
                }
            }
        }
        let mut cleared = false;
        for h in [wi, ws] {
            if GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 {
                let _ = SetWindowPos(h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags);
                cleared = true;
            }
        }
        let anchor = desktop_anchor();
        // Fast path: already sitting directly above the desktop host with `winput` immediately over `wshow`.
        let already_in_place = !cleared
            && desktop_owner().is_some_and(|shell| {
                let above_shell = prev_visible(shell) == Some(ws);
                let input_above_show = prev_visible(ws) == Some(wi);
                let below_anchor = match anchor {
                    Some(a) => prev_visible(wi) == Some(a),
                    None => prev_visible(wi).is_none_or(|p| GetWindowLongW(p, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0),
                };
                above_shell && input_above_show && below_anchor
            });
        if !already_in_place {
            match anchor {
                Some(app) => {
                    // Directly below the lowest visible normal window and directly above the desktop host.
                    let _ = SetWindowPos(wi, Some(app), 0, 0, 0, 0, flags);
                    let _ = SetWindowPos(ws, Some(wi), 0, 0, 0, 0, flags);
                }
                None => {
                    // Clean desktop or Win+D: top of the non-topmost band (directly above desktop, below Smooth's topmost bar).
                    let _ = SetWindowPos(wi, Some(HWND_TOP), 0, 0, 0, 0, flags);
                    let _ = SetWindowPos(ws, Some(wi), 0, 0, 0, 0, flags);
                }
            }
        }
    }
    STACKING.set(was);
}
/// Move and resize a window without activating or redrawing it.
pub fn place(h: isize, x: i32, y: i32, w: i32, h_px: i32) {
    unsafe {
        let _ = SetWindowPos(hwnd(h), None, x, y, w, h_px, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW | SWP_NOOWNERZORDER);
    }
}
/// Let the window take clicks in these rounded boxes (`left, top, right, bottom, radius`) only.
pub fn region(input: isize, origin: (i32, i32), boxes: &[(i32, i32, i32, i32, i32)]) {
    let (ox, oy) = origin;
    unsafe {
        let all = CreateRectRgn(0, 0, 0, 0);
        for (l, t, r, b, q) in boxes {
            let one = CreateRoundRectRgn(*l - ox, *t - oy, *r - ox + 1, *b - oy + 1, *q * 2, *q * 2);
            CombineRgn(Some(all), Some(all), Some(one), RGN_OR);
            let _ = DeleteObject(one.into());
        }
        SetWindowRgn(hwnd(input), Some(all), false);
    }
}
pub fn visible(h: isize, on: bool) {
    unsafe {
        let _ = ShowWindow(hwnd(h), if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
}
pub fn raise(h: isize) {
    unsafe {
        // The picture of what is being dragged stays above us. Behind one that is not topmost we would not be either.
        let top = |w: &HWND| IsWindowVisible(*w).as_bool() && GetWindowLongW(*w, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
        let after = FindWindowW(w!("SysDragImage"), None).ok().filter(top).unwrap_or(HWND_TOPMOST);
        let _ = SetWindowPos(hwnd(h), Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
    }
}
/// Right below a window of another program, which then has nothing of ours in front of it. If that one stays on top by itself,
/// not being on top is enough. Some do so for a moment only, and to follow them there would be to end up in front again.
pub fn below(h: isize, other: isize) {
    let to = |after| unsafe { SetWindowPos(hwnd(h), Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER) };
    let _ = to(HWND_NOTOPMOST);
    if unsafe { GetWindowLongW(hwnd(other), GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 == 0 {
        let _ = to(hwnd(other));
    }
}
pub fn destroy(h: isize) {
    unsafe {
        let _ = DestroyWindow(hwnd(h));
    }
}
/// Make the thread that owns a window look at the list of events.
pub fn nudge(h: isize) {
    unsafe {
        let _ = PostMessageW(Some(hwnd(h)), WM_NULL, WPARAM(0), LPARAM(0));
    }
}
/// Does one of our windows hold the mouse?
pub fn captured() -> bool {
    unsafe { !GetCapture().is_invalid() }
}
pub fn capture(h: Option<isize>) {
    unsafe {
        match h {
            Some(h) => {
                SetCapture(hwnd(h));
            }
            None => {
                let _ = ReleaseCapture();
            }
        }
    }
}
pub fn cursor_confined() -> bool {
    unsafe {
        let mut r = RECT::default();
        GetClipCursor(&mut r).is_ok() && (r.right - r.left < GetSystemMetrics(SM_CXVIRTUALSCREEN) || r.bottom - r.top < GetSystemMetrics(SM_CYVIRTUALSCREEN))
    }
}
pub fn release_cursor() {
    unsafe {
        let _ = ClipCursor(None);
        if let Ok(arrow) = LoadCursorW(None, IDC_ARROW) {
            SetCursor(Some(arrow));
        }
    }
}
/// Take the keyboard.
pub fn focus(h: isize) {
    unsafe {
        smooth_platform::util::foreground(hwnd(h));
        let _ = SetFocus(Some(hwnd(h)));
    }
}
pub fn held(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}
unsafe fn ime_string(c: HIMC, kind: IME_COMPOSITION_STRING) -> Option<String> {
    unsafe {
        let bytes = ImmGetCompositionStringW(c, kind, None, 0);
        if bytes < 0 {
            return None;
        }
        if bytes == 0 {
            return Some(String::new());
        }
        let mut buf = vec![0u16; bytes as usize / 2];
        let got = ImmGetCompositionStringW(c, kind, Some(buf.as_mut_ptr() as *mut _), bytes as u32);
        if got < 0 {
            return None;
        }
        buf.truncate(got as usize / 2);
        Some(String::from_utf16_lossy(&buf))
    }
}
fn utf16_to_char_offset(s: &str, utf16_pos: usize) -> usize {
    let mut units = 0;
    for (i, ch) in s.chars().enumerate() {
        if units >= utf16_pos {
            return i;
        }
        units += ch.len_utf16();
    }
    s.chars().count()
}
unsafe fn ime_cursor(c: HIMC, text: &str) -> usize {
    let pos = unsafe { ImmGetCompositionStringW(c, GCS_CURSORPOS, None, 0) };
    if pos <= 0 {
        0
    } else {
        utf16_to_char_offset(text, pos as usize)
    }
}
/// Tell the input method where the caret is, so its candidate window opens next to it.
pub fn caret(h: isize, x: i32, y: i32, height: i32) {
    unsafe {
        let c = ImmGetContext(hwnd(h));
        if !c.is_invalid() {
            let p = POINT { x, y };
            let _ = ImmSetCompositionWindow(c, &COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: p, rcArea: Default::default() });
            let _ = ImmSetCandidateWindow(c, &CANDIDATEFORM { dwIndex: 0, dwStyle: CFS_EXCLUDE, ptCurrentPos: p, rcArea: RECT { left: x, top: y, right: x + 1, bottom: y + height + 3 } });
            let _ = ImmReleaseContext(hwnd(h), c);
        }
    }
}
/// Cancel any active input-method composition on this window.
pub fn cancel_ime(h: isize) {
    unsafe {
        let c = ImmGetContext(hwnd(h));
        if !c.is_invalid() {
            let _ = ImmNotifyIME(c, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
            let _ = ImmReleaseContext(hwnd(h), c);
        }
    }
}

/// Whether an instance is running and has come far enough to be spoken to.
pub fn there() -> bool {
    unsafe { FindWindowW(HOST, &home()).is_ok() }
}
/// Send a request to the instance that is already running.
pub fn call(c: Call) -> Option<u32> {
    unsafe {
        let h = FindWindowW(HOST, &home()).ok()?;
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let _ = AllowSetForegroundWindow(pid);
        PostMessageW(Some(h), call_message(), WPARAM(c as usize), LPARAM(0)).ok().map(|_| pid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utf16_cursor_handles_cjk_and_surrogates() {
        assert_eq!(utf16_to_char_offset("hai'hao", 3), 3);
        assert_eq!(utf16_to_char_offset("明天下午", 2), 2);
        assert_eq!(utf16_to_char_offset("a😀b", 3), 2);
        assert_eq!(utf16_to_char_offset("a😀b", 4), 3);
        assert_eq!(utf16_to_char_offset("a😀b", 99), 3);
    }
    #[test]
    fn small_steps_of_a_touchpad_add_up() {
        let mut q = VecDeque::new();
        let step = |delta| Ev::Wheel(1, Wheel { delta, fine: true }, 20, 30);
        (0..120).for_each(|_| queue(&mut q, step(-1)));
        queue(&mut q, step(1));
        let all: Vec<_> = q.iter().map(|e| if let Ev::Wheel(_, w, ..) = e { w.delta } else { 0 }).collect();
        assert_eq!(all, [-120, 1], "turning back is a step of its own");
    }
    #[test]
    fn a_notch_scrolls_as_far_as_windows_says() {
        let notch = |lines| Wheel { delta: -120, fine: false }.distance(lines, 500.0);
        assert_eq!((notch(0), notch(3), notch(6), notch(u32::MAX)), (0.0, 92.0, 184.0, 500.0));
    }
}
