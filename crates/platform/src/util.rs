//! Small helpers shared by the other modules.
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::*;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::{GetSystemDirectoryW, GetSystemWindowsDirectoryW};
use windows::Win32::System::Threading::*;
use windows::Win32::System::Time::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn hwnd(h: isize) -> HWND {
    HWND(h as _)
}
pub fn id(h: HWND) -> isize {
    h.0 as isize
}
/// Text of a fixed-size, zero-terminated buffer.
pub fn text(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0).unwrap_or(buf.len())])
}
/// A file that another program keeps. Nobody promises how long it is, and one that is far too long is as good as none.
pub fn read(path: impl AsRef<Path>) -> Option<String> {
    read_up_to(path.as_ref(), 8 << 20)
}
fn read_up_to(path: &Path, most: u64) -> Option<String> {
    let mut b = vec![];
    std::fs::File::open(path).ok()?.take(most + 1).read_to_end(&mut b).ok()?;
    (b.len() as u64 <= most).then(|| String::from_utf8_lossy(&b).into_owned())
}
/// Take over a string allocated by COM.
pub fn take(p: PWSTR) -> String {
    unsafe {
        if p.is_null() {
            return String::new();
        }
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

/// `%LOCALAPPDATA%\Smooth`, or `SMOOTH_HOME` for tests and portable use.
pub fn data_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("SMOOTH_HOME") {
        return p.into();
    }
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join(smooth_core::APP)
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}
const EPOCH: i64 = 11_644_473_600;
/// Seconds of local time for a moment in UTC, daylight saving included.
pub fn to_local(utc: i64) -> i64 {
    unsafe {
        let t = ((utc + EPOCH) * 10_000_000) as u64;
        let ft = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
        let (mut s, mut l, mut out) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
        if FileTimeToSystemTime(&ft, &mut s).is_err() || SystemTimeToTzSpecificLocalTime(None, &s, &mut l).is_err() || SystemTimeToFileTime(&l, &mut out).is_err() {
            return utc;
        }
        ((out.dwHighDateTime as u64) << 32 | out.dwLowDateTime as u64) as i64 / 10_000_000 - EPOCH
    }
}
pub fn local_now() -> i64 {
    to_local(now())
}

pub fn reg_u32(root: HKEY, path: &str, name: &str) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { RegGetValueW(root, &HSTRING::from(path), &HSTRING::from(name), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) }.is_ok().then_some(v)
}
pub fn reg_bytes(root: HKEY, path: &str, name: &str) -> Option<Vec<u8>> {
    let (path, name) = (HSTRING::from(path), HSTRING::from(name));
    unsafe {
        let mut n = 0u32;
        RegGetValueW(root, &path, &name, RRF_RT_ANY, None, None, Some(&mut n)).ok().ok()?;
        let mut v = vec![0u8; n as usize];
        RegGetValueW(root, &path, &name, RRF_RT_ANY, None, Some(v.as_mut_ptr() as _), Some(&mut n)).ok().ok()?;
        v.truncate(n as usize);
        Some(v)
    }
}
/// The names of the keys under a key.
pub fn reg_keys(root: HKEY, path: &str) -> Vec<String> {
    let mut out = vec![];
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut k).is_ok() {
            // No key has a longer name.
            let (mut b, mut n) = ([0u16; 256], 256);
            while RegEnumKeyExW(k, out.len() as u32, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None).is_ok() {
                out.push(String::from_utf16_lossy(&b[..n as usize]));
                n = 256;
            }
            let _ = RegCloseKey(k);
        }
    }
    out
}
pub fn reg_text(root: HKEY, path: &str, name: &str) -> Option<String> {
    Some(utf16(&reg_bytes(root, path, name)?))
}
/// Text the way Windows keeps it, up to the first zero.
pub fn utf16(b: &[u8]) -> String {
    text(&b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>())
}
/// Live host backdrop blur requires Windows 11 (build 22000+).
pub fn win11() -> bool {
    reg_text(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber").and_then(|s| s.parse::<u32>().ok()).is_some_and(|b| b >= 22000)
}
pub fn reg_set_text(root: HKEY, path: &str, name: &str, value: &str) -> Result<()> {
    let v: Vec<u16> = value.encode_utf16().chain([0]).collect();
    unsafe { RegSetKeyValueW(root, &HSTRING::from(path), &HSTRING::from(name), REG_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2).ok() }
}
pub fn reg_set_u32(root: HKEY, path: &str, name: &str, value: u32) -> Result<()> {
    unsafe { RegSetKeyValueW(root, &HSTRING::from(path), &HSTRING::from(name), REG_DWORD.0, Some(&value as *const _ as _), 4).ok() }
}
pub fn reg_set_bytes(root: HKEY, path: &str, name: &str, value: &[u8]) -> Result<()> {
    unsafe { RegSetKeyValueW(root, &HSTRING::from(path), &HSTRING::from(name), REG_BINARY.0, Some(value.as_ptr() as _), value.len() as u32).ok() }
}
pub fn reg_delete(root: HKEY, path: &str, name: &str) {
    unsafe {
        let _ = RegDeleteKeyValueW(root, &HSTRING::from(path), &HSTRING::from(name));
    }
}

/// Removes a key and everything in it.
pub fn reg_delete_tree(root: HKEY, path: &str) {
    unsafe {
        let _ = RegDeleteTreeW(root, &HSTRING::from(path));
    }
}
/// The old eight-letter form of a path, which has no spaces; the path itself where there is none.
pub fn short_path(p: &std::path::Path) -> String {
    let mut b = [0u16; 1024];
    let n = unsafe { windows::Win32::Storage::FileSystem::GetShortPathNameW(&HSTRING::from(p.as_os_str()), Some(&mut b)) } as usize;
    let long = p.to_string_lossy();
    if n == 0 || n >= b.len() || !long.contains(' ') {
        long.into_owned()
    } else {
        text(&b[..n])
    }
}

/// Whether decimals are written with a comma, as the region settings of Windows have it.
pub fn decimal_comma() -> bool {
    reg_text(HKEY_CURRENT_USER, r"Control Panel\International", "sDecimal").is_some_and(|d| d == ",")
}
/// Whether points part the thousands of a number there.
pub fn thousand_points() -> bool {
    reg_text(HKEY_CURRENT_USER, r"Control Panel\International", "sThousand").is_some_and(|d| d == ".")
}

/// A date the way Windows writes it on its own taskbar, with the changes the user made to that.
pub fn short_date(d: smooth_core::date::Date) -> String {
    use windows::Win32::Globalization::{GetDateFormatEx, DATE_SHORTDATE};
    let day = SYSTEMTIME { wYear: d.y as u16, wMonth: d.m as u16, wDay: d.d as u16, ..Default::default() };
    let mut b = [0u16; 128];
    unsafe { GetDateFormatEx(PCWSTR::null(), DATE_SHORTDATE, Some(&day), PCWSTR::null(), Some(&mut b), PCWSTR::null()) };
    text(&b)
}

/// Choices the user made in Windows that the shell follows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SystemLook {
    pub dark: bool,
    pub transparency: bool,
    pub animations: bool,
    pub h24: bool,
    /// The language Windows is in, one of `i18n::locales`.
    pub language: &'static str,
    /// The accent colour of Windows as `0xrrggbb`. Programs with moving wallpapers can keep it in step with the picture.
    pub accent: Option<u32>,
}
/// The language Windows shows itself in, such as `pl-PL`. The region is set on its own there and says nothing about it.
fn ui_language() -> String {
    language_name(unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() })
}
fn language_name(id: u16) -> String {
    let mut name = [0u16; 85];
    unsafe { windows::Win32::Globalization::LCIDToLocaleName(id as u32, Some(&mut name), 0) };
    text(&name)
}
/// The languages of the keyboards the user can switch between.
pub fn typed_languages() -> Vec<String> {
    let mut all = [windows::Win32::UI::Input::KeyboardAndMouse::HKL::default(); 32];
    let n = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayoutList(Some(&mut all)) };
    all.iter().take(n.max(0) as usize).map(|k| language_name(k.0 as usize as u16)).collect()
}
const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

/// Whether Windows and the apps are dark, and not only one of them.
pub fn all_dark() -> bool {
    ["SystemUsesLightTheme", "AppsUseLightTheme"].iter().all(|v| reg_u32(HKEY_CURRENT_USER, PERSONALIZE, v) == Some(0))
}
/// Make Windows and the apps dark or light, and tell them. That waits for each of them, so it needs a thread.
pub fn set_all_dark(dark: bool) {
    for v in ["SystemUsesLightTheme", "AppsUseLightTheme"] {
        let _ = reg_set_u32(HKEY_CURRENT_USER, PERSONALIZE, v, !dark as u32);
    }
    unsafe { SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("ImmersiveColorSet").as_ptr() as isize), SMTO_ABORTIFHUNG, 1000, None) };
}

pub fn system_look() -> SystemLook {
    unsafe {
        let mut anim = BOOL(1);
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut anim as *mut _ as _), Default::default());
        let h24 = reg_text(HKEY_CURRENT_USER, r"Control Panel\International", "sShortTime").is_none_or(|f| f.contains('H'));
        SystemLook {
            dark: reg_u32(HKEY_CURRENT_USER, PERSONALIZE, "SystemUsesLightTheme") != Some(1),
            transparency: reg_u32(HKEY_CURRENT_USER, PERSONALIZE, "EnableTransparency") != Some(0),
            animations: anim.as_bool(),
            h24,
            language: smooth_core::i18n::detect(&ui_language()),
            // Kept as 0xaabbggrr.
            accent: reg_u32(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\DWM", "AccentColor").map(|c| c.swap_bytes() >> 8),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub id: isize,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub scale: f32,
    pub primary: bool,
}
pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        unsafe {
            let out = &mut *(l.0 as *mut Vec<Monitor>);
            let mut i = MONITORINFOEXW::default();
            i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(m, &mut i as *mut _ as _).as_bool() {
                let (mut dx, mut dy) = (96, 96);
                let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
                let r = i.monitorInfo.rcMonitor;
                out.push(Monitor {
                    id: m.0 as isize,
                    name: text(&i.szDevice),
                    x: r.left,
                    y: r.top,
                    w: r.right - r.left,
                    h: r.bottom - r.top,
                    scale: dx as f32 / 96.0,
                    primary: i.monitorInfo.dwFlags & 1 != 0,
                });
            }
            true.into()
        }
    }
    let mut v: Vec<Monitor> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut v as *mut _ as isize));
    }
    v.sort_by_key(|m| (!m.primary, m.x, m.y));
    v
}
/// What a monitor is called.
#[derive(Clone, Debug, PartialEq)]
pub struct MonitorName {
    /// Names the device and where it is plugged in. Unlike `Monitor::name` it survives a restart.
    pub path: String,
    /// The one it gives itself. Empty when it does not, as with many built-in ones.
    pub label: String,
}
/// By `Monitor::name`. Those that Windows says nothing about are missing.
pub fn monitor_names() -> HashMap<String, MonitorName> {
    let mut out = HashMap::new();
    unsafe {
        let mut paths = vec![];
        // One may be plugged in between the two calls.
        for _ in 0..3 {
            let (mut np, mut nm) = (0, 0);
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm).is_err() {
                return out;
            }
            paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
            let e = QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None);
            paths.truncate(if e.is_ok() { np as usize } else { 0 });
            if e != ERROR_INSUFFICIENT_BUFFER {
                break;
            }
        }
        for p in &paths {
            let mut s = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            s.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            s.header.size = size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            (s.header.adapterId, s.header.id) = (p.sourceInfo.adapterId, p.sourceInfo.id);
            let mut t = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
            t.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
            t.header.size = size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
            (t.header.adapterId, t.header.id) = (p.targetInfo.adapterId, p.targetInfo.id);
            if DisplayConfigGetDeviceInfo(&mut s.header) == 0 && DisplayConfigGetDeviceInfo(&mut t.header) == 0 {
                let path = text(&t.monitorDevicePath);
                if !path.is_empty() {
                    // Of two that show the same picture the first speaks for both.
                    out.entry(text(&s.viewGdiDeviceName)).or_insert(MonitorName { path, label: text(&t.monitorFriendlyDeviceName).trim().to_owned() });
                }
            }
        }
    }
    out
}
/// Live display metadata for Smooth's glass Display Settings dialog.
#[derive(Clone, Debug, PartialEq)]
pub struct DisplayInfo {
    pub monitor: isize,
    pub device: String,
    pub name: String,
    pub primary: bool,
    pub width: u32,
    pub height: u32,
    pub hz: u32,
    pub scale_pct: u32,
    pub rates: Vec<u32>,
}

/// Read current resolution, refresh rate, DPI scale, and supported refresh rates for every connected display.
pub fn display_infos() -> Vec<DisplayInfo> {
    let mons = monitors();
    let names = monitor_names();
    mons.into_iter()
        .enumerate()
        .map(|(i, m)| {
            let label = names.get(&m.name).map(|n| n.label.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| format!("Display {}", i + 1));
            let dev = HSTRING::from(&m.name);
            let mut cur = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
            let (width, height, hz) = if unsafe { EnumDisplaySettingsW(&dev, ENUM_CURRENT_SETTINGS, &mut cur).as_bool() } {
                (cur.dmPelsWidth, cur.dmPelsHeight, cur.dmDisplayFrequency)
            } else {
                (m.w.max(0) as u32, m.h.max(0) as u32, 60)
            };
            let mut rates = Vec::new();
            let mut mode_num = 0u32;
            loop {
                let mut dm = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
                if !unsafe { EnumDisplaySettingsW(&dev, ENUM_DISPLAY_SETTINGS_MODE(mode_num), &mut dm).as_bool() } {
                    break;
                }
                if dm.dmPelsWidth == width && dm.dmPelsHeight == height && dm.dmDisplayFrequency >= 30 && !rates.contains(&dm.dmDisplayFrequency) {
                    rates.push(dm.dmDisplayFrequency);
                }
                mode_num += 1;
                if mode_num > 512 {
                    break;
                }
            }
            if hz > 0 && !rates.contains(&hz) {
                rates.push(hz);
            }
            rates.sort_unstable();
            // Keep at most 4 evenly useful refresh rates for a crisp segmented control.
            if rates.len() > 4 {
                let mut keep = vec![rates[0]];
                if rates.contains(&hz) && hz != rates[0] && hz != *rates.last().unwrap() {
                    keep.push(hz);
                }
                for &r in rates.iter().rev() {
                    if keep.len() >= 4 {
                        break;
                    }
                    if !keep.contains(&r) {
                        keep.push(r);
                    }
                }
                keep.sort_unstable();
                rates = keep;
            }
            DisplayInfo { monitor: m.id, device: m.name, name: label, primary: m.primary, width, height, hz, scale_pct: (m.scale * 100.0).round() as u32, rates }
        })
        .collect()
}

/// Apply a new refresh rate (Hz) to `device` while keeping the current resolution.
pub fn set_refresh_rate(device: &str, hz: u32) -> bool {
    let dev = HSTRING::from(device);
    let mut dm = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    if !unsafe { EnumDisplaySettingsW(&dev, ENUM_CURRENT_SETTINGS, &mut dm).as_bool() } {
        return false;
    }
    dm.dmDisplayFrequency = hz;
    dm.dmFields = DM_DISPLAYFREQUENCY;
    unsafe { ChangeDisplaySettingsExW(&dev, Some(&dm), None, CDS_UPDATEREGISTRY, None) == DISP_CHANGE_SUCCESSFUL }
}

pub fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}
/// Whether a key was pressed since this was last asked, whoever has the keyboard.
pub fn pressed(k: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(k.0 as i32) != 0 }
}
pub fn monitor_at(x: i32, y: i32) -> isize {
    unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST).0 as isize }
}

/// Open anything the shell can open: a path, a link, `ms-settings:` pages.
pub fn open(target: &str) -> bool {
    run(target, "", false)
}
pub fn run(target: &str, args: &str, admin: bool) -> bool {
    let dir = std::path::Path::new(target).parent().filter(|p| p.is_dir()).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    unsafe {
        let r = ShellExecuteW(None, if admin { w!("runas") } else { w!("open") }, &HSTRING::from(target), &HSTRING::from(args), &HSTRING::from(dir), SW_SHOWNORMAL);
        r.0 as isize > 32
    }
}
/// Open a file with the program that changes such files.
pub fn edit(path: &str) -> bool {
    unsafe { ShellExecuteW(None, w!("edit"), &HSTRING::from(path), None, None, SW_SHOWNORMAL).0 as isize > 32 }
}
/// The full path of a program that comes with Windows. By its name alone Windows would look next to our own file first,
/// and that may still be in the folder for downloads.
pub fn system(name: &str) -> String {
    let mut b = [0u16; 260];
    unsafe { GetSystemDirectoryW(Some(&mut b)) };
    format!("{}\\{name}", text(&b))
}
/// Explorer is the one that lies elsewhere.
pub fn explorer() -> String {
    let mut b = [0u16; 260];
    unsafe { GetSystemWindowsDirectoryW(Some(&mut b)) };
    format!("{}\\explorer.exe", text(&b))
}
/// The full path of a program the user has installed, if it is in one of the folders for that.
pub fn on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).filter(|d| d.is_absolute()).map(|d| d.join(name)).find(|p| p.is_file())
}
/// Show a file selected in its folder.
pub fn reveal(path: &str) {
    run(&explorer(), &format!("/select,\"{path}\""), false);
}

/// Bring a window to the front and give it the keyboard.
pub fn foreground(w: HWND) {
    unsafe {
        // Windows grants the right to do so to whoever sent the last input. While some games run it takes no input from
        // programs; then only the way Alt+Tab goes is open.
        let nothing = [INPUT { r#type: INPUT_MOUSE, ..Default::default() }];
        let _ = SendInput(&nothing, size_of::<INPUT>() as i32);
        if !SetForegroundWindow(w).as_bool() || GetForegroundWindow() != w {
            SwitchToThisWindow(w, true);
        }
    }
}

pub fn thread(name: &str, f: impl FnOnce() + Send + 'static) {
    let r = std::thread::Builder::new().name(name.into()).stack_size(512 * 1024).spawn(move || unsafe {
        let init = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        f();
        if init {
            CoUninitialize();
        }
    });
    if let Err(e) = r {
        eprintln!("cannot start a thread: {e}");
    }
}

/// Start a worker thread initialized in a Single-Threaded Apartment (STA), required by Windows Shell COM APIs
/// (`SHFileOperationW`, `SHEmptyRecycleBinW`, `ShellExecuteExW("properties")`, `AccessibleObjectFromPoint`).
pub fn sta_thread(name: &str, f: impl FnOnce() + Send + 'static) {
    let r = std::thread::Builder::new().name(name.into()).stack_size(512 * 1024).spawn(move || unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        f();
        if init {
            CoUninitialize();
        }
    });
    if let Err(e) = r {
        eprintln!("cannot start a thread: {e}");
    }
}

pub fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut b, mut n) = ([0u16; 1024], 1024u32);
        let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        r.ok()?;
        Some(String::from_utf16_lossy(&b[..n as usize]))
    }
}
/// SHA-256 in small hexadecimal letters; empty if Windows cannot say.
pub fn sha256(b: &[u8]) -> String {
    use windows::Win32::Security::Cryptography::*;
    let mut sum = [0u8; 32];
    let ok = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, b, &mut sum) }.is_ok();
    sum.iter().filter(|_| ok).map(|b| format!("{b:02x}")).collect()
}
pub fn file_stem(path: &str) -> String {
    std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Seconds since the last key press or mouse move.
pub fn idle_seconds() -> u32 {
    unsafe {
        let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        let _ = GetLastInputInfo(&mut i);
        windows::Win32::System::SystemInformation::GetTickCount().wrapping_sub(i.dwTime) / 1000
    }
}

pub fn user_name() -> String {
    use windows::Win32::Security::Authentication::Identity::*;
    unsafe {
        let (mut b, mut n) = ([0u16; 256], 256u32);
        if GetUserNameExW(NameDisplay, Some(PWSTR(b.as_mut_ptr())), &mut n) && n > 0 {
            return text(&b);
        }
    }
    std::env::var("USERNAME").unwrap_or_default()
}

/// Path to the current Windows user's Account Picture (high-res `.jpg` / `.png` / `.bmp`), if set.
pub fn user_picture() -> Option<String> {
    let profile = std::env::var("USERPROFILE").ok()?;
    let sid = reg_keys(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList")
        .into_iter()
        .find(|k| reg_text(HKEY_LOCAL_MACHINE, &format!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\{k}"), "ProfileImagePath").is_some_and(|p| p.eq_ignore_ascii_case(&profile)));
    if let Some(sid) = sid {
        let sub = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\AccountPicture\Users\{sid}");
        for key in ["Image192", "Image240", "Image208", "Image96", "Image448", "Image1080", "Image64", "Image48"] {
            if let Some(path) = reg_text(HKEY_LOCAL_MACHINE, &sub, key).filter(|p| Path::new(p).is_file()) {
                return Some(path);
            }
        }
    }
    if let (Ok(local), Ok(user)) = (std::env::var("LOCALAPPDATA"), std::env::var("USERNAME")) {
        let bmp = PathBuf::from(local).join("Temp").join(format!("{user}.bmp"));
        if bmp.is_file() {
            return Some(bmp.to_string_lossy().into_owned());
        }
    }
    None
}

pub mod session {
    //! Lock, sleep, hibernate, sign out, restart, shut down.
    use windows::core::*;
    use windows::Win32::Foundation::*;
    use windows::Win32::Security::*;
    use windows::Win32::System::Power::*;
    use windows::Win32::System::Shutdown::*;
    use windows::Win32::System::Threading::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    const HIBERFILE_REDUCED: u8 = 1;

    pub fn lock() {
        unsafe {
            let _ = LockWorkStation();
        }
    }
    pub fn sign_out() {
        unsafe {
            let _ = ExitWindowsEx(EWX_LOGOFF, SHTDN_REASON_FLAG_PLANNED);
        }
    }
    fn allow() -> Result<()> {
        unsafe {
            let mut t = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut t)?;
            let mut p = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
            LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut p.Privileges[0].Luid)?;
            p.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
            let r = AdjustTokenPrivileges(t, false, Some(&p), 0, None, None);
            let _ = CloseHandle(t);
            r
        }
    }
    /// Whether the computer sleeps in Modern Standby. Such a one refuses to be suspended: it sleeps as soon as its screens
    /// are off.
    fn modern_standby() -> bool {
        let mut can = SYSTEM_POWER_CAPABILITIES::default();
        unsafe { GetPwrCapabilities(&mut can) && can.AoAc && !can.SystemS3 }
    }
    pub fn sleep() {
        let _ = allow();
        std::thread::spawn(|| unsafe {
            if !modern_standby() {
                SetSuspendState(false, false, false);
                return;
            }
            // The hand is still on the mouse, and moving it would switch the screens on again.
            std::thread::sleep(std::time::Duration::from_millis(700));
            // Any window that leaves the answer to Windows will do.
            if let Ok(h) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None) {
                SendMessageW(h, WM_SYSCOMMAND, Some(WPARAM(SC_MONITORPOWER as usize)), Some(LPARAM(2)));
                let _ = DestroyWindow(h);
            }
        });
    }
    pub fn hibernate() {
        let _ = allow();
        std::thread::spawn(|| unsafe { SetSuspendState(true, false, false) });
    }
    /// Whether Windows can do it, and nobody has taken it out of the power menu of Windows.
    pub fn can_hibernate() -> bool {
        const MENU: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\FlyoutMenuSettings";
        let mut c = SYSTEM_POWER_CAPABILITIES::default();
        // The small file is only good for a fast start.
        let able = unsafe { GetPwrCapabilities(&mut c) } && c.SystemS4 && c.HiberFilePresent && c.HiberFileType != HIBERFILE_REDUCED;
        able && super::reg_u32(super::HKEY_LOCAL_MACHINE, MENU, "ShowHibernateOption") != Some(0)
    }
    /// With `recovery`, Windows shows its recovery options before it starts again.
    pub fn restart(recovery: bool) {
        let _ = allow();
        let how = EWX_REBOOT | EWX_RESTARTAPPS;
        unsafe {
            let _ = ExitWindowsEx(if recovery { how | EWX_BOOTOPTIONS } else { how }, SHTDN_REASON_FLAG_PLANNED);
        }
    }
    pub fn shut_down() {
        let _ = allow();
        unsafe {
            let _ = ExitWindowsEx(EWX_POWEROFF | EWX_HYBRID_SHUTDOWN, SHTDN_REASON_FLAG_PLANNED);
        }
    }
}

/// Snapshot of Windows hardware and OS specifications for Smooth's glass System / About page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SystemInfo {
    pub device: String,
    pub model: String,
    pub user: String,
    pub cpu: String,
    pub cpu_mhz: u32,
    pub ram_installed: u64,
    pub ram_bytes: u64,
    pub gpus: Vec<(String, u64)>,
    pub edition: String,
    pub version: String,
    pub build: String,
    pub installed_on: String,
    pub device_id: String,
    pub product_id: String,
    pub arch: String,
    pub has_touch: bool,
    pub has_pen: bool,
    pub os: String,
}

fn hardware_gpus() -> Vec<(String, u64)> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
    let mut out = Vec::new();
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return out;
    };
    let mut idx = 0u32;
    while let Ok(adapter) = unsafe { factory.EnumAdapters1(idx) } {
        idx += 1;
        if let Ok(desc) = unsafe { adapter.GetDesc1() } {
            if (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
                continue;
            }
            let name = text(&desc.Description).trim().to_owned();
            if !name.is_empty() && !out.iter().any(|(n, _)| n == &name) {
                out.push((name, desc.DedicatedVideoMemory as u64));
            }
        }
    }
    out.sort_by(|a, b| b.1.cmp(&a.1));
    out
}

pub fn system_info() -> SystemInfo {
    use windows::Win32::System::SystemInformation::{GetPhysicallyInstalledSystemMemory, GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let device = std::env::var("COMPUTERNAME").unwrap_or_default();
    let user = std::env::var("USERNAME").unwrap_or_default();

    let clean_oem = |s: String| -> String {
        let t = s.trim();
        let low = t.to_ascii_lowercase();
        if t.is_empty() || low.contains("to be filled") || low == "default string" || low == "system product name" || low == "system manufacturer" || low == "none" {
            String::new()
        } else {
            t.to_owned()
        }
    };
    let bios = r"HARDWARE\DESCRIPTION\System\BIOS";
    let mfg = reg_text(HKEY_LOCAL_MACHINE, bios, "SystemManufacturer").map(clean_oem).unwrap_or_default();
    let prod_name = reg_text(HKEY_LOCAL_MACHINE, bios, "SystemProductName").map(clean_oem).unwrap_or_default();
    let model = if !prod_name.is_empty() { prod_name } else { mfg };

    let cpu_key = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0";
    let cpu = reg_text(HKEY_LOCAL_MACHINE, cpu_key, "ProcessorNameString").map(|s| s.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default();
    let cpu_mhz = reg_u32(HKEY_LOCAL_MACHINE, cpu_key, "~MHz").unwrap_or(0);

    let nt = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let mut edition = reg_text(HKEY_LOCAL_MACHINE, nt, "ProductName").unwrap_or_else(|| "Windows".into());
    let version = reg_text(HKEY_LOCAL_MACHINE, nt, "DisplayVersion").or_else(|| reg_text(HKEY_LOCAL_MACHINE, nt, "ReleaseId")).unwrap_or_default();
    let build_str = reg_text(HKEY_LOCAL_MACHINE, nt, "CurrentBuildNumber").unwrap_or_default();
    let build_num: u32 = build_str.parse().unwrap_or(0);
    if build_num >= 22_000 && edition.contains("Windows 10") {
        edition = edition.replace("Windows 10", "Windows 11");
    }
    let ubr = reg_u32(HKEY_LOCAL_MACHINE, nt, "UBR").unwrap_or(0);
    let build = if build_num > 0 { format!("{build_num}.{ubr}") } else { String::new() };
    let installed_on = reg_u32(HKEY_LOCAL_MACHINE, nt, "InstallDate").filter(|&ts| ts > 0).map(|ts| short_date(smooth_core::date::Date::of(ts as i64))).unwrap_or_default();
    let product_id = reg_text(HKEY_LOCAL_MACHINE, nt, "ProductId").unwrap_or_default();
    let device_id = reg_text(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\SQMClient", "MachineId").map(|s| s.trim_matches(|c| c == '{' || c == '}' || c == ' ').to_owned()).unwrap_or_default();

    let mut os = edition.clone();
    if !version.is_empty() {
        os.push(' ');
        os.push_str(&version);
    }
    if !build.is_empty() {
        os.push_str(&format!(" ({build})"));
    }

    let mut mem = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let ram_bytes = if unsafe { GlobalMemoryStatusEx(&mut mem).is_ok() } { mem.ullTotalPhys } else { 0 };
    let mut kb = 0u64;
    let ram_installed = if unsafe { GetPhysicallyInstalledSystemMemory(&mut kb).is_ok() } && kb > 0 { kb.saturating_mul(1024) } else { ram_bytes };

    let gpus = hardware_gpus();

    let arch = if cfg!(target_arch = "aarch64") {
        "64-bit operating system, ARM64-based processor".into()
    } else if cfg!(target_arch = "x86_64") {
        "64-bit operating system, x64-based processor".into()
    } else {
        "32-bit operating system".into()
    };

    let dig = unsafe { GetSystemMetrics(SM_DIGITIZER) };
    let has_touch = (dig & (0x01 | 0x02)) != 0;
    let has_pen = (dig & (0x04 | 0x08)) != 0;

    SystemInfo { device, model, user, cpu, cpu_mhz, ram_installed, ram_bytes, gpus, edition, version, build, installed_on, device_id, product_id, arch, has_touch, has_pen, os }
}

/// Hand memory that was freed, but kept at hand by the heaps, back to the system.
pub fn give_back() {
    use windows::Win32::System::Memory::*;
    use windows::Win32::System::SystemServices::*;
    let how = HEAP_OPTIMIZE_RESOURCES_INFORMATION { Version: HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, Flags: 0 };
    unsafe {
        let _ = HeapSetInformation(None, HeapOptimizeResources, Some(&how as *const _ as _), size_of_val(&how));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_file_that_is_too_long_is_not_read() {
        let p = std::env::temp_dir().join(format!("smooth-read-{}", std::process::id()));
        std::fs::write(&p, "12345").unwrap();
        assert_eq!((super::read_up_to(&p, 5).as_deref(), super::read_up_to(&p, 4)), (Some("12345"), None));
        std::fs::remove_file(&p).unwrap();
        assert_eq!(super::read(&p), None);
    }
    #[test]
    fn knows_the_language_of_windows() {
        let name = super::ui_language();
        assert!(name.len() >= 2 && name.is_ascii(), "{name}");
    }
    #[test]
    fn programs_of_windows_are_where_they_should_be() {
        for f in ["cmd.exe", "taskmgr.exe", "DisplaySwitch.exe", r"WindowsPowerShell\v1.0\powershell.exe"].map(super::system).into_iter().chain([super::explorer()]) {
            assert!(std::path::Path::new(&f).is_absolute() && std::path::Path::new(&f).is_file(), "{f}");
        }
        assert_eq!(super::on_path("cmd.exe").and_then(|p| p.file_name().map(|n| n.to_os_string())), Some("cmd.exe".into()));
        assert_eq!(super::on_path("no-such-program.exe"), None);
    }
    #[test]
    fn sums() {
        assert_eq!(super::sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
