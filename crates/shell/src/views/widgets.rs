//! The panels that open above the smaller islands.
use super::bar::*;
use crate::state::*;
use crate::ui::*;
use smooth_core::config::{Count, DesktopWidget, Island, Seat, WidgetPlace};
use smooth_core::date::{Date, DAY};
use smooth_core::i18n::{capital, plural, span, tr, weekday, weekday_short};
use smooth_core::usage::{seats, Plan, Window};
use smooth_core::{rect, Rect};
use smooth_platform::media::{Button, Cmd, Player};
use smooth_platform::wins::Win;

const PAD: f32 = 18.0;
const DESK_W: f32 = 284.0;
const DESK_PAD: f32 = 14.0;
const TOP: usize = 6;
const TRANSPORT: f32 = 44.0;
/// One window among those of an app.
pub const PREVIEW: (f32, f32) = (230.0, 170.0);

pub fn size(st: &State, ctx: Ctx, w: &What) -> (f32, f32) {
    let max = ctx.h - 90.0;
    match w {
        What::Weather => (400.0, 376.0),
        What::Windows(id) => {
            let n = st.windows_on(id, ctx.monitor).len().max(1);
            let cols = n.min(4) as f32;
            let keys = if preview_player(st, id).is_some() { TRANSPORT } else { 0.0 };
            (cols * 236.0 + 20.0, (n.div_ceil(4) as f32 * 176.0 + 20.0 + keys).min(max))
        }
        What::DesktopWidget(DesktopWidget::Ai) => (DESK_W, (DESK_PAD * 2.0 + 32.0 + if plans(st).next().is_none() { 112.0 } else { plans_height_compact(st) }).min(392.0f32.min(max))),
        What::DesktopWidget(DesktopWidget::Github) => {
            if st.cfg.feeds.github.is_empty() || st.github.is_empty() {
                (DESK_W, 134.0)
            } else {
                (DESK_W, 174.0)
            }
        }
        What::Widget(i) => match i {
            Island::Memory | Island::Cpu => (340.0, PAD * 2.0 + 30.0 + 92.0 + 34.0 + TOP as f32 * 38.0),
            Island::Network => (340.0, PAD * 2.0 + 30.0 + 150.0 + 66.0),
            Island::Disk => (330.0, PAD * 2.0 + 34.0 + st.stats.disks.len().max(1) as f32 * 72.0 + 40.0),
            Island::Ai => (328.0, (16.0 * 2.0 + 36.0 + if plans(st).next().is_none() { 140.0 } else { plans_height_compact(st) }).min(max)),
            Island::Github => {
                if st.cfg.feeds.github.is_empty() || st.github.is_empty() {
                    (328.0, 150.0)
                } else {
                    (328.0, 194.0)
                }
            }
            Island::ScreenTime => (350.0, PAD * 2.0 + 40.0 + 60.0 + 118.0 + 8.0 + 6.0 * 38.0),
            Island::Wallpaper => (440.0, 460.0f32.min(max)),
            Island::Apps => {
                let n = st.tasks_on(ctx.monitor).len().saturating_sub(ctx.apps).max(1);
                (n.min(5) as f32 * 84.0 + 24.0, (n.div_ceil(5) as f32 * 86.0 + 24.0).min(max))
            }
            _ => (300.0, 200.0),
        },
        _ => (300.0, 200.0),
    }
}

fn title(ui: &mut Ui, a: &mut Rect, s: &str, right: &str) {
    let mut h = a.cut_top(24.0);
    a.cut_top(6.0);
    let w = ui.p.measure(right, 12.5, 400) + 4.0;
    ui.right(right, h.cut_right(w), 12.5, 400, ui.c.dim);
    ui.text(s, h, 15.0, 600, ui.c.text);
}

pub fn draw(ui: &mut Ui, w: &What) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let i = match w {
        What::Weather => return weather(ui, a),
        What::Windows(id) => return app_windows(ui, id),
        What::Carried(h) => {
            if let Some(w) = st.wins.iter().find(|w| w.hwnd == *h) {
                preview(ui, w, ui.p.area(), false, None);
            }
            return;
        }
        What::DesktopWidget(DesktopWidget::Ai) => return limits_panel(ui, ui.p.area().inset(DESK_PAD, DESK_PAD), true),
        What::DesktopWidget(DesktopWidget::Github) => return github_panel(ui, ui.p.area().inset(DESK_PAD, DESK_PAD), true),
        What::Widget(i) => *i,
        _ => return,
    };
    match i {
        Island::Memory => {
            let s = &st.stats;
            let v = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
            title(ui, &mut a, tr("Memory"), &format!("{} / {}", bytes(s.mem_used), bytes(s.mem_total)));
            big(ui, &mut a, v, tr("in use"));
            top(ui, a, true);
        }
        Island::Cpu => {
            title(ui, &mut a, tr("Processor"), "");
            let mut r = a.cut_top(80.0);
            a.cut_top(12.0);
            ui.card(r);
            r = r.inset(14.0, 12.0);
            ui.text(&percent(st.stats.cpu), r.cut_left(86.0), 26.0, 600, c.text);
            let mut h: Vec<f32> = st.cpu.iter().copied().collect();
            while h.len() < 60 {
                h.insert(0, 0.0);
            }
            ui.p.chart(r, &h, 2.0, load_color(&c, st.stats.cpu), true);
            top(ui, a, false);
        }
        Island::Network => {
            title(ui, &mut a, tr("Network"), if st.net.name.is_empty() { tr("Not connected") } else { &st.net.name });
            let r = a.cut_top(138.0);
            a.cut_top(12.0);
            ui.card(r);
            let peak = st.traffic.iter().flat_map(|t| [t.0, t.1]).fold(64.0 * 1024.0, f32::max);
            for (k, col) in [(0, c.accent), (1, c.good)] {
                let mut h: Vec<f32> = st.traffic.iter().map(|t| if k == 0 { t.0 } else { t.1 } / peak).collect();
                while h.len() < 60 {
                    h.insert(0, 0.0);
                }
                ui.p.chart(r.inset(12.0, 16.0), &h, 2.0, col, k == 0);
            }
            ui.right(&speed(peak as f64), rect(r.x, r.y + 5.0, r.w - 10.0, 14.0), 10.5, 400, c.faint);
            for (r, (l, v, col)) in a.columns(2, 10.0).into_iter().zip([(tr("Download"), st.stats.down, c.accent), (tr("Upload"), st.stats.up, c.good)]) {
                ui.card(r);
                ui.p.circle(r.x + 17.0, r.y + 21.0, 4.0, col);
                ui.text(l, rect(r.x + 28.0, r.y + 11.0, r.w - 34.0, 18.0), 12.0, 400, c.dim);
                ui.text(&speed(v), rect(r.x + 14.0, r.y + 31.0, r.w - 20.0, 22.0), 15.0, 600, c.text);
            }
        }
        Island::Disk => {
            title(ui, &mut a, tr("Disks"), "");
            a.cut_top(4.0);
            for d in &st.stats.disks {
                let r = a.cut_top(72.0).inset(0.0, 4.0);
                ui.card(r);
                let mut q = r.inset(14.0, 11.0);
                let name = if d.label.is_empty() { format!("{} {}:", tr("Disk"), d.letter) } else { format!("{} ({}:)", d.label, d.letter) };
                let mut t = q.cut_top(20.0);
                ui.right(&format!("{} · {}", tr("{} active").replace("{}", &percent(d.busy)), tr("{} free").replace("{}", &bytes(d.free))), t.cut_right(180.0), 12.0, 400, c.dim);
                ui.text(&name, t, 13.0, 600, c.text);
                let b = rect(q.x, q.bottom() - 10.0, q.w, 7.0);
                let v = 1.0 - d.free as f32 / d.total.max(1) as f32;
                ui.p.fill(b, 3.5, c.track);
                ui.p.fill(rect(b.x, b.y, (b.w * v).max(7.0), b.h), 3.5, load_color(&c, v));
                let act = if st.cfg.general.files_key { Act::FilesNav(smooth_core::files::Location::Path(format!("{}:\\", d.letter))) } else { Act::Url(format!("{}:\\", d.letter)) };
                ui.spot(r, &name, 16.0, act);
            }
            a.cut_top(6.0);
            ui.button(a.cut_top(34.0), None, tr("Free up space"), Kind::Normal, Act::Url("ms-settings:storagesense".into()));
        }
        Island::Ai => limits_panel(ui, ui.p.area().inset(16.0, 16.0), false),
        Island::Github => github_panel(ui, ui.p.area().inset(16.0, 16.0), false),
        Island::ScreenTime => screen(ui, a),
        Island::Wallpaper => {
            title(ui, &mut a, tr("Wallpaper"), "");
            a.cut_top(4.0);
            let foot = a.cut_bottom(34.0);
            a.cut_bottom(10.0);
            ui.button(foot, None, tr("Personalisation"), Kind::Normal, Act::Open(What::Settings(Page::Look)));
            ui.out.body = Some((a, st.wallpapers.len().div_ceil(3) as f32 * 88.0));
        }
        Island::Apps => {
            let n = st.tasks_on(ui.ctx.monitor).len().saturating_sub(ui.ctx.apps);
            ui.out.body = Some((ui.p.area().inset(12.0, 12.0), n.div_ceil(5) as f32 * 86.0));
        }
        _ => {}
    }
}

/// The apps there was no room for on the bar.
fn more_apps(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let tasks = st.tasks_on(ui.ctx.monitor);
    let mut a = ui.p.area();
    for row in tasks[ui.ctx.apps.min(tasks.len())..].chunks(5) {
        let mut line = a.cut_top(86.0);
        for t in row {
            let r = line.cut_left(84.0).inset(2.0, 2.0);
            let name = st.app_name(&t.id);
            let s = ui.spot(r, &name, 14.0, Act::App(t.id.clone()));
            s.alt = Act::Open(What::Menu(Menu::App(t.id.clone())));
            ui.picture(&IconRef::App(t.id.clone()), rect(r.cx() - 18.0, r.y + 12.0, 36.0, 36.0));
            ui.center(&name, rect(r.x + 4.0, r.bottom() - 26.0, r.w - 8.0, 18.0), 11.5, 400, c.text);
            if !t.windows.is_empty() {
                let col = if st.alert(t) { c.warn } else { c.accent };
                ui.p.fill(rect(r.cx() - 3.0, r.y + 51.0, 6.0, 3.0), 1.5, col);
            }
        }
    }
}

fn big(ui: &mut Ui, a: &mut Rect, v: f32, what: &str) {
    let c = ui.c;
    let r = a.cut_top(80.0);
    a.cut_top(12.0);
    ui.card(r);
    let mut q = r.inset(16.0, 0.0);
    let ring = q.cut_left(56.0);
    ui.p.ring(ring.cx(), ring.cy(), 24.0, 6.0, v, load_color(&c, v), c.track);
    q.cut_left(16.0);
    ui.text(&percent(v), rect(q.x, q.cy() - 25.0, q.w, 32.0), 26.0, 600, c.text);
    ui.text(what, rect(q.x, q.cy() + 7.0, q.w, 18.0), 12.5, 400, c.dim);
}

/// Small loads with a digit after the point, or everything would be 0%.
fn share(v: f32) -> String {
    let p = v * 100.0;
    smooth_core::i18n::percent(if p < 9.95 { tenths(p as f64) } else { format!("{p:.0}") })
}
fn top(ui: &mut Ui, mut a: Rect, memory: bool) {
    let (st, c) = (ui.st, ui.c);
    ui.text(if memory { tr("Takes the most memory") } else { tr("Works the hardest") }, a.cut_top(28.0), 12.5, 600, c.dim);
    a.cut_top(6.0);
    for p in st.top.iter().take(TOP) {
        let mut r = a.cut_top(38.0);
        ui.picture(&IconRef::App(p.exe.clone()), r.cut_left(26.0).center(24.0, 24.0));
        r.cut_left(10.0);
        ui.right(&if memory { bytes(p.memory) } else { share(p.cpu) }, r.cut_right(74.0), 12.5, 600, c.text);
        ui.text(&st.app_name(&p.exe), r, 13.0, 400, c.text);
    }
}

fn weather(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(w) = &st.weather else { return };
    let town = st.cfg.weather.town.as_ref().map_or("", |t| t.name.as_str());
    let mut h = a.cut_top(64.0);
    ui.p.text(sky_glyph(w.sky, w.day), h.cut_left(60.0), Ui::style(42.0, 400, c.text, smooth_compose::Align::Left));
    h.cut_left(8.0);
    ui.text(&degrees(st, w.temp), h.cut_left(84.0), 38.0, 600, c.text);
    ui.right(town, rect(h.x, h.y + 10.0, h.w, 22.0), 15.0, 600, c.text);
    ui.right(sky_name(w.sky), rect(h.x, h.y + 32.0, h.w, 18.0), 12.5, 400, c.dim);
    a.cut_top(8.0);
    let row = a.cut_top(24.0).columns(3, 4.0);
    for (r, (l, v)) in
        row.into_iter().zip([(tr("Feels like"), degrees(st, w.feels)), (tr("Wind"), format!("{:.0} {}", w.wind, tr("km/h"))), (tr("Humidity"), smooth_core::i18n::percent(w.humidity.round()))])
    {
        let lw = ui.p.measure(l, 12.0, 400) + 5.0;
        ui.text(l, r, 12.0, 400, c.faint);
        ui.text(&v, rect(r.x + lw, r.y, r.w - lw, r.h), 12.0, 600, c.dim);
    }
    a.cut_top(10.0);
    let hours = a.cut_top(92.0);
    ui.card(hours);
    // `10:00 p. m.` is wider than a column.
    let size = 10.8 * ((hours.w - 16.0) / 7.0 / (ui.p.measure(&st.clock(22 * 60), 10.8, 400) + 5.0)).min(1.0);
    for (r, (h, t, s, rain)) in hours.inset(8.0, 8.0).columns(7, 0.0).into_iter().zip(w.hours.iter().step_by(2)) {
        ui.center(&st.clock(*h as i64 * 60), rect(r.x, r.y, r.w, 16.0), size, 400, c.faint);
        ui.p.text(sky_glyph(*s, (6..21).contains(h)), rect(r.x, r.y + 18.0, r.w, 24.0), Ui::style(17.0, 400, c.text, smooth_compose::Align::Center));
        ui.center(&degrees(st, *t), rect(r.x, r.y + 43.0, r.w, 18.0), 13.0, 600, c.text);
        ui.center(&if *rain >= 10.0 { smooth_core::i18n::percent(rain.round()) } else { String::new() }, rect(r.x, r.y + 61.0, r.w, 14.0), 10.5, 400, c.accent);
    }
    a.cut_top(10.0);
    let (lo, hi) = w.days.iter().take(5).fold((f32::MAX, f32::MIN), |m, d| (m.0.min(d.1), m.1.max(d.2)));
    for (n, (d, l, h, s)) in w.days.iter().take(5).enumerate() {
        let mut r = a.cut_top(27.0);
        let name = if n == 0 { tr("Today").to_string() } else { capital(weekday(d.weekday())) };
        ui.text(&name, r.cut_left(108.0), 13.0, 400, c.text);
        ui.p.text(sky_glyph(*s, true), r.cut_left(34.0), Ui::style(15.0, 400, c.text, smooth_compose::Align::Center));
        ui.right(&degrees(st, *l), r.cut_left(38.0), 12.5, 400, c.dim);
        ui.right(&degrees(st, *h), r.cut_right(36.0), 12.5, 600, c.text);
        let b = rect(r.x + 10.0, r.cy() - 2.5, r.w - 14.0, 5.0);
        let k = (hi - lo).max(1.0);
        ui.p.fill(b, 2.5, c.track);
        ui.p.fill_gradient(rect(b.x + b.w * (l - lo) / k, b.y, (b.w * (h - l) / k).max(5.0), 5.0), 2.5, &[(0.0, c.accent), (1.0, c.warn)], true);
    }
}
fn sky_name(s: smooth_core::feeds::Sky) -> &'static str {
    use smooth_core::feeds::Sky::*;
    match s {
        Clear => tr("Clear"),
        Partly => tr("Partly cloudy"),
        Cloudy => tr("Cloudy"),
        Fog => tr("Fog"),
        Rain => tr("Rain"),
        Snow => tr("Snow"),
        Storm => tr("Storm"),
    }
}

/// What a limit is on, in words.
pub fn window_name(w: &Window) -> String {
    match w.length / DAY {
        _ if !w.label.is_empty() => &w.label,
        _ if w.length == 0 => tr("Limit"),
        0 | 1 => tr("Session"),
        2..=10 => tr("Week"),
        _ => tr("Month"),
    }
    .to_string()
}
/// The accounts of the panel.
fn plans(st: &State) -> impl Iterator<Item = &Plan> {
    st.accounts.iter().zip(seats(&st.cfg.ai, &st.accounts)).filter(|x| x.1 != Seat::Hidden).map(|x| x.0)
}
const DESK_GAP: f32 = 12.0;
const DESK_HEAD: f32 = 18.0;
const DESK_LIMIT: f32 = 26.0;
const DESK_LINE: f32 = 15.0;
/// The worst that is about to happen to an account.
fn trouble(p: &Plan, now: i64) -> Option<String> {
    let soon = p.windows.iter().filter(|w| w.used < 99.5).filter_map(|w| Some((w.runs_out(now)?, w)));
    soon.min_by_key(|s| s.0).map(|(s, w)| format!("{}: {}", window_name(w), tr("at this pace runs out in {}").replace("{}", &span(s))))
}
fn plan_height_compact(p: &Plan, now: i64) -> f32 {
    let rows = (DESK_HEAD + p.windows.len() as f32 * DESK_LIMIT).max(44.0);
    let lines = trouble(p, now).is_some() as u8 + (p.spare > 0) as u8;
    rows + if lines > 0 { 3.0 + lines as f32 * DESK_LINE } else { 0.0 }
}
fn plans_height_compact(st: &State) -> f32 {
    let now = utc(st);
    plans(st).enumerate().map(|(i, p)| plan_height_compact(p, now) + if i == 0 { 0.0 } else { DESK_GAP }).sum()
}

/// Subtle luminous wash along the top edge of a widget card.
fn widget_glow(ui: &Ui, radius: f32) {
    let full = ui.p.area();
    let alpha = if ui.c.dark { 0.12 } else { 0.08 };
    ui.p.fill_gradient(rect(full.x, full.y, full.w, 56.0), radius, &[(0.0, ui.c.accent.alpha(alpha)), (1.0, ui.c.accent.alpha(0.0))], false);
}

/// Circular soft-tinted badge holding a crisp accent glyph for widget headers.
fn widget_badge(ui: &Ui, r: Rect, glyph: char) {
    let bg = ui.c.accent.alpha(if ui.c.dark { 0.17 } else { 0.13 });
    ui.p.circle(r.cx(), r.cy(), r.w / 2.0, bg);
    ui.p.icon(glyph, r, 11.5, ui.c.accent);
}

/// Unified pro AI limits widget for both the floating desktop widget (buttonless) and the bar popover.
fn limits_panel(ui: &mut Ui, mut a: Rect, desktop: bool) {
    let (st, c) = (ui.st, ui.c);
    widget_glow(ui, if desktop { 20.0 } else { 24.0 });
    let mut h = a.cut_top(if desktop { 22.0 } else { 26.0 });
    widget_badge(ui, h.cut_left(22.0).center(22.0, 22.0), g::BOLT);
    h.cut_left(7.0);
    if !desktop {
        let gear = h.cut_right(26.0).center(26.0, 26.0);
        h.cut_right(4.0);
        let pin = h.cut_right(26.0).center(26.0, 26.0);
        h.cut_right(6.0);
        let pinned = st.cfg.widgets.shown(DesktopWidget::Ai);
        let next_place = if pinned { WidgetPlace::Bar } else { WidgetPlace::Both };
        let ps = ui.icon_button(pin, if pinned { g::UNPIN } else { g::PIN }, tr("Pin to desktop"), Act::SetWidgetPlace(DesktopWidget::Ai, next_place));
        ps.tip = Some(tr("Pin to desktop").into());
        ui.icon_button(gear, g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Dev)));
    }
    let title_s = tr("AI limits");
    let tw = ui.p.measure(title_s, 13.0, 600) + 6.0;
    ui.text(title_s, h.cut_left(tw.min(h.w)), 13.0, 600, c.text);
    let what = if st.cfg.ai.count == Count::Left { tr("what is left") } else { tr("what is used") };
    if desktop {
        ui.right(what, h, 10.5, 400, c.faint);
    } else if h.w >= ui.p.measure(what, 10.5, 400) + 4.0 {
        ui.text(what, h, 10.5, 400, c.faint);
    }
    a.cut_top(10.0);
    if plans(st).next().is_none() {
        let foot = a.cut_bottom(30.0);
        ui.text(tr("No numbers yet"), a.cut_top(18.0), 11.5, 600, c.text);
        ui.text(tr("Choose where they should come from"), a.cut_top(16.0), 10.5, 400, c.dim);
        ui.button(foot, None, tr("Choose sources"), Kind::Normal, Act::Open(What::Settings(Page::Dev)));
        return;
    }
    ui.out.body = Some((a, plans_height_compact(st)));
}

/// Match an AI usage plan to its installed Windows app icon (including Codex's `OpenAI.Codex_*` package and Gemini's Antigravity app).
fn plan_app<'a>(st: &'a State, p: &Plan) -> Option<&'a smooth_platform::apps::App> {
    let find_name = |name: &str| {
        if name.is_empty() {
            return None;
        }
        let low = name.to_ascii_lowercase();
        st.apps.iter().find(|a| a.name.eq_ignore_ascii_case(name)).or_else(|| st.apps.iter().find(|a| a.name.to_ascii_lowercase().starts_with(&low)))
    };
    let find_id = |needle: &str| {
        if needle.is_empty() {
            return None;
        }
        let low = needle.to_ascii_lowercase();
        st.apps.iter().find(|a| a.id.to_ascii_lowercase().contains(&low))
    };
    find_name(&p.maker).or_else(|| find_name(&p.name)).or_else(|| find_id(&p.maker)).or_else(|| find_id(&p.name)).or_else(|| {
        let m = p.maker.to_ascii_lowercase();
        let n = p.name.to_ascii_lowercase();
        if m.contains("codex") || n.contains("codex") || m.contains("openai") {
            find_id("codex").or_else(|| find_id("openai")).or_else(|| find_name("ChatGPT"))
        } else if m.contains("gemini") || n.contains("gemini") || n.contains("antigravity") {
            find_name("Antigravity").or_else(|| find_id("antigravity")).or_else(|| find_id("gemini"))
        } else if m.contains("claude") || n.contains("claude") {
            find_name("Claude").or_else(|| find_id("claude"))
        } else {
            None
        }
    })
}

fn plan_compact(ui: &mut Ui, mut q: Rect, p: &Plan) {
    let (st, c, now) = (ui.st, ui.c, utc(ui.st));
    let rows_h = (DESK_HEAD + p.windows.len() as f32 * DESK_LIMIT).max(44.0);
    let mut main_area = q.cut_top(rows_h);

    // Left hero ring gauge cradling the app icon (macOS Batteries widget style).
    let ring_box = main_area.cut_left(44.0);
    main_area.cut_left(12.0);
    let main_w = p.main(st.cfg.ai.number, now);
    let main_v = main_w.as_ref().map_or(0.0, |w| w.used / 100.0);
    let main_shown = st.cfg.ai.shown(main_v);
    let ring_col = load_color(&c, main_v);
    let ring_cy = ring_box.cy();
    ui.p.circle(ring_box.cx(), ring_cy, 15.5, ring_col.alpha(if c.dark { 0.13 } else { 0.09 }));
    ui.p.ring(ring_box.cx(), ring_cy, 19.0, 3.5, main_shown, ring_col, load_track(&c, main_v));
    let app = plan_app(st, p);
    let icon_r = rect(ring_box.cx() - 10.0, ring_cy - 10.0, 20.0, 20.0);
    match app {
        Some(a) => ui.picture(&IconRef::App(a.id.clone()), icon_r),
        None => {
            let ch = p.maker.chars().next().unwrap_or('?').to_uppercase().to_string();
            ui.center(&ch, icon_r, 11.5, 700, c.text);
        }
    }

    // Right column: account title + crisp gradient limit bars.
    let mut h = main_area.cut_top(DESK_HEAD);
    let nw = ui.p.measure(&p.name, 12.5, 600) + 6.0;
    if now - p.seen > 1800 {
        let old = tr("Last seen {} ago").replace("{}", &span(now - p.seen));
        let ow = ui.p.measure(&old, 9.5, 400) + 4.0;
        if ow + nw <= h.w {
            ui.right(&old, h.cut_right(ow), 9.5, 400, c.faint);
        }
    }
    ui.text(&p.name, h.cut_left(nw.min(h.w)), 12.5, 600, c.text);
    if p.name != p.maker && h.w > 26.0 {
        ui.text(&p.maker, h, 10.0, 400, c.faint);
    }
    for w in &p.windows {
        let mut l = main_area.cut_top(DESK_LIMIT);
        let w = w.current(now);
        let v = w.used / 100.0;
        let shown = st.cfg.ai.shown(v);
        let col = load_color(&c, v);
        let mut t = l.cut_top(15.0);
        ui.right(&percent(shown), t.cut_right(34.0), 11.0, 700, if v > 0.8 { col } else { c.text });
        let left = w.resets_at - now;
        let when = match left {
            _ if w.resets_at == 0 => String::new(),
            1.. => tr("resets in {}").replace("{}", &span(left)),
            _ => tr("just reset").into(),
        };
        let label = window_name(&w);
        let label_w = ui.p.measure(&label, 10.5, 500) + 5.0;
        let when_w = ui.p.measure(&when, 9.5, 400) + 4.0;
        if !when.is_empty() && when_w + label_w <= t.w {
            ui.right(&when, t.cut_right(when_w), 9.5, 400, c.faint);
        } else if !when.is_empty() && t.w > 54.0 {
            ui.right(&when, t.cut_right((t.w - label_w.min(t.w * 0.46)).max(0.0)), 9.5, 400, c.faint);
        }
        ui.text(&label, t, 10.5, 500, c.dim);
        let bar = rect(l.x, l.y + 3.0, l.w, 4.5);
        ui.p.fill(bar, 2.25, load_track(&c, v));
        if shown > 0.0 {
            let fill = rect(bar.x, bar.y, (bar.w * shown.min(1.0)).max(5.0), 4.5);
            ui.p.fill_gradient(fill, 2.25, &[(0.0, col.alpha(0.72)), (1.0, col)], true);
        }
        if let Some(g) = w.gone(now) {
            let x = bar.x + bar.w * st.cfg.ai.shown(g);
            ui.p.fill(rect(x.clamp(bar.x + 1.0, bar.right() - 2.5), bar.y - 2.0, 1.5, 8.5), 0.75, c.text.alpha(0.72));
        }
    }

    // Full-width subtle pace warning or spare resets footer when present.
    let warn = trouble(p, now);
    if warn.is_some() || p.spare > 0 {
        q.cut_top(3.0);
    }
    if let Some(t) = warn {
        let mut r = q.cut_top(DESK_LINE);
        ui.p.circle(r.x + 3.0, r.cy(), 2.2, c.warn);
        r.cut_left(9.0);
        let sz = (10.0 * (r.w / (ui.p.measure(&t, 10.0, 500) + 2.0)).min(1.0)).max(8.5);
        ui.text(&t, r, sz, 500, c.warn);
    }
    if p.spare > 0 {
        let s = plural(p.spare as u64, "reset left to use", "resets left to use");
        let r = q.cut_top(DESK_LINE);
        let sz = (10.0 * (r.w / (ui.p.measure(&s, 10.0, 400) + 2.0)).min(1.0)).max(8.5);
        ui.text(&s, r, sz, 400, c.dim);
    }
}
/// Unified pro GitHub widget for both the floating desktop widget (buttonless) and the bar popover.
fn github_panel(ui: &mut Ui, mut a: Rect, desktop: bool) {
    let (st, c) = (ui.st, ui.c);
    widget_glow(ui, if desktop { 20.0 } else { 24.0 });
    let user = &st.cfg.feeds.github;
    let profile = Act::Url(format!("https://github.com/{user}"));
    let mut h = a.cut_top(if desktop { 22.0 } else { 26.0 });
    widget_badge(ui, h.cut_left(22.0).center(22.0, 22.0), g::CODE);
    h.cut_left(7.0);
    if !desktop {
        let gear = h.cut_right(26.0).center(26.0, 26.0);
        h.cut_right(4.0);
        let pin = h.cut_right(26.0).center(26.0, 26.0);
        h.cut_right(6.0);
        let pinned = st.cfg.widgets.shown(DesktopWidget::Github);
        let next_place = if pinned { WidgetPlace::Bar } else { WidgetPlace::Both };
        let ps = ui.icon_button(pin, if pinned { g::UNPIN } else { g::PIN }, tr("Pin to desktop"), Act::SetWidgetPlace(DesktopWidget::Github, next_place));
        ps.tip = Some(tr("Pin to desktop").into());
        ui.icon_button(gear, g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Dev)));
    }
    // Classic 5-level GitHub intensity legend on the right of the header.
    if !user.is_empty() && !st.github.is_empty() {
        let leg = h.cut_right(42.0);
        let y = leg.cy() - 3.0;
        for lvl in 0..5u8 {
            ui.p.fill(rect(leg.x + 2.0 + lvl as f32 * 8.0, y, 6.0, 6.0), 1.8, level_color(&c, lvl));
        }
    }
    let gw = ui.p.measure("GitHub", 13.0, 600) + 6.0;
    ui.text("GitHub", h.cut_left(gw.min(h.w)), 13.0, 600, c.text);
    if !user.is_empty() {
        let uw = (ui.p.measure(user, 11.0, 400) + 6.0).min(h.w);
        let ur = rect(h.x, h.y, uw, h.h);
        ui.spot(ur, tr("Open profile"), 5.0, profile.clone()).glow = None;
        ui.text(user, ur, 11.0, 400, c.faint);
    }
    a.cut_top(if desktop { 8.0 } else { 10.0 });
    if user.is_empty() || st.github.is_empty() {
        let foot = a.cut_bottom(30.0);
        ui.text(if user.is_empty() { tr("Whose contributions?") } else { tr("Nothing to show yet") }, a.cut_top(18.0), 11.5, 600, c.text);
        ui.text(tr("Enter a user name in settings"), a.cut_top(16.0), 10.5, 400, c.dim);
        ui.button(foot, None, tr("Open settings"), Kind::Normal, Act::Open(What::Settings(Page::Dev)));
        return;
    }
    let today = st.today();
    let sum = |n: i64| st.github.iter().filter(|d| d.0 > today.add(-n) && d.0 <= today).map(|d| d.2 as u64).sum::<u64>();
    let st_days = streak(st, today);
    let stats_r = a.cut_top(32.0);
    let cols = stats_r.columns(3, 12.0);
    for (idx, (r, (l, v, hi))) in cols.into_iter().zip([(tr("Today"), sum(1), false), (tr("Week"), sum(7), false), (tr("Streak"), st_days, st_days > 0)]).enumerate() {
        if idx > 0 {
            ui.p.fill(rect(r.x - 6.5, stats_r.y + 5.0, 1.0, stats_r.h - 10.0), 0.5, c.line);
        }
        ui.text(&v.to_string(), rect(r.x, r.y - 1.0, r.w, 20.0), 17.5, 700, if hi { c.accent } else { c.text });
        ui.text(l, rect(r.x, r.y + 19.0, r.w, 13.0), 10.0, 400, c.dim);
    }
    a.cut_top(if desktop { 8.0 } else { 10.0 });
    let weeks = 24;
    let first = today.week_start(st.cfg.general.week_starts_monday).add(-(weeks - 1) * 7);
    let gap = if desktop { 2.4 } else { 2.8 };
    let cell = (a.w + gap) / weeks as f32;
    for d in &st.github {
        let n = d.0.days() - first.days();
        if n >= 0 && d.0 <= today {
            ui.p.fill(rect(a.x + (n / 7) as f32 * cell, a.y + (n % 7) as f32 * cell, cell - gap, cell - gap), 2.4, level_color(&c, d.1));
        }
    }
    let area = rect(a.x, a.y, a.w, 7.0 * cell);
    ui.spot(area, tr("Open profile"), 6.0, profile).glow = None;
}
fn streak(st: &State, today: Date) -> u64 {
    let n = |d: Date| st.github.iter().find(|x| x.0 == d).map_or(0, |x| x.2);
    // Today does not break the streak until it is over.
    let start = if n(today) > 0 { 0 } else { 1 };
    (start..400i64).take_while(|i| n(today.add(-i)) > 0).count() as u64
}

fn screen(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let today = st.today();
    let day = today.add(st.screen_day);
    let mut h = a.cut_top(34.0);
    a.cut_top(6.0);
    if st.screen_day < 0 {
        ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::RIGHT, tr("Next day"), Act::ScreenDay(st.screen_day + 1));
    } else {
        h.cut_right(30.0);
    }
    ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::LEFT, tr("Previous day"), Act::ScreenDay(st.screen_day - 1));
    let name = match st.screen_day {
        0 => tr("Today").to_string(),
        -1 => tr("Yesterday").to_string(),
        _ => smooth_core::i18n::long_date(day),
    };
    ui.text(tr("Screen time"), h, 15.0, 600, c.text);
    let mut t = a.cut_top(60.0);
    ui.text(&span(st.screen.total(day)), rect(t.x, t.y, t.w, 34.0), 28.0, 600, c.text);
    ui.text(&name, rect(t.x, t.y + 35.0, t.w, 18.0), 12.5, 400, c.dim);
    t = a.cut_top(118.0);
    a.cut_top(8.0);
    let first = day.week_start(st.cfg.general.week_starts_monday);
    let week: Vec<_> = (0..7).map(|i| first.add(i)).collect();
    let max = week.iter().map(|d| st.screen.total(*d)).max().unwrap_or(0).max(3600) as f32;
    for (d, r) in week.into_iter().zip(t.columns(7, 8.0)) {
        let v = st.screen.total(d) as f32 / max;
        let bar = rect(r.x + 4.0, r.y, r.w - 8.0, r.h - 24.0);
        ui.p.fill(bar, 8.0, c.card);
        let q = rect(bar.x, bar.bottom() - (bar.h * v).max(if v > 0.0 { 8.0 } else { 0.0 }), bar.w, (bar.h * v).max(8.0));
        if v > 0.0 {
            ui.p.fill(q, 8.0, if d == day { c.accent } else { c.accent.alpha(0.38) });
        }
        ui.center(
            weekday_short(d.weekday()).trim_end_matches('.'),
            rect(r.x - 4.0, r.bottom() - 19.0, r.w + 8.0, 16.0),
            11.0,
            if d == day { 600 } else { 400 },
            if d == day { c.text } else { c.faint },
        );
        if d <= today {
            ui.spot(r, &format!("{}: {}", weekday(d.weekday()), span(st.screen.total(d))), 9.0, Act::ScreenDay(d.days() - today.days())).role = Role::Radio(d == day);
        }
    }
    let top = st.screen.top(day, 6);
    if top.is_empty() {
        ui.text(tr("Nothing recorded that day"), a.cut_top(38.0), 13.0, 400, c.faint);
    }
    for (id, s) in top {
        let mut r = a.cut_top(38.0);
        ui.picture(&IconRef::App(id.clone()), r.cut_left(26.0).center(24.0, 24.0));
        r.cut_left(10.0);
        ui.right(&span(s), r.cut_right(74.0), 12.5, 600, c.text);
        ui.text(&st.app_name(&id), r, 13.0, 400, c.text);
    }
}

/// A preview represents the whole app. Never guess between two sessions or use the current player as a fallback.
fn preview_player<'a>(st: &'a State, id: &str) -> Option<&'a Player> {
    if !st.cfg.home.media || st.players.is_empty() {
        return None;
    }
    let windows = st.wins.iter().filter_map(|w| Some((st.owner.get(&w.hwnd)?.as_str(), w.aumid.as_str(), w.exe.as_str())));
    let mut matches = st.players.iter().filter(|p| smooth_core::tasks::media_owner(&p.app, windows.clone()) == Some(id));
    let p = matches.next()?;
    (matches.next().is_none() && (p.can_prev || p.can_play_pause || p.can_next)).then_some(p)
}

/// All windows of one app, as live pictures.
fn app_windows(ui: &mut Ui, id: &str) {
    let (st, c) = (ui.st, ui.c);
    let list = st.windows_on(id, ui.ctx.monitor);
    let mut area = ui.p.area();
    let player = preview_player(st, id);
    if let Some(p) = player {
        let keys = area.cut_bottom(TRANSPORT).offset(0.0, -10.0);
        let cmd = |b| Cmd::Preview(p.key, b);
        let toggle = if p.playing { Button::Pause } else { Button::Play };
        super::home::transport_keys(ui, keys, p.playing, p.can_prev.then(|| cmd(Button::Previous)), p.can_play_pause.then(|| cmd(toggle)), p.can_next.then(|| cmd(Button::Next)));
    }
    let rows = list.len().div_ceil(4).max(1);
    let step = ((area.h - 20.0) / rows as f32).min(176.0);
    for (n, w) in list.iter().enumerate() {
        let r = rect(13.0 + (n % 4) as f32 * 236.0, 13.0 + (n / 4) as f32 * step, PREVIEW.0, step - 6.0);
        let on = w.hwnd == st.active;
        if on {
            ui.p.fill(r, 15.0, c.accent.alpha(0.18));
        }
        ui.spot(r, &w.title, 15.0, Act::Window(w.hwnd)).role = Role::Radio(on);
        preview(ui, w, r, true, player);
    }
}
/// The name of a window and what it looks like now. `closes`: with a button for that.
fn preview(ui: &mut Ui, w: &Win, r: Rect, closes: bool, player: Option<&Player>) {
    let mut h = rect(r.x + 10.0, r.y + 4.0, r.w - 14.0, 28.0);
    let x = h.cut_right(26.0);
    if closes {
        ui.icon_button(x.center(24.0, 24.0), g::CLOSE, &format!("{} {}", tr("Close"), w.title), Act::CloseWindow(w.hwnd));
        let m = h.cut_right(26.0);
        let (mg, ml) = if w.minimized { (g::RESTORE, tr("Restore")) } else { (g::MINIMIZE, tr("Minimize")) };
        ui.icon_button(m.center(24.0, 24.0), mg, &format!("{ml} {}", w.title), Act::MinimizeWindow(w.hwnd));
    }
    ui.text(&w.title, h, 12.0, 400, ui.c.text);
    let shot = rect(r.x + 8.0, r.y + 34.0, r.w - 16.0, r.h - 42.0);
    if shot.h <= 0.0 {
        return;
    }
    ui.p.fill(shot, 9.0, ui.c.card);
    if w.minimized {
        if let (Some(p), Some(t), Some(cover)) = (player, &ui.st.track, &ui.st.cover) {
            if shot.h > 24.0 && p.app.eq_ignore_ascii_case(&t.app) {
                let side = (shot.h - 16.0).min(104.0);
                let tint = music_color(ui.st);
                ui.p.fill_gradient(shot, 9.0, &[(0.0, tint.alpha(0.26)), (1.0, tint.alpha(0.08))], true);
                ui.p.image(&cover.1, shot.center(side, side), 10.0, 1.0);
                return;
            }
        }
        // The window manager keeps the last picture of it, which covers this. One that was never open has none.
        if let Some(id) = ui.st.owner.get(&w.hwnd) {
            ui.picture(&IconRef::App(id.clone()), shot.center(40.0, 40.0));
        }
    }
    ui.out.thumbs.push((w.hwnd, shot));
}

pub fn body(ui: &mut Ui, w: &What) {
    let st = ui.st;
    let mut a = ui.p.area();
    if matches!(w, What::Widget(Island::Ai) | What::DesktopWidget(DesktopWidget::Ai)) {
        let all: Vec<_> = plans(st).cloned().collect();
        let now = utc(st);
        for (i, p) in all.iter().enumerate() {
            if i > 0 {
                let sep = a.cut_top(DESK_GAP);
                ui.p.fill(rect(sep.x, sep.y + (DESK_GAP - 1.0) / 2.0, sep.w, 1.0), 0.5, ui.c.line);
            }
            plan_compact(ui, a.cut_top(plan_height_compact(p, now)), p);
        }
        return;
    }
    if *w == What::Widget(Island::Apps) {
        return more_apps(ui);
    }
    if *w != What::Widget(Island::Wallpaper) {
        return;
    }
    for row in st.wallpapers.chunks(3) {
        for (p, r) in row.iter().zip(a.cut_top(88.0).columns(3, 8.0)) {
            let r = rect(r.x, r.y, r.w, r.h - 8.0);
            match st.icon(&format!("wall:{p}")) {
                Some(b) => ui.p.image(&b, r, 12.0, 1.0),
                None => ui.p.fill(r, 12.0, ui.c.card),
            }
            let name = smooth_platform::util::file_stem(p);
            ui.spot(r, &name, 12.0, Act::Wallpaper(p.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_fit_the_last_warning_and_scroll_only_at_the_screen_edge() {
        let mut st = example();
        let ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
        let panel = What::Widget(Island::Ai);
        assert_eq!(size(&st, ctx, &panel).1, 32.0 + 36.0 + 140.0);
        for i in 1..=5 {
            let w = Window { label: String::new(), used: 87.0, resets_at: utc(&st) + 4000, length: 7200 };
            st.accounts.push(Plan { id: i.to_string(), windows: vec![w], spare: 1, ..Default::default() });
            let one = (DESK_HEAD + DESK_LIMIT).max(44.0) + 3.0 + 2.0 * DESK_LINE;
            let cards = i as f32 * one + (i - 1) as f32 * DESK_GAP;
            assert_eq!(plans_height_compact(&st), cards);
            assert_eq!(size(&st, ctx, &panel).1, 32.0 + 36.0 + cards);
        }
        assert_eq!(size(&st, Ctx { h: 420.0, ..ctx }, &panel).1, 330.0);
        st.cfg.ai.accounts.insert("5".into(), Seat::Hidden);
        assert_eq!(plans(&st).count(), 4);
        assert_eq!(size(&st, ctx, &panel).1, 32.0 + 36.0 + plans_height_compact(&st));
        let desk_ai = What::DesktopWidget(DesktopWidget::Ai);
        let desk_gh = What::DesktopWidget(DesktopWidget::Github);
        assert!(size(&st, ctx, &desk_ai).0 < size(&st, ctx, &panel).0);
        assert!(size(&st, ctx, &desk_gh).0 < size(&st, ctx, &What::Widget(Island::Github)).0);
    }

    #[test]
    fn plan_app_resolves_codex_gemini_and_claude_icons() {
        let mut st = example();
        st.apps.push(smooth_platform::apps::App { id: "OpenAI.Codex_2p2nqsd0c76g0!App".into(), name: "ChatGPT".into(), ..Default::default() });
        st.apps.push(smooth_platform::apps::App { id: "electron.app.Antigravity".into(), name: "Antigravity".into(), ..Default::default() });
        st.apps.push(smooth_platform::apps::App { id: "Claude_pzs8sxrjxfjjc!Claude".into(), name: "Claude".into(), ..Default::default() });
        let codex = Plan { id: "codex".into(), name: "Codex".into(), maker: "Codex".into(), ..Default::default() };
        let gemini = Plan { id: "gemini".into(), name: "Antigravity".into(), maker: "Gemini".into(), ..Default::default() };
        let claude = Plan { id: "claude".into(), name: "Claude".into(), maker: "Claude".into(), ..Default::default() };
        assert_eq!(plan_app(&st, &codex).map(|a| a.id.as_str()), Some("OpenAI.Codex_2p2nqsd0c76g0!App"));
        assert_eq!(plan_app(&st, &gemini).map(|a| a.id.as_str()), Some("electron.app.Antigravity"));
        assert_eq!(plan_app(&st, &claude).map(|a| a.id.as_str()), Some("Claude_pzs8sxrjxfjjc!Claude"));
    }

    fn example() -> State {
        let mut st = State::new(Default::default(), smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.owner.insert(1, "Player".into());
        st.wins.push(Win { hwnd: 1, title: "Other.exe".into(), aumid: "Player.Id".into(), exe: r"C:\Apps\Player.exe".into(), pid: 1, minimized: false, monitor: 1 });
        for (key, app) in [(1, "Other.exe"), (2, "player.EXE")] {
            st.players.push(Player { key, app: app.into(), playing: key == 1, can_play_pause: true, can_prev: false, can_next: false });
        }
        st
    }

    #[test]
    fn shared_executable_does_not_target_another_profile() {
        let mut st = example();
        st.owner.insert(2, "Work".into());
        st.wins.push(Win { hwnd: 2, aumid: "Work.Id".into(), ..st.wins[0].clone() });
        assert!(preview_player(&st, "Player").is_none());
        assert!(preview_player(&st, "Work").is_none());
        st.players[1].app = "Work.Id".into();
        assert!(preview_player(&st, "Player").is_none());
        assert_eq!(preview_player(&st, "Work").unwrap().key, 2);
    }

    #[test]
    fn whole_numbers_have_no_zero_behind_them() {
        assert_eq!([80 << 20, 900 << 20, 3 << 29, 16 << 30].map(bytes), ["80 MB", "900 MB", "1.5 GB", "16 GB"]);
        assert_eq!([0.0, 0.004, 0.06, 0.0999, 0.12].map(share), ["0%", "0.4%", "6%", "10%", "12%"]);
    }

    #[test]
    fn preview_targets_the_owner_even_when_paused() {
        let mut st = example();
        assert_eq!(preview_player(&st, "Player").unwrap().key, 2);
        assert!(preview_player(&st, "Unrelated").is_none());
        for name in ["PLAYER.ID", "player", r"C:\Apps\Player.exe"] {
            st.players[1].app = name.into();
            assert_eq!(preview_player(&st, "Player").unwrap().key, 2);
        }
        st.players.pop();
        assert!(preview_player(&st, "Player").is_none());
    }

    #[test]
    fn preview_has_no_controls_for_ambiguous_disabled_or_read_only_sessions() {
        let mut st = example();
        st.players[0].app = "Player.exe".into();
        assert!(preview_player(&st, "Player").is_none());
        st.players.pop();
        st.cfg.home.media = false;
        assert!(preview_player(&st, "Player").is_none());
        st.cfg.home.media = true;
        st.players[0].can_play_pause = false;
        assert!(preview_player(&st, "Player").is_none());
        st.players[0].can_next = true;
        assert!(preview_player(&st, "Player").is_some());
    }

    #[test]
    fn preview_reserves_one_row_per_app_and_respects_screen_height() {
        let mut st = example();
        let mut ctx = Ctx { w: 1366.0, h: 768.0, monitor: 1, apps: 1 };
        let what = What::Windows("Player".into());
        let height = size(&st, ctx, &what).1;
        st.cfg.home.media = false;
        assert_eq!(height, size(&st, ctx, &what).1 + TRANSPORT);
        st.cfg.home.media = true;
        ctx.h = 300.0;
        assert_eq!(size(&st, ctx, &what).1, 210.0);
    }

    #[test]
    fn minimized_windows_have_a_picture_too_unless_they_play() {
        use windows::Win32::System::WinRT::*;
        // The compositor wants one on its thread.
        let queue = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
        let _queue = unsafe { CreateDispatcherQueueController(queue) }.unwrap();
        let gfx = smooth_compose::Gfx::new().unwrap();
        let ctx = Ctx { w: 1920.0, h: 1080.0, monitor: 1, apps: 1 };
        let what = What::Windows("Player".into());
        let shown = |st: &State| {
            let (w, h) = size(st, ctx, &what);
            let mut list = vec![];
            gfx.offscreen(w.ceil() as u32, h.ceil() as u32, 1.0, |p| {
                p.inner(rect(0.0, 0.0, w, h), |p| {
                    let mut ui = Ui::new(p, st, ctx);
                    draw(&mut ui, &what);
                    list = ui.out.thumbs.iter().map(|t| t.0).collect();
                })
            })
            .unwrap();
            list
        };
        let mut st = example();
        let open = shown(&st);
        st.wins.iter_mut().for_each(|w| w.minimized = true);
        assert!(!open.is_empty());
        assert_eq!(shown(&st), open);
        // The cover of what plays says more than the window did.
        let app = st.wins[0].aumid.clone();
        st.players[1].app = app.clone();
        st.cover = Some((std::sync::Arc::new(smooth_platform::image::Pixels { w: 1, h: 1, bgra: vec![255; 4] }), smooth_compose::Bitmap::new(1, 1, vec![255; 4]), None));
        st.track = Some(smooth_platform::media::Track {
            app,
            title: "Song".into(),
            artist: String::new(),
            cover: None,
            playing: true,
            position: 0.0,
            duration: 0.0,
            at: std::time::Instant::now(),
            can_next: true,
            can_prev: true,
            can_seek: false,
            sources: 1,
        });
        assert!(shown(&st).is_empty());
    }
}
