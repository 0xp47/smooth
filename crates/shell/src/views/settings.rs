//! Settings. Each page is a list of rows; every change applies at once.
use super::bar::{limit, utc};
use crate::state::*;
use crate::ui::*;
use smooth_core::config::*;
use smooth_core::date::minutes;
use smooth_core::i18n::{english, percent, plural, tr};
use smooth_core::release::Version;
use smooth_core::search::mentions;
use smooth_core::tasks::Aside;
use smooth_core::usage::seats;
use smooth_core::{rect, Rect};
use std::rc::Rc;

pub const W: f32 = 920.0;
pub const H: f32 = 650.0;
const NAV: f32 = 216.0;
const ROW_PAD: f32 = 16.0;
const ROW_RADIUS: f32 = 14.0;

fn page(p: Page) -> (char, &'static str) {
    match p {
        Page::General => (g::SETTINGS, tr("General")),
        Page::System => (g::SCREEN, tr("System")),
        Page::Look => (g::BRUSH, tr("Appearance")),
        Page::Bar => (g::BAR, tr("Bar")),
        Page::Islands => (g::ISLANDS, tr("Islands")),
        Page::Apps => (g::APPS, tr("Apps and windows")),
        Page::Home => (g::HOME, tr("Home panel")),
        Page::Quick => (g::SLIDERS, tr("Quick settings")),
        Page::Search => (g::SEARCH, tr("Start and search")),
        Page::Alerts => (g::BELL, tr("Notifications")),
        Page::Keys => (g::KEYBOARD, tr("Shortcuts")),
        Page::Dev => (g::CODE, tr("Developer")),
        Page::Feeds => (g::GLOBE, tr("Weather and calendars")),
        Page::Privacy => (g::SHIELD, tr("Privacy")),
        Page::About => (g::INFO, tr("About")),
    }
}

pub fn draw(ui: &mut Ui, p: Page) {
    let c = ui.c;
    let mut a = ui.p.area();
    let mut nav = a.cut_left(NAV).inset(12.0, 14.0);
    let top = nav.cut_top(52.0);
    let name = Some(ui.st.cfg.general.name.trim()).filter(|n| !n.is_empty()).unwrap_or(&ui.st.user);
    let sub = ui.st.system_info.as_ref().map(|i| i.device.as_str()).filter(|s| !s.is_empty()).unwrap_or(smooth_core::APP);
    ui.spot(top, name, 12.0, Act::Open(What::Settings(Page::System)));
    let mut prof = top.inset(6.0, 6.0);
    let pic = prof.cut_left(38.0).center(36.0, 36.0);
    if let Some(b) = ui.st.icon(crate::icons::USER) {
        ui.p.image(&b, pic, 18.0, 1.0);
        ui.p.stroke(pic, 18.0, 1.0, c.rim);
    } else {
        ui.p.fill(pic, 18.0, c.accent);
        let initial: String = name.chars().next().unwrap_or('S').to_uppercase().collect();
        ui.center(&initial, pic, 14.5, 600, c.on_accent);
    }
    prof.cut_left(10.0);
    ui.text(name, prof.cut_top(21.0), 13.5, 600, c.text);
    ui.text(sub, prof, 11.5, 400, c.dim);
    nav.cut_top(6.0);
    ui.field(nav.cut_top(34.0), Field::Find, tr("Find a setting"), Some(g::SEARCH), 13.0);
    nav.cut_top(8.0);
    let step = (nav.h / Page::ALL.len() as f32).min(36.0);
    let finding = finding(ui.st);
    for x in Page::ALL {
        let r = nav.cut_top(step).inset(0.0, 1.0);
        let on = x == p && !finding;
        let (gl, name) = page(x);
        if on {
            ui.out.ring = Some((r, 12.0));
        }
        ui.spot(r, name, 12.0, Act::Open(What::Settings(x))).role = Role::Radio(on);
        let mut q = r.inset(11.0, 0.0);
        ui.p.icon(gl, q.cut_left(18.0), 15.0, if on { c.accent } else { c.dim });
        q.cut_left(11.0);
        ui.text(name, q, 13.0, if on { 600 } else { 400 }, c.text);
        if x == Page::About && ui.st.update.newer().is_some() {
            ui.p.circle(r.right() - 14.0, r.cy(), 3.5, c.accent);
        }
    }
    ui.p.fill(rect(a.x, a.y + 16.0, 1.0, a.h - 32.0), 0.0, c.line);
    let mut a = a.inset(26.0, 16.0);
    let mut head = a.cut_top(42.0);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close).tip = Some(tr("Close").into());
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::MINIMIZE, tr("Minimize"), Act::MinimizeSheet).tip = Some(tr("Minimize").into());
    ui.text(if finding { tr("Find a setting") } else { page(p).1 }, head, 20.0, 600, c.text);
    a.cut_top(8.0);
    // Measure the page by laying it out without painting.
    let h = 1e5 - fill(ui, rect(0.0, 0.0, a.w, 1e5), true, p);
    if finding && h == 0.0 {
        ui.center(tr("Nothing found"), a.center(a.w, 60.0), 13.5, 400, c.dim);
    }
    ui.out.body = Some((a, h + 12.0));
}

pub fn body(ui: &mut Ui, p: Page) {
    let a = ui.p.area();
    fill(ui, a, false, p);
}

/// Whether something is looked for, instead of a page being shown.
pub fn finding(st: &State) -> bool {
    !st.draft(Field::Find).trim().is_empty()
}
/// The rows of a page, or those of all pages that have to do with what is looked for. Returns the height that is left.
fn fill(ui: &mut Ui, a: Rect, dry: bool, p: Page) -> f32 {
    let mut l = List { ui, a, dry, warn: false, lost: None, find: None };
    if !finding(l.ui.st) {
        rows(&mut l, p);
        return l.a.h;
    }
    for p in Page::ALL {
        l.find = Some(Find { page: Some(p), section: "" });
        rows(&mut l, p);
    }
    l.a.h
}

struct List<'u, 'a, 'p> {
    ui: &'u mut Ui<'a, 'p>,
    a: Rect,
    dry: bool,
    /// What the next row says below its title is a warning.
    warn: bool,
    /// The islands without room on the screen the settings are on, once somebody has asked.
    lost: Option<Vec<Island>>,
    /// Set while only the rows are wanted that have to do with what is looked for.
    find: Option<Find>,
}
struct Find {
    /// Whose name goes above the next row; none once it stands there.
    page: Option<Page>,
    section: &'static str,
}

type Pick<'x> = (&'x str, bool, Change);

impl List<'_, '_, '_> {
    fn section(&mut self, s: &'static str) {
        if let Some(f) = &mut self.find {
            f.section = s;
            return;
        }
        self.a.cut_top(8.0);
        let r = self.a.cut_top(28.0);
        if !self.dry {
            self.ui.text(s, r.inset(4.0, 0.0), 12.5, 600, self.ui.c.dim);
        }
    }
    /// Whether this row has to do with what is looked for. Above the first one of a page goes the name of the page.
    fn wanted(&mut self, title: &str, sub: &str) -> bool {
        let Some(f) = &mut self.find else { return true };
        // Those who read about a setting in English find it in every language.
        let texts = [title, sub, f.section].map(|t| [t, english(t).unwrap_or("")]).concat();
        if !mentions(self.ui.st.draft(Field::Find), &texts) {
            return false;
        }
        if let Some(p) = f.page.take() {
            self.a.cut_top(8.0);
            let r = self.a.cut_top(28.0);
            if !self.dry {
                let (name, c) = (page(p).1, self.ui.c);
                let w = self.ui.p.measure(name, 12.5, 600) + 30.0;
                let r = rect(r.x - 4.0, r.y, w, r.h);
                self.ui.spot(r, name, 9.0, Act::Open(What::Settings(p)));
                self.ui.text(name, r.inset(8.0, 0.0), 12.5, 600, c.dim);
                self.ui.p.icon(g::RIGHT, rect(r.right() - 20.0, r.y, 12.0, r.h), 9.0, c.dim);
            }
        }
        true
    }
    /// Inline controls use the padded content area. A switch uses the entire card.
    fn row(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        self.card(title, sub, ctl).map(|r| r.inset(ROW_PAD, 0.0))
    }
    fn card(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        let warn = std::mem::take(&mut self.warn);
        if !self.wanted(title, sub) {
            return None;
        }
        // Away from its page a row says where it belongs. There is a network island and a symbol for the network.
        let sub = self.find.as_ref().filter(|_| sub.is_empty()).map_or(sub, |f| f.section);
        let r = self.a.cut_top(if sub.is_empty() { 50.0 } else { 62.0 }).inset(0.0, 3.0);
        if self.dry {
            return None;
        }
        let c = self.ui.c;
        self.ui.p.fill(r, ROW_RADIUS, c.card);
        let q = r.inset(ROW_PAD, 0.0);
        let w = q.w - ctl - 14.0;
        if sub.is_empty() {
            self.ui.text(title, rect(q.x, q.y, w, q.h), 13.5, 400, c.text);
        } else {
            self.ui.text(title, rect(q.x, q.y + 9.0, w, 20.0), 13.5, 400, c.text);
            self.ui.text(sub, rect(q.x, q.y + 29.0, w, 18.0), 12.0, 400, if warn { c.warn } else { c.faint });
        }
        Some(r)
    }
    /// What to say about an island on the screen the settings are on: nothing, or that it has no room there.
    fn room(&mut self, i: Island) -> &'static str {
        let ui = &self.ui;
        self.warn = self.lost.get_or_insert_with(|| crate::layout::no_room(ui.st, ui.p.shared(), ui.ctx)).contains(&i);
        if self.warn {
            tr("Not enough room on this screen")
        } else {
            ""
        }
    }
    fn toggle(&mut self, title: &str, sub: &str, on: bool, f: fn(&mut Config)) {
        self.switch(title, sub, on, Act::Set(Rc::new(f)));
    }
    fn switch(&mut self, title: &str, sub: &str, on: bool, act: Act) {
        if let Some(r) = self.card(title, sub, 44.0) {
            self.ui.toggle(r, ROW_PAD, ROW_RADIUS, on, title, act);
        }
    }
    fn pick(&mut self, title: &str, sub: &str, items: &[Pick]) {
        self.choose(title, sub, &items.iter().map(|(l, on, f)| (l.to_string(), *on, Act::Set(f.clone()))).collect::<Vec<_>>());
    }
    fn choose(&mut self, title: &str, sub: &str, items: &[(String, bool, Act)]) {
        let w = items.iter().map(|i| self.ui.p.measure(&i.0, 12.5, 600)).fold(0.0, f32::max) + 26.0;
        let w = (w * items.len() as f32).min((self.a.w - 2.0 * ROW_PAD) * 0.62);
        let Some(q) = self.row(title, sub, w) else { return };
        let r = rect(q.right() - w, q.cy() - 17.0, w, 34.0);
        let from = self.ui.out.spots.len();
        self.ui.segments(r, items);
        // Whoever cannot see the row hears which one it is.
        self.ui.out.spots[from..].iter_mut().for_each(|s| s.detail = title.into());
    }
    /// A choice among many, which opens as a menu under the pointer.
    fn select(&mut self, title: &str, sub: &str, label: &str, widest: f32, menu: Menu) {
        let w = (widest + 68.0).min((self.a.w - 2.0 * ROW_PAD) * 0.5);
        let Some(q) = self.row(title, sub, w) else { return };
        let r = rect(q.right() - w, q.cy() - 16.0, w, 32.0);
        self.ui.p.icon(g::DOWN, rect(r.right() - 30.0, r.y, 20.0, r.h), 12.0, self.ui.c.dim);
        self.ui.button(r.inset(0.0, 0.0), None, label, Kind::Normal, Act::Open(What::Menu(menu))).detail = title.into();
    }
    /// A slider with the number it stands for.
    fn amount(&mut self, title: &str, label: &str, at: f32, slide: Slide) {
        let Some(q) = self.row(title, "", 250.0) else { return };
        self.ui.slider(rect(q.right() - 198.0, q.cy() - 14.0, 132.0, 28.0), at, None, title, slide);
        let color = self.ui.c.text;
        self.ui.right(label, rect(q.right() - 58.0, q.y, 58.0, q.h), 12.5, 400, color);
    }
    fn button(&mut self, title: &str, sub: &str, label: &str, act: Act) {
        let w = self.ui.p.measure(label, 13.0, 600) + 32.0;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.button(rect(q.right() - w, q.cy() - 16.0, w, 32.0), None, label, Kind::Normal, act).detail =
                [title, sub].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
        }
    }
    fn field(&mut self, title: &str, sub: &str, f: Field, hint: &str) {
        let w = (self.a.w - 2.0 * ROW_PAD) * 0.36;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.field(rect(q.right() - w, q.cy() - 17.0, w, 34.0), f, hint, None, 13.0);
            if let Some(s) = self.ui.out.spots.last_mut() {
                s.detail = title.into();
            }
        }
    }
    fn note(&mut self, s: &str) {
        if self.find.is_some() {
            return;
        }
        let w = self.a.w - 8.0;
        let h = self.ui.p.shared().measure(s, 12.5, 400, Some(w)).1;
        let r = self.a.cut_top(h + 12.0);
        if !self.dry {
            self.ui.para(s, rect(r.x + 4.0, r.y + 4.0, w, h), 12.5, self.ui.c.dim);
        }
    }
}

macro_rules! picks {
    ($cur:expr, $a:ident . $b:ident; $($label:expr => $val:expr),+ $(,)?) => {
        &[$(($label, $cur == $val, Rc::new(|c: &mut Config| c.$a.$b = $val) as Change)),+]
    };
}

/// A way to show the date is called what it looks like today.
pub fn date_name(st: &State, d: DateShows) -> String {
    if d == DateShows::Off {
        tr("Off").into()
    } else {
        st.bar_date(d)
    }
}
pub fn island_name(i: Island) -> &'static str {
    match i {
        Island::Status => tr("Clock and status"),
        Island::Tray => tr("Tray icons"),
        Island::Pill => tr("Pill"),
        Island::Apps => tr("Apps"),
        Island::Memory => tr("Memory"),
        Island::Cpu => tr("Processor"),
        Island::Disk => tr("Disks"),
        Island::Network => tr("Network"),
        Island::Ai => tr("AI limits"),
        Island::Github => "GitHub",
        Island::ScreenTime => tr("Screen time"),
        Island::Wallpaper => tr("Wallpaper"),
        Island::ShowDesktop => tr("Show desktop"),
    }
}

fn rows(l: &mut List, p: Page) {
    match p {
        Page::General => general(l),
        Page::System => system(l),
        Page::Look => look(l),
        Page::Bar => bar(l),
        Page::Islands => islands(l),
        Page::Apps => apps(l),
        Page::Home => home(l),
        Page::Quick => quick(l),
        Page::Search => search(l),
        Page::Alerts => alerts(l),
        Page::Keys => keys(l),
        Page::Dev => dev(l),
        Page::Feeds => feeds(l),
        Page::Privacy => privacy(l),
        Page::About => about(l),
    }
}

fn general(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("Basics"));
    let all = smooth_core::i18n::locales();
    let label = smooth_core::i18n::find(&cfg.general.language).map_or(tr("Auto"), |l| l.name());
    let widest = all.iter().map(|l| l.name()).chain([tr("Auto")]).map(|n| l.ui.p.measure(n, 13.0, 600)).fold(0.0, f32::max);
    l.select(tr("Language"), "", label, widest, Menu::Language);
    l.field(tr("What to call you"), "", Field::Name, st.user.split(' ').next().unwrap_or(""));
    let size = st.size.unwrap_or(cfg.general.size);
    l.amount(tr("Size"), &format!("{size}%"), (size - General::SIZE_MIN) / (General::SIZE_MAX - General::SIZE_MIN), Slide::Size);
    l.pick(tr("Clock"), "", picks!(cfg.general.clock, general.clock; tr("Automatic") => Clock::Auto, tr("24 h") => Clock::H24, tr("12 h") => Clock::H12));
    l.toggle(tr("Week starts on Monday"), "", cfg.general.week_starts_monday, |c| c.general.week_starts_monday ^= true);
    l.section("Windows");
    if !st.installed {
        l.button(tr("Install Smooth"), tr("Copies it to your programs and adds it to Start and to Installed apps"), tr("Install"), Act::Install);
    }
    l.switch(tr("Start with Windows"), "", st.autostart, Act::Autostart(!st.autostart));
    l.toggle(tr("Replace the taskbar"), tr("The Windows taskbar hides while this runs"), cfg.general.replace_taskbar, |c| c.general.replace_taskbar ^= true);
    l.toggle(tr("Step aside for games"), tr("Hides the bar in full-screen games. Win and Alt+Tab follow your shortcut settings"), cfg.games.step_aside, |c| c.games.step_aside ^= true);
}

fn format_vram(vram: u64) -> String {
    if vram >= (900u64 << 20) {
        format!("{} GB", ((vram as f64) / (1u64 << 30) as f64).round().max(1.0) as u64)
    } else if vram > 0 {
        format!("{} MB", (vram >> 20).max(1))
    } else {
        String::new()
    }
}

fn format_ram(n: u64) -> String {
    format!("{:.1} GB", n as f64 / (1u64 << 30) as f64)
}

fn format_storage(n: u64) -> String {
    if n >= (1u64 << 40) {
        format!("{:.1} TB", n as f64 / (1u64 << 40) as f64)
    } else if n >= (1u64 << 30) {
        format!("{} GB", (n as f64 / (1u64 << 30) as f64).round() as u64)
    } else {
        bytes(n)
    }
}

fn system(l: &mut List) {
    let st = l.ui.st;
    let c = l.ui.c;
    let info = st.system_info.as_ref();

    // Fixed-drive storage totals (prefer File Manager drives, fall back to live disk stats).
    let (stor_total, stor_used) = if !st.files.drives.is_empty() {
        let fixed = st.files.drives.iter().filter(|d| d.kind == smooth_core::files::DriveKind::Fixed);
        (fixed.clone().map(|d| d.total).sum::<u64>(), fixed.map(|d| d.used).sum::<u64>())
    } else {
        let tot: u64 = st.stats.disks.iter().map(|d| d.total).sum();
        let free: u64 = st.stats.disks.iter().map(|d| d.free).sum();
        (tot, tot.saturating_sub(free))
    };
    let stor_ratio = if stor_total > 0 { (stor_used as f32 / stor_total as f32).clamp(0.0, 1.0) } else { 0.0 };

    let device_name = info.map(|i| i.device.as_str()).filter(|s| !s.is_empty()).unwrap_or("—");
    let model_name = info.map(|i| i.model.as_str()).unwrap_or("");
    let cpu_name = info.map(|i| i.cpu.as_str()).filter(|s| !s.is_empty()).unwrap_or("—");
    let cpu_ghz = info.filter(|i| i.cpu_mhz > 0).map(|i| format!("{:.2} GHz", i.cpu_mhz as f64 / 1000.0)).unwrap_or_default();
    let cpu_full = if cpu_ghz.is_empty() { cpu_name.to_owned() } else { format!("{cpu_name} ({cpu_ghz})") };

    let ram_inst = info.map(|i| i.ram_installed).filter(|&b| b > 0).unwrap_or(st.stats.mem_total);
    let ram_use = info.map(|i| i.ram_bytes).filter(|&b| b > 0).unwrap_or(ram_inst);
    let ram_hero = if ram_inst > 0 { format_ram(ram_inst) } else { "—".into() };
    let ram_sub = if ram_use > 0 && ram_inst > 0 && ram_use + (128 << 20) < ram_inst { tr("{} usable").replace("{}", &format_ram(ram_use)) } else { String::new() };
    let ram_full = if ram_sub.is_empty() { ram_hero.clone() } else { format!("{ram_hero} ({ram_sub})") };

    let gpus = info.map(|i| i.gpus.as_slice()).unwrap_or(&[]);
    let top_gpu = gpus.first();
    let gpu_vram = top_gpu.map(|(_, v)| format_vram(*v)).unwrap_or_default();
    let gpu_hero = if !gpu_vram.is_empty() { gpu_vram.clone() } else { top_gpu.map(|(n, _)| n.clone()).unwrap_or_else(|| "—".into()) };
    let gpu_sub = if gpus.len() > 1 { tr("Multiple GPUs installed").to_owned() } else { top_gpu.map(|(n, _)| n.clone()).unwrap_or_default() };
    let gpu_full = if gpus.is_empty() {
        "—".into()
    } else {
        gpus.iter()
            .map(|(n, v)| {
                let vr = format_vram(*v);
                if vr.is_empty() {
                    n.clone()
                } else {
                    format!("{n} ({vr})")
                }
            })
            .collect::<Vec<_>>()
            .join(" · ")
    };

    let touch_str = match info {
        Some(i) if i.has_pen && i.has_touch => tr("Pen and touch support"),
        Some(i) if i.has_touch => tr("Touch support"),
        _ => tr("No pen or touch input"),
    };

    let device_rows: Vec<(&'static str, String)> = [
        (tr("Device name"), device_name.to_owned()),
        (tr("Processor"), cpu_full.clone()),
        (tr("Installed RAM"), ram_full.clone()),
        (tr("Graphics Card"), gpu_full.clone()),
        (tr("Device ID"), info.map(|i| i.device_id.clone()).unwrap_or_default()),
        (tr("Product ID"), info.map(|i| i.product_id.clone()).unwrap_or_default()),
        (tr("System type"), info.map(|i| i.arch.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| "64-bit operating system, x64-based processor".into())),
        (tr("Pen and touch"), touch_str.to_owned()),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty())
    .collect();

    let win_rows: Vec<(&'static str, String)> = [
        (tr("Edition"), info.map(|i| i.edition.clone()).unwrap_or_default()),
        (tr("Version"), info.map(|i| i.version.clone()).unwrap_or_default()),
        (tr("OS build"), info.map(|i| i.build.clone()).unwrap_or_default()),
        (tr("Installed on"), info.map(|i| i.installed_on.clone()).unwrap_or_default()),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty())
    .collect();

    if l.find.is_none() {
        // 1. Four Hero Hardware Cards (Storage, Graphics Card, Installed RAM, Processor).
        let cards_row = l.a.cut_top(114.0);
        if !l.dry {
            let cols = cards_row.columns(4, 8.0);

            // Card 1: Storage
            let r = cols[0];
            l.ui.p.fill(r, ROW_RADIUS, c.card);
            l.ui.p.stroke(r, ROW_RADIUS, 1.0, c.line);
            l.ui.spot(r, tr("Storage"), ROW_RADIUS, Act::FilesNav(smooth_core::files::Location::ThisPc));
            let mut q = r.inset(12.0, 10.0);
            let mut hd = q.cut_top(18.0);
            l.ui.p.icon(g::DISK, hd.cut_left(16.0), 12.5, c.accent);
            hd.cut_left(6.0);
            l.ui.text(tr("Storage"), hd, 11.5, 400, c.dim);
            q.cut_top(6.0);
            let stor_main = if stor_total > 0 { format_storage(stor_total) } else { "—".into() };
            l.ui.text(&stor_main, q.cut_top(24.0), 17.5, 600, c.text);
            q.cut_top(8.0);
            let bar = q.cut_top(4.0);
            l.ui.p.fill(bar, 2.0, c.track);
            if stor_ratio > 0.0 {
                let col = if stor_ratio > 0.9 {
                    c.bad
                } else if stor_ratio > 0.8 {
                    c.warn
                } else {
                    c.accent
                };
                l.ui.p.fill(rect(bar.x, bar.y, (bar.w * stor_ratio).max(6.0), bar.h), 2.0, col);
            }
            let stor_sub = if stor_total > 0 { tr("{} of {} used").replacen("{}", &format_storage(stor_used), 1).replacen("{}", &format_storage(stor_total), 1) } else { String::new() };
            l.ui.text(&stor_sub, q.cut_bottom(16.0), 10.5, 400, c.faint);

            // Card 2: Graphics Card
            let r = cols[1];
            l.ui.p.fill(r, ROW_RADIUS, c.card);
            l.ui.p.stroke(r, ROW_RADIUS, 1.0, c.line);
            l.ui.spot(r, tr("Graphics Card"), ROW_RADIUS, Act::Copy(gpu_full.clone()));
            let mut q = r.inset(12.0, 10.0);
            let mut hd = q.cut_top(18.0);
            l.ui.p.icon(g::SCREEN, hd.cut_left(16.0), 12.5, c.accent);
            hd.cut_left(6.0);
            l.ui.text(tr("Graphics Card"), hd, 11.5, 400, c.dim);
            q.cut_top(6.0);
            if !gpu_vram.is_empty() {
                l.ui.text(&gpu_hero, q.cut_top(24.0), 17.5, 600, c.text);
            } else {
                l.ui.p.text(&gpu_hero, q.cut_top(42.0), smooth_compose::TextStyle { size: 12.5, weight: 600, align: smooth_compose::Align::Left, color: c.text, wrap: true });
            }
            l.ui.text(&gpu_sub, q.cut_bottom(16.0), 10.5, 400, c.faint);

            // Card 3: Installed RAM
            let r = cols[2];
            l.ui.p.fill(r, ROW_RADIUS, c.card);
            l.ui.p.stroke(r, ROW_RADIUS, 1.0, c.line);
            l.ui.spot(r, tr("Installed RAM"), ROW_RADIUS, Act::Copy(ram_full.clone()));
            let mut q = r.inset(12.0, 10.0);
            let mut hd = q.cut_top(18.0);
            l.ui.p.icon(g::MEMORY, hd.cut_left(16.0), 12.5, c.accent);
            hd.cut_left(6.0);
            l.ui.text(tr("Installed RAM"), hd, 11.5, 400, c.dim);
            q.cut_top(6.0);
            l.ui.text(&ram_hero, q.cut_top(24.0), 17.5, 600, c.text);
            l.ui.text(&ram_sub, q.cut_bottom(16.0), 10.5, 400, c.faint);

            // Card 4: Processor
            let r = cols[3];
            l.ui.p.fill(r, ROW_RADIUS, c.card);
            l.ui.p.stroke(r, ROW_RADIUS, 1.0, c.line);
            l.ui.spot(r, tr("Processor"), ROW_RADIUS, Act::Copy(cpu_full.clone()));
            let mut q = r.inset(12.0, 10.0);
            let mut hd = q.cut_top(18.0);
            l.ui.p.icon(g::CPU, hd.cut_left(16.0), 12.5, c.accent);
            hd.cut_left(6.0);
            l.ui.text(tr("Processor"), hd, 11.5, 400, c.dim);
            q.cut_top(5.0);
            l.ui.p.text(cpu_name, q.cut_top(48.0), smooth_compose::TextStyle { size: 12.0, weight: 600, align: smooth_compose::Align::Left, color: c.text, wrap: true });
            l.ui.text(&cpu_ghz, q.cut_bottom(16.0), 10.5, 400, c.faint);
        }
        l.a.cut_top(10.0);

        // 2. PC Identity Banner Card.
        let banner = l.a.cut_top(64.0);
        if !l.dry {
            l.ui.p.fill(banner, ROW_RADIUS, c.card);
            l.ui.p.stroke(banner, ROW_RADIUS, 1.0, c.line);
            let mut bq = banner.inset(16.0, 10.0);
            let badge = bq.cut_left(42.0).center(40.0, 40.0);
            l.ui.p.fill(badge, 11.0, c.track);
            l.ui.p.icon(g::SCREEN, badge, 20.0, c.accent);
            bq.cut_left(12.0);
            let ren_label = tr("Rename this PC");
            let ren_w = l.ui.p.measure(ren_label, 12.5, 600) + 28.0;
            let ren_r = bq.cut_right(ren_w).center(ren_w, 32.0);
            l.ui.button(ren_r, None, ren_label, Kind::Normal, Act::Url(smooth_platform::util::system("SystemPropertiesComputerName.exe")));
            bq.cut_right(12.0);
            if model_name.is_empty() {
                l.ui.text(device_name, bq, 15.0, 600, c.text);
            } else {
                l.ui.text(device_name, bq.cut_top(24.0), 15.0, 600, c.text);
                l.ui.text(model_name, bq, 12.0, 400, c.dim);
            }
        }
        l.a.cut_top(10.0);

        // 3. Device specifications card.
        let dev_h = 44.0 + 1.0 + 8.0 + device_rows.len() as f32 * 28.0 + 10.0 + 1.0 + 40.0 + 8.0;
        let dev_card = l.a.cut_top(dev_h);
        if !l.dry {
            l.ui.p.fill(dev_card, ROW_RADIUS, c.card);
            l.ui.p.stroke(dev_card, ROW_RADIUS, 1.0, c.line);
            let mut dq = dev_card.inset(16.0, 4.0);
            let mut hdr = dq.cut_top(40.0);
            l.ui.p.icon(g::INFO, hdr.cut_left(20.0), 15.0, c.accent);
            hdr.cut_left(10.0);
            let copy_all: String = device_rows.iter().map(|(k, v)| format!("{k}\t{v}")).collect::<Vec<_>>().join("\n");
            let cw = l.ui.p.measure(tr("Copy"), 12.5, 600) + 26.0;
            let cr = hdr.cut_right(cw).center(cw, 28.0);
            l.ui.button(cr, None, tr("Copy"), Kind::Normal, Act::Copy(copy_all));
            l.ui.text(tr("Device specifications"), hdr, 13.5, 600, c.text);

            l.ui.p.fill(rect(dq.x, dq.y, dq.w, 1.0), 0.0, c.line);
            dq.cut_top(9.0);
            for (label, val) in &device_rows {
                let row = dq.cut_top(28.0);
                l.ui.spot(row.inset(-6.0, 0.0), label, 8.0, Act::Copy(val.clone())).tip = Some(tr("Copy").into());
                let mut rq = row;
                l.ui.text(label, rq.cut_left(148.0), 12.5, 400, c.dim);
                l.ui.text(val, rq, 12.5, 400, c.text);
            }
            dq.cut_top(10.0);
            l.ui.p.fill(rect(dq.x, dq.y, dq.w, 1.0), 0.0, c.line);
            dq.cut_top(4.0);
            let mut rel = dq.cut_top(36.0);
            let rel_lbl = tr("Related links");
            let rlw = l.ui.p.measure(rel_lbl, 12.0, 600) + 14.0;
            l.ui.text(rel_lbl, rel.cut_left(rlw), 12.0, 600, c.dim);
            for (lbl, act) in [
                (tr("Display settings"), Act::OpenDisplaySettings),
                (tr("System protection"), Act::Url(smooth_platform::util::system("SystemPropertiesProtection.exe"))),
                (tr("Advanced system settings"), Act::Url(smooth_platform::util::system("SystemPropertiesAdvanced.exe"))),
            ] {
                let lw = l.ui.p.measure(lbl, 12.0, 600) + 18.0;
                if rel.w < lw {
                    break;
                }
                let lr = rel.cut_left(lw).center(lw, 28.0);
                l.ui.spot(lr, lbl, 8.0, act);
                l.ui.center(lbl, lr, 12.0, 600, c.accent);
                rel.cut_left(4.0);
            }
        }
        l.a.cut_top(10.0);

        // 4. Windows specifications card.
        if !win_rows.is_empty() {
            let win_h = 44.0 + 1.0 + 8.0 + win_rows.len() as f32 * 28.0 + 10.0;
            let win_card = l.a.cut_top(win_h);
            if !l.dry {
                l.ui.p.fill(win_card, ROW_RADIUS, c.card);
                l.ui.p.stroke(win_card, ROW_RADIUS, 1.0, c.line);
                let mut wq = win_card.inset(16.0, 4.0);
                let mut hdr = wq.cut_top(40.0);
                l.ui.p.icon(g::APPS, hdr.cut_left(20.0), 15.0, c.accent);
                hdr.cut_left(10.0);
                let copy_win: String = win_rows.iter().map(|(k, v)| format!("{k}\t{v}")).collect::<Vec<_>>().join("\n");
                let cw = l.ui.p.measure(tr("Copy"), 12.5, 600) + 26.0;
                let cr = hdr.cut_right(cw).center(cw, 28.0);
                l.ui.button(cr, None, tr("Copy"), Kind::Normal, Act::Copy(copy_win));
                l.ui.text(tr("Windows specifications"), hdr, 13.5, 600, c.text);

                l.ui.p.fill(rect(wq.x, wq.y, wq.w, 1.0), 0.0, c.line);
                wq.cut_top(9.0);
                for (label, val) in &win_rows {
                    let row = wq.cut_top(28.0);
                    l.ui.spot(row.inset(-6.0, 0.0), label, 8.0, Act::Copy(val.clone())).tip = Some(tr("Copy").into());
                    let mut rq = row;
                    l.ui.text(label, rq.cut_left(148.0), 12.5, 400, c.dim);
                    l.ui.text(val, rq, 12.5, 400, c.text);
                }
            }
            l.a.cut_top(6.0);
        }
    }

    // 5. Quick System Controls (also searchable via "Find a setting").
    l.section(tr("Quick settings"));
    l.button(tr("Display settings"), "", tr("Open"), Act::OpenDisplaySettings);
    l.button(tr("Storage"), "", tr("Open"), Act::FilesNav(smooth_core::files::Location::ThisPc));
    l.button(tr("Sound"), "", tr("Open"), Act::Open(What::Quick(Quick::Sound)));
    l.button(tr("Bluetooth and devices"), "", tr("Open"), Act::Open(What::Quick(Quick::Bluetooth)));
    l.button(tr("Network and internet"), "", tr("Open"), Act::Open(What::Quick(Quick::Wifi)));
    l.button(tr("Power"), "", tr("Open"), Act::Open(What::Quick(Quick::Power)));
    l.button(tr("Windows Update"), "", tr("Open"), Act::Url("ms-settings:windowsupdate".into()));
    l.button(tr("Windows settings"), "", tr("Open"), Act::Url("ms-settings:".into()));
}

fn look(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("Glass"));
    l.pick(tr("Theme"), "", picks!(cfg.look.theme, look.theme; tr("Dark") => Theme::Dark, tr("Light") => Theme::Light, tr("Like Windows") => Theme::Auto));
    l.pick(
        tr("Background"),
        tr("Live blurs what is behind; wallpaper costs less"),
        picks!(cfg.look.glass, look.glass; tr("Live") => Glass::Live, tr("Wallpaper") => Glass::Wallpaper, tr("Solid") => Glass::Solid),
    );
    if let Some(q) = l.row(tr("Tint"), tr("How strongly the glass is coloured"), 230.0) {
        let r = rect(q.right() - 220.0, q.cy() - 15.0, 220.0, 30.0);
        l.ui.slider(r, (cfg.look.tint - 0.3) / 0.65, None, tr("Tint"), Slide::Tint);
    }
    accent(l);
    if smooth_platform::util::win11() {
        l.toggle(tr("Style app windows"), tr("Match open windows to Smooth's glass theme and accent border"), cfg.look.style_windows, |c| c.look.style_windows ^= true);
    }
    l.field(tr("Typeface"), tr("Name of an installed font; empty for the system one"), Field::Font, "Segoe UI");
    l.section(tr("Motion"));
    l.pick(tr("Character"), "", picks!(cfg.look.style, look.style; tr("Springy") => MotionStyle::Springy, tr("Calm") => MotionStyle::Calm));
    l.pick(tr("Speed"), "", picks!(cfg.look.speed, look.speed; tr("Relaxed") => MotionSpeed::Relaxed, tr("Normal") => MotionSpeed::Normal, tr("Snappy") => MotionSpeed::Snappy));
    l.toggle(tr("Scroll long titles"), "", cfg.look.marquee, |c| c.look.marquee ^= true);
    l.toggle(tr("Colour from the album cover"), "", cfg.look.album_colour, |c| c.look.album_colour ^= true);
    if !st.look.animations {
        l.note(tr("Animation effects are switched off in Windows, so everything appears at once here too."));
    }
}

/// The choice of the screen that the rest of the page is about, if it is one alone. What is looked for is found among the
/// settings for all of them.
fn only(l: &mut List) -> Option<String> {
    let st = l.ui.st;
    if st.choice().is_empty() {
        return None;
    }
    let widest = st.choice().iter().map(|d| d.name.as_str()).chain([tr("All screens")]).map(|n| l.ui.p.measure(n, 13.0, 600)).fold(0.0, f32::max);
    l.select(tr("Settings for"), "", st.only().map_or(tr("All screens"), |d| &d.name), widest, Menu::Screens);
    st.only().filter(|_| l.find.is_none()).map(|d| d.key.clone())
}
/// Whether that screen has a bar. Returns what it is now.
fn has_bar(l: &mut List, key: &str) -> bool {
    let st = l.ui.st;
    let all: Vec<String> = st.displays.iter().map(|d| d.key.clone()).collect();
    let bars = st.cfg.bar.bars(&all.iter().map(|k| k.as_str()).collect::<Vec<_>>());
    let on = bars.iter().any(|n| all[*n] == key);
    let screen = key.to_owned();
    let toggle = Act::Set(Rc::new(move |c| c.bar.toggle_screen(&screen, &all.iter().map(|k| k.as_str()).collect::<Vec<_>>())));
    l.switch(tr("Bar on this screen"), if on && bars.len() == 1 { tr("One screen always keeps its bar") } else { "" }, on, toggle);
    on
}
fn hiding(l: &mut List, now: Hide, set: impl Fn(Hide) -> Change) {
    let items = [(tr("Never"), Hide::Never), (tr("When in the way"), Hide::Covered), (tr("Always"), Hide::Always)];
    l.pick(tr("Hide by itself"), tr("Touch the screen edge to bring it back"), &items.map(|(name, h)| (name, now == h, set(h))));
}
fn hiding_note(l: &mut List, now: Hide) {
    match now {
        Hide::Never => {}
        Hide::Covered => l.note(tr("The bar leaves while a window reaches it. The pill still comes out for notifications, codes and the volume.")),
        Hide::Always => l.note(tr("The pill still comes out for notifications, codes and the volume.")),
    }
}

fn bar(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    if let Some(key) = only(l) {
        if has_bar(l, &key) {
            let (now, all) = (cfg.bar.hide_on(&key), cfg.bar.hide);
            // What is like on the other screens goes on following them.
            hiding(l, now, |h| {
                let key = key.clone();
                Rc::new(move |c: &mut Config| c.bar.on_screen(&key, |s| s.hide = (h != all).then_some(h)))
            });
            hiding_note(l, now);
        }
        return;
    }
    l.section(tr("Position"));
    l.pick(tr("Place on the screen"), "", picks!(cfg.bar.edge, bar.edge; tr("Bottom") => Edge::Bottom, tr("Top") => Edge::Top));
    l.amount(tr("Distance from the edge"), &format!("{} px", cfg.bar.distance as u32), cfg.bar.distance / Bar::DISTANCE_MAX, Slide::Distance);
    l.toggle(tr("On every screen"), "", cfg.bar.all_screens, |c| c.bar.all_screens ^= true);
    if cfg.bar.all_screens {
        l.pick(
            tr("Open apps"),
            tr("On the bar of each screen"),
            picks!(cfg.bar.apps_on, bar.apps_on; tr("All") => AppsOn::Everywhere, tr("All on main") => AppsOn::MainAndOwn, tr("Only its own") => AppsOn::Own),
        );
    }
    hiding(l, cfg.bar.hide, |h| Rc::new(move |c: &mut Config| c.bar.hide = h));
    if cfg.bar.hide == Hide::Never {
        l.toggle(tr("Keep space for the bar"), tr("Maximised windows end above it"), cfg.bar.reserve_space, |c| c.bar.reserve_space ^= true);
    }
    hiding_note(l, cfg.bar.hide);
    if cfg.bar.hide != Hide::Never || st.choice().iter().any(|d| cfg.bar.hide_on(&d.key) != Hide::Never) {
        l.toggle(tr("Thin line while hidden"), tr("Shows where the bar comes out, and turns amber when a program wants you"), cfg.bar.line, |c| c.bar.line ^= true);
    }
    l.section(tr("Layout"));
    let layout = |to: Layout| -> Change { Rc::new(move |c: &mut Config| c.bar.arrange(to)) };
    let now = cfg.bar.layout();
    l.pick(tr("Islands"), "", &[(tr("Middle"), Layout::Middle), (tr("As in Windows"), Layout::Windows)].map(|(name, to)| (name, now == Some(to), layout(to))));
    l.pick(
        tr("Background behind the bar"),
        tr("One strip of glass from side to side"),
        picks!(cfg.bar.backing, bar.backing; tr("Off") => Backing::Off, tr("When maximised") => Backing::Filled, tr("Always") => Backing::Always),
    );
    l.toggle(tr("Lock the layout"), tr("Islands and apps stay where they are"), cfg.bar.locked, |c| c.bar.locked ^= true);
    l.button(tr("Reset the layout"), tr("The islands you see at the start come back to their places"), tr("Reset"), Act::Set(Rc::new(|c| c.bar.reset_layout())));
    l.toggle(tr("Floating panels"), tr("Open panels without moving the icons on the bar"), cfg.bar.floating_panels, |c| c.bar.floating_panels ^= true);
}

fn islands(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    if let Some(key) = only(l) {
        if !has_bar(l, &key) {
            return;
        }
        l.section(tr("On the bar of this screen"));
        for i in cfg.bar.islands().filter(|i| *i != Island::Pill && (*i != Island::Tray || !cfg.bar.tray_pins.is_empty())) {
            let (on, key) = (cfg.bar.is_on(i, &key), key.clone());
            let act = Act::Set(Rc::new(move |c: &mut Config| {
                c.bar.on_screen(&key, |s| {
                    s.without.retain(|x| *x != i);
                    s.without.extend(on.then_some(i));
                })
            }));
            let here = st.only().is_some_and(|d| d.monitor == l.ui.ctx.monitor);
            let sub = if here { l.room(i) } else { "" };
            l.switch(island_name(i), sub, on, act);
        }
        return;
    }
    l.section(tr("On the bar"));
    if !cfg.bar.locked {
        l.note(tr("Drag islands along the bar to arrange them."));
    }
    for i in Island::ALL.iter().copied() {
        let now = cfg.bar.zone(i);
        let places = [(tr("Off"), None), (tr("Left"), Some(Zone::Left)), (tr("Middle"), Some(Zone::Middle)), (tr("Right"), Some(Zone::Right))];
        // The tray is there as soon as something is pinned to it.
        let places = places.iter().filter(|p| p.1.is_some() || !i.fixed() && i != Island::Tray);
        let places: Vec<_> = places
            .map(|(name, z)| {
                (*name, now == *z, {
                    let z = *z;
                    Rc::new(move |c: &mut Config| c.bar.put(i, z)) as Change
                })
            })
            .collect();
        match i {
            Island::Tray if cfg.bar.tray_pins.is_empty() => {}
            _ => {
                let sub = l.room(i);
                l.pick(island_name(i), sub, &places)
            }
        }
        if i == Island::Disk && now.is_some() {
            l.pick(tr("On the disk island"), "", picks!(cfg.bar.disk, bar.disk; tr("Free space") => DiskShows::Free, tr("Activity") => DiskShows::Activity));
        }
    }
    l.button(tr("Tray icons"), "", tr("Choose"), Act::Open(What::Quick(Quick::Tray)));
    l.section(island_name(Island::Status));
    let symbol = |l: &mut List, name: &str, s: Symbol| {
        let on = cfg.status.shows(s);
        l.switch(name, "", on, Act::Set(Rc::new(move |c| c.status.show(s, !on))));
    };
    let clock = cfg.status.shows(Symbol::Clock);
    symbol(l, tr("Clock"), Symbol::Clock);
    if clock {
        l.toggle(tr("Show seconds"), "", cfg.status.seconds, |c| c.status.seconds ^= true);
    }
    let widest = DateShows::ALL.iter().map(|d| l.ui.p.measure(&date_name(st, *d), 13.0, 600)).fold(0.0, f32::max);
    l.select(tr("Date"), "", &date_name(st, cfg.status.date), widest, Menu::Date);
    if clock && cfg.status.date != DateShows::Off {
        l.toggle(tr("Date below the time"), "", cfg.status.two_lines, |c| c.status.two_lines ^= true);
    }
    if cfg.weather.town.is_some() {
        symbol(l, tr("Weather"), Symbol::Weather);
    }
    symbol(l, tr("Network"), Symbol::Network);
    symbol(l, tr("Sound"), Symbol::Sound);
    if st.battery.is_some() {
        symbol(l, tr("Battery"), Symbol::Battery);
        if cfg.status.shows(Symbol::Battery) {
            l.pick(
                tr("Battery percentage"),
                &tr("Low is {} or less").replace("{}", &percent(Status::LOW)),
                picks!(cfg.status.battery_percent, status.battery_percent; tr("Always") => Percentage::Always, tr("When low") => Percentage::Low, tr("Never") => Percentage::Never),
            );
        }
    }
    if st.net.bluetooth.is_some() {
        l.toggle(tr("Batteries of devices"), tr("A small ring for each one that is connected over Bluetooth"), cfg.status.devices, |c| c.status.devices ^= true);
    }
    if !super::bar::opens_quick(st) {
        l.note(tr("Right-click the bar to open the quick settings."));
    }
    symbol(l, tr("Microphone in use"), Symbol::Microphone);
    symbol(l, tr("Camera in use"), Symbol::Camera);
    l.pick(
        tr("Keyboard language"),
        tr("Automatic: when there is more than one"),
        picks!(cfg.status.keyboard, status.keyboard; tr("Automatic") => Shows::Auto, tr("Always") => Shows::Always, tr("Never") => Shows::Never),
    );
    if cfg.status.keyboard != Shows::Never {
        l.toggle(tr("Name it in the pill"), tr("For a moment, when the language changes"), cfg.status.keyboard_pill, |c| c.status.keyboard_pill ^= true);
    }
}

fn apps(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("On the bar"));
    l.toggle(tr("Middle-click to close an app"), tr("Closes all its windows instead of opening a new one"), cfg.bar.middle_click_closes, |c| c.bar.middle_click_closes ^= true);
    let size = cfg.bar.icon_size;
    l.amount(tr("App icon size"), &format!("{} px", size as u32), (size - Bar::ICON_SIZE_MIN) / (Bar::ICON_SIZE_MAX - Bar::ICON_SIZE_MIN), Slide::IconSize);
    l.toggle(tr("Magnify icons"), "", cfg.bar.magnify, |c| c.bar.magnify ^= true);
    l.toggle(tr("Show names while pointing"), "", cfg.bar.labels, |c| c.bar.labels ^= true);
    l.toggle(tr("Peek at windows"), tr("Shows a window whole while pointing at its preview"), cfg.bar.peek, |c| c.bar.peek ^= true);
    for id in &cfg.bar.hidden_apps {
        let k = id.clone();
        l.button(&st.app_name(id), tr("Hidden from the bar"), tr("Show again"), Act::Set(Rc::new(move |c| c.bar.hidden_apps.retain(|x| *x != k))));
    }
    // Those that were chosen stay in the list while they are closed, or they could not be switched off.
    let closed = cfg.bar.always_show.iter().filter(|id| !st.left_out.iter().any(|a| a.0 == **id)).map(|id| (id, None));
    let apps: Vec<_> = st.left_out.iter().map(|(id, why)| (id, Some(*why))).chain(closed).collect();
    if !apps.is_empty() {
        l.section(tr("Always show"));
        l.note(tr("Windows of these apps stay out of the bar and Alt+Tab, as in Windows. Switch on the ones you miss."));
    }
    for (id, why) in apps {
        let (k, on) = (id.clone(), cfg.bar.always_show.contains(id));
        let sub = match why {
            Some(Aside::Asked) => tr("Asks to be left out"),
            Some(Aside::ClickThrough) => tr("Lets clicks through"),
            None => "",
        };
        l.switch(&st.app_name(id), sub, on, Act::Set(Rc::new(move |c| if on { c.bar.always_show.retain(|x| *x != k) } else { c.bar.always_show.push(k.clone()) })));
    }
}

fn home(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("What the pill opens"));
    l.toggle(tr("Music"), "", cfg.home.media, |c| c.home.media ^= true);
    l.toggle(tr("Timer and focus"), "", cfg.home.timer, |c| c.home.timer ^= true);
    l.toggle(tr("Stash"), tr("Remembers what you copied"), cfg.home.stash, |c| c.home.stash ^= true);
    l.toggle(tr("To do"), "", cfg.home.todo, |c| c.home.todo ^= true);
    l.toggle(tr("Notifications"), "", cfg.home.notifications, |c| c.home.notifications ^= true);
    l.toggle(tr("Calendar"), "", cfg.home.calendar, |c| c.home.calendar ^= true);
    l.section(tr("Music"));
    l.toggle(tr("Show new songs in the pill"), tr("For a moment, also while it shows something else"), cfg.home.new_songs, |c| c.home.new_songs ^= true);
    l.section(tr("Focus"));
    l.pick(tr("Length"), "", picks!(cfg.home.focus_minutes, home.focus_minutes; "15" => 15, "25" => 25, "45" => 45, "60" => 60, "90" => 90));
}

fn quick(l: &mut List) {
    let st = l.ui.st;
    let there = |t: &Tile, wide| t.wide() == wide && super::quick::useful(st, *t);
    for (wide, title) in [(true, tr("Wide tiles")), (false, tr("Small tiles"))] {
        l.section(title);
        let shown: Vec<Tile> = st.cfg.quick.tiles.iter().copied().filter(|t| there(t, wide)).collect();
        for (i, t) in shown.iter().enumerate() {
            tile(l, *t, Some((i > 0, i + 1 < shown.len())));
        }
        for t in Tile::ALL.iter().filter(|t| there(t, wide) && !shown.contains(t)) {
            tile(l, *t, None);
        }
    }
    l.section(tr("Sliders"));
    l.toggle(tr("Show percentages"), "", st.cfg.quick.percent, |c| c.quick.percent ^= true);
    l.toggle(tr("One brightness slider for all screens"), "", st.cfg.quick.all_screens, |c| c.quick.all_screens ^= true);
    l.toggle(tr("Sound after changing the volume"), "", st.cfg.quick.chime, |c| c.quick.chime ^= true);
}

/// `places`: whether there is another one before and after it, if it is shown.
fn tile(l: &mut List, t: Tile, places: Option<(bool, bool)>) {
    let name = super::quick::tile(t).1;
    let detail = if t == Tile::DarkMode { tr("Of Windows and the apps") } else { "" };
    let Some(r) = l.card(name, detail, 120.0) else { return };
    l.ui.toggle(r, ROW_PAD, ROW_RADIUS, places.is_some(), name, Act::Set(Rc::new(move |c| c.quick.toggle(t))));
    let Some((before, after)) = places else { return };
    let mut a = rect(r.right() - ROW_PAD - 122.0, r.cy() - 16.0, 68.0, 32.0);
    for (there, back, glyph, label) in [(before, true, g::UP, tr("Move up")), (after, false, g::DOWN, tr("Move down"))] {
        let b = a.cut_left(34.0).center(32.0, 32.0);
        if there {
            l.ui.icon_button(b, glyph, label, Act::Set(Rc::new(move |c| c.quick.step(t, back)))).detail = name.into();
        }
    }
}

fn search(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("Search"));
    l.pick(tr("Search the web with"), "", picks!(cfg.search.engine, search.engine; "Google" => Engine::Google, "DuckDuckGo" => Engine::DuckDuckGo, "Bing" => Engine::Bing, "Brave" => Engine::Brave));
    l.toggle(tr("Find files"), tr("Uses the index Windows already keeps"), cfg.search.files, |c| c.search.files ^= true);
    l.section(tr("Start"));
    l.toggle(tr("Show recent files"), "", cfg.search.recent, |c| c.search.recent ^= true);
    l.toggle(tr("Show all apps"), tr("Without them only the pinned ones; search still finds everything"), cfg.search.all_apps, |c| c.search.all_apps ^= true);
    l.section(tr("Good to know"));
    l.note(tr("Type a sum to calculate it, “timer 10” to start a timer, “yt”, “gh”, “wiki” or “maps” and a few words to search there."));
}

fn alerts(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("Notifications"));
    l.toggle(tr("Do not disturb"), tr("New ones wait quietly in the home panel"), cfg.alerts.do_not_disturb, |c| c.alerts.do_not_disturb ^= true);
    l.toggle(tr("Show in the pill"), "", cfg.alerts.in_pill, |c| c.alerts.in_pill ^= true);
    l.pick(tr("For how long"), "", picks!(cfg.alerts.seconds, alerts.seconds; tr("4 s") => 4, tr("6 s") => 6, tr("10 s") => 10, tr("20 s") => 20));
    l.toggle(tr("Offer login codes"), tr("A code from a message is one click from the clipboard"), cfg.alerts.codes, |c| c.alerts.codes ^= true);
    l.toggle(tr("Screenshots"), tr("They wait in the pill for a moment, to be dragged where you need them"), cfg.alerts.shots, |c| c.alerts.shots ^= true);
    l.section("T3 Code");
    l.pick(
        tr("Agents"),
        if st.found.t3.is_some() { tr("The pill tells, a click opens the thread") } else { tr("T3 Code is not on this computer") },
        picks!(cfg.alerts.agents, alerts.agents; tr("Off") => Agents::Off, tr("When needed") => Agents::Needed, tr("Also when done") => Agents::All),
    );
    l.section(tr("From other programs"));
    for id in &cfg.alerts.muted {
        let k = id.clone();
        l.button(&st.app_name(id), tr("Muted"), tr("Unmute"), Act::Set(Rc::new(move |c| c.alerts.muted.retain(|x| *x != k))));
    }
    if st.notes_denied {
        l.button(tr("Windows is not sharing notifications"), tr("Allow access in Windows settings"), tr("Open settings"), Act::Url("ms-settings:privacy-notifications".into()));
    }
    l.button(tr("Windows shows its own banners too"), tr("You can switch them off there"), tr("Open settings"), Act::Url("ms-settings:notifications".into()));
}

fn keys(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("Taken over from Windows"));
    l.toggle(tr("Windows key"), tr("Start, Win+1–9, Win+A, Win+N, Win+B, Win+S"), cfg.general.win_key, |c| c.general.win_key ^= true);
    l.toggle("Alt+Tab", tr("Live window switcher; type to filter, Del closes"), cfg.general.alt_tab, |c| c.general.alt_tab ^= true);
    l.toggle(tr("Volume keys"), tr("The pill shows the volume instead of the Windows bubble"), cfg.general.media_keys, |c| c.general.media_keys ^= true);
    l.toggle("Win+V", if cfg.feeds.clipboard { tr("What you copied, with pictures and a search") } else { tr("Needs “Remember what I copy”, under Privacy") }, cfg.general.clips_key, |c| {
        c.general.clips_key ^= true
    });
    l.toggle("Win+E", tr("Smooth glass file manager"), cfg.general.files_key, |c| c.general.files_key ^= true);
    l.toggle(tr("Desktop right-click menu"), tr("Hold Shift while right-clicking for the Windows menu"), cfg.general.desktop_menu, |c| c.general.desktop_menu ^= true);
    l.section(tr("All shortcuts"));
    for (k, t) in [
        ("Win", tr("Start and search")),
        ("Win + 1…9", tr("Open or switch to an app on the bar")),
        ("Win + Shift + 1…9", tr("New window of that app")),
        ("Win + A", tr("Quick settings")),
        ("Win + N", tr("Notifications")),
        ("Win + B", tr("Apps in the background")),
        ("Win + V", tr("What you copied")),
        ("Win + E", tr("Files")),
        ("Win + Ctrl + V", tr("Sound")),
        ("Alt + Tab", tr("Switch windows")),
        ("Ctrl + ↵", tr("Open a result as administrator")),
        ("Esc", tr("Close")),
    ] {
        if let Some(q) = l.row(t, "", 190.0) {
            let w = l.ui.p.measure(k, 12.5, 600) + 20.0;
            let r = rect(q.right() - w, q.cy() - 13.0, w, 26.0);
            l.ui.p.fill(r, 8.0, l.ui.c.track);
            l.ui.center(k, r, 12.5, 600, l.ui.c.dim);
        }
    }
    l.note(tr("While a window that runs as administrator is in front, Windows keeps these keys to itself."));
}

fn dev(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let place_opts = |w: DesktopWidget, cur: WidgetPlace| {
        [(tr("Off"), WidgetPlace::Off), (tr("Bar"), WidgetPlace::Bar), (tr("Widget"), WidgetPlace::Widget), (tr("Both"), WidgetPlace::Both)]
            .into_iter()
            .map(|(n, p)| (n.to_string(), cur == p, Act::SetWidgetPlace(w, p)))
            .collect::<Vec<_>>()
    };

    l.section("GitHub");
    l.field("GitHub", tr("Shows public contributions of this user"), Field::Github, tr("User name"));
    let gh_place = cfg.widget_place(DesktopWidget::Github);
    l.choose(tr("Where to show"), tr("Bar or desktop widget"), &place_opts(DesktopWidget::Github, gh_place));

    l.section(tr("AI limits"));
    let claude_sub = if cfg.ai.claude && st.claude_ready { tr("Connected: limits update while you use it") } else { tr("Reads what it writes down on this PC") };
    l.switch("Claude Code", claude_sub, cfg.ai.claude, Act::Claude(if cfg.ai.claude { Claude::Off } else { Claude::Code }));
    l.toggle("Codex", tr("Reads what it writes down on this PC"), cfg.ai.codex, |c| c.ai.codex ^= true);
    l.toggle("Gemini", tr("Reads what it writes down on this PC"), cfg.ai.gemini, |c| c.ai.gemini ^= true);
    match st.found.t3 {
        Some(n) => {
            let sub = format!("{} {}", tr("Found:"), plural(n as u64, "account with limits", "accounts with limits"));
            l.toggle("T3 Code", &sub, cfg.ai.t3, |c| c.ai.t3 ^= true)
        }
        None => {
            l.row("T3 Code", tr("Not on this PC. It knows the limits of all accounts you use in it"), 0.0);
        }
    }
    for (i, s) in cfg.ai.sources.iter().enumerate() {
        let name = if s.starts_with("https://") { short_url(s) } else { smooth_platform::util::file_stem(s) };
        let sub = match st.found.own.get(i) {
            Some(0) => tr("No limits in there").to_string(),
            Some(n) => plural(*n as u64, "account with limits", "accounts with limits"),
            None => String::new(),
        };
        let gone = s.clone();
        l.button(&name, &sub, tr("Remove"), Act::Set(Rc::new(move |c| c.ai.sources.retain(|x| *x != gone))));
    }
    l.field(tr("Something else"), tr("A JSON file or an https:// address"), Field::Limits, "C:\\…\\limits.json");
    l.button(tr("Example of such a file"), tr("Any program or script can write one"), tr("Copy"), Act::Copy(EXAMPLE.into()));
    if !st.accounts.is_empty() {
        l.section(tr("Accounts"));
        for (p, seat) in st.accounts.iter().zip(seats(&cfg.ai, &st.accounts)) {
            let used = p.main(cfg.ai.number, utc(st)).map_or(String::new(), |w| limit(&cfg.ai, w.used));
            let sub = if p.maker == p.name { used } else { format!("{}, {used}", p.maker) };
            let to = |s: Seat| -> Change {
                let id = p.id.clone();
                Rc::new(move |c: &mut Config| {
                    c.ai.accounts.insert(id.clone(), s);
                })
            };
            l.pick(&p.name, &sub, &[(tr("On the bar"), Seat::Bar), (tr("In the panel"), Seat::Panel), (tr("Hidden"), Seat::Hidden)].map(|(n, s)| (n, seat == s, to(s))));
        }
    }
    let ai_place = cfg.widget_place(DesktopWidget::Ai);
    l.choose(tr("Where to show"), tr("Bar or desktop widget"), &place_opts(DesktopWidget::Ai, ai_place));
    l.pick(
        tr("How much to show"),
        tr("A click always shows everything"),
        picks!(cfg.ai.detail, ai.detail; tr("Only rings") => Detail::Rings, tr("Numbers") => Detail::Numbers, tr("Names too") => Detail::Names),
    );
    l.pick(tr("Numbers and rings show"), "", picks!(cfg.ai.count, ai.count; tr("What is left") => Count::Left, tr("What is used") => Count::Used));
    l.pick(tr("Which limit"), "", picks!(cfg.ai.number, ai.number; tr("The most used") => Number::Fullest, tr("Session") => Number::Session, tr("Week") => Number::Week));
    l.toggle(tr("Tell me about my limits"), tr("When one is nearly used up, and when it is back"), cfg.ai.warn, |c| c.ai.warn ^= true);

    if cfg.widgets.any() {
        l.section(tr("Desktop widgets"));
        l.toggle(tr("Hide widget behind apps"), tr("Only show desktop widgets when no window fills the screen"), cfg.widgets.only_on_desktop, |c| c.widgets.only_on_desktop ^= true);
        if cfg.widgets.ai_pos.is_some() {
            l.button(tr("AI limits"), tr("Drag any desktop widget to move it"), tr("Reset"), Act::ResetWidgetPos(DesktopWidget::Ai));
        }
        if cfg.widgets.github_pos.is_some() {
            l.button("GitHub", tr("Drag any desktop widget to move it"), tr("Reset"), Act::ResetWidgetPos(DesktopWidget::Github));
        }
    }

    l.section(tr("Agents"));
    l.pick(
        "T3 Code",
        if st.found.t3.is_some() { tr("The pill tells, a click opens the thread") } else { tr("T3 Code is not on this computer") },
        picks!(cfg.alerts.agents, alerts.agents; tr("Off") => Agents::Off, tr("When needed") => Agents::Needed, tr("Also when done") => Agents::All),
    );
}

fn feeds(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("Weather"));
    match &cfg.weather.town {
        Some(t) => l.button(&t.name, &t.region, tr("Remove"), Act::Set(Rc::new(|c| c.weather.town = None))),
        None => {
            l.field(tr("Town"), tr("Weather comes from Open-Meteo once you choose one"), Field::Town, tr("Search for a town"));
            for t in st.towns.iter().take(6) {
                l.button(&t.name, &t.region, tr("Choose"), Act::Town(t.clone()));
            }
        }
    }
    l.pick(tr("Units"), "", picks!(cfg.weather.units, weather.units; "°C" => Units::Celsius, "°F" => Units::Fahrenheit));
    l.section(tr("Calendars"));
    for (i, u) in cfg.feeds.calendars.iter().enumerate() {
        l.button(
            &short_url(u),
            tr("Refreshes every half hour"),
            tr("Remove"),
            Act::Set(Rc::new(move |c| {
                if i < c.feeds.calendars.len() {
                    c.feeds.calendars.remove(i);
                }
            })),
        );
    }
    l.field(tr("Add a calendar"), tr("Private .ics address from Google, Outlook or Apple"), Field::Calendar, "https://…");
}

fn privacy(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("What stays here"));
    l.note(tr("There is no account and no tracking. Notes, clipboard and screen time live in one folder on this PC and are never sent anywhere."));
    l.note(tr("Login codes are forgotten when Smooth closes, unless you pin one. Notifications are only read while the home panel, the pill or login codes need them."));
    l.toggle(tr("Remember what I copy"), tr("Passwords from password managers are always skipped"), cfg.feeds.clipboard, |c| c.feeds.clipboard ^= true);
    l.section(tr("What goes online"));
    l.note(tr("GitHub is asked for new versions, unless you switch that off. The rest only if you switch it on: weather (Open-Meteo), calendars at the addresses you add, public contributions from GitHub. Web searches open in your browser."));
    let data_dir = smooth_platform::util::data_dir().to_string_lossy().into_owned();
    let open_data = if cfg.general.files_key { Act::FilesNav(smooth_core::files::Location::Path(data_dir)) } else { Act::Url(data_dir) };
    l.button(tr("Your data"), "", tr("Open folder"), open_data);
    l.button(tr("Settings in a file"), tr("For another PC or to be safe. The addresses of your calendars are in it too"), tr("Save…"), Act::KeepSettings);
    l.button(tr("Settings from a file"), tr("Takes the place of what is set now"), tr("Load…"), Act::LoadSettings);
}

fn about(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(smooth_core::APP);
    let u = &st.update;
    let title = format!("{} {}", tr("Version"), Version::own());
    let last = || u.looked.map_or(String::new(), |t| tr("looked at {}").replace("{}", &st.clock(minutes(t))));
    match (&u.stage, u.newer()) {
        (Stage::Fetching(_) | Stage::Ready, _) => drop(l.row(&title, tr("Fetching the new version"), 0.0)),
        (_, Some(r)) => l.button(&title, &tr("Smooth {} is here").replace("{}", &r.version.to_string()), tr("See what is new"), Act::Open(What::Update)),
        (Stage::Looking, _) => drop(l.row(&title, tr("Looking for a new version…"), 0.0)),
        (Stage::Failed(e), _) => l.button(&title, e, tr("Look again"), Act::LookForUpdate),
        (Stage::Rest, None) if u.looked.is_some() => l.button(&title, &format!("{} · {}", tr("This is the newest version"), last()), tr("Look again"), Act::LookForUpdate),
        (Stage::Rest, None) => l.button(&title, "", tr("Look for a new one"), Act::LookForUpdate),
    }
    l.toggle(tr("Look for new versions"), tr("Asks GitHub a few times a day; nothing is installed by itself"), cfg.general.updates, |c| c.general.updates ^= true);
    l.note(tr("Free software under the GPL 3.0 licence. An independent project, not connected with Microsoft."));
    l.button(tr("Quit"), tr("The Windows taskbar comes back at once"), tr("Quit"), Act::Quit);
}

/// Limits from anywhere, in the format of `usage::own`.
const EXAMPLE: &str = r#"{"name": "Budget", "windows": [{"label": "Tokens", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200}]}"#;

fn accent(l: &mut List) {
    let st = l.ui.st;
    let cur = st.cfg.look.accent.clone();
    let Some(q) = l.row(tr("Accent"), tr("Automatic follows the wallpaper"), 321.0) else { return };
    let c = l.ui.c;
    let choices = ["", "windows", "#7aa2f7", "#a78bfa", "#f472b6", "#fb7185", "#fb923c", "#facc15", "#4ade80", "#2dd4bf"];
    let mut x = q.right();
    for hex in choices.iter().rev() {
        let r = rect(x - 28.0, q.cy() - 13.0, 26.0, 26.0);
        x -= 31.0;
        let letter = match *hex {
            "" => "A",
            "windows" => "W",
            _ => "",
        };
        let own = st.look.accent.filter(|_| *hex == "windows").map(|c| smooth_core::color::readable(smooth_core::color::rgb(c)));
        let col = own.or(smooth_core::color::Color::parse(hex)).unwrap_or(st.accent);
        l.ui.p.circle(r.cx(), r.cy(), 10.0, col);
        if !letter.is_empty() {
            l.ui.center(letter, r, 11.0, 600, smooth_core::color::rgb(0x101014));
        }
        if *hex == cur {
            l.ui.p.ring(r.cx(), r.cy(), 12.6, 1.8, 1.0, c.text, c.text);
        }
        let v = hex.to_string();
        let name = match *hex {
            "" => tr("Automatic"),
            "windows" => tr("As in Windows"),
            _ => hex,
        };
        l.ui.spot(r, name, 13.0, Act::Set(Rc::new(move |c| c.look.accent = v.clone()))).role = Role::Radio(*hex == cur);
    }
}

fn short_url(u: &str) -> String {
    let host = u.split("//").nth(1).unwrap_or(u).split('/').next().unwrap_or(u);
    format!("{host}/…")
}
