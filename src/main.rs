#![windows_subsystem = "windows"]
mod actions;
mod chrome;
mod frame;
mod monitor;
mod motion;
mod native;
mod performance;
mod release;
mod table;
mod update;
mod views;
use actions::{Command, Dialog};
use chrome::{Colors, row, tool};
mod desktop;
use egui::{Frame, *};
use monitor::{Feed, Request, Snapshot};
use motion::Animated;
use std::{collections::HashMap, time::Duration};
use table::{Table, Target};
const PAGES: [&str; 8] = [
    "Processes",
    "Performance",
    "App history",
    "Startup apps",
    "Users",
    "Details",
    "Services",
    "Settings",
];
const SYMBOLS: [&str; 8] = [
    "\u{e8a9}", "\u{e9d9}", "\u{e81c}", "\u{e7e8}", "\u{e716}", "\u{e8fd}", "\u{e90f}", "\u{e713}",
];
fn main() -> Result<(), Box<dyn std::error::Error>> {
    desktop::run()
}
fn config() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("Gauge/settings.json")
}
#[derive(serde::Serialize, serde::Deserialize, PartialEq, Clone)]
#[serde(default)]
struct Prefs {
    updates: bool,
    light: bool,
    reduce: bool,
    tempo: f32,
    compact: bool,
    group: bool,
    top: bool,
    cores: bool,
    speed: u64,
    start: usize,
    dense: bool,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            updates: true,
            light: false,
            reduce: false,
            tempo: 1.,
            compact: false,
            group: true,
            top: false,
            cores: false,
            speed: 1000,
            start: 0,
            dense: false,
        }
    }
}
fn symbol(s: f32) -> FontId {
    FontId::new(s, FontFamily::Name("icons".into()))
}
fn fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let dir = std::path::PathBuf::from(
        std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into()),
    )
    .join("Fonts");
    for (name, family) in [
        ("segoeui.ttf", FontFamily::Proportional),
        ("consola.ttf", FontFamily::Monospace),
        ("segmdl2.ttf", FontFamily::Name("icons".into())),
    ] {
        if let Ok(bytes) = std::fs::read(dir.join(name)) {
            fonts
                .font_data
                .insert(name.into(), FontData::from_owned(bytes).into());
            fonts
                .families
                .entry(family)
                .or_default()
                .insert(0, name.into());
        }
    }
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    fonts
        .families
        .entry(FontFamily::Name("icons".into()))
        .or_insert(fallback);
    fonts.font_data.insert(
        "fredoka".into(),
        FontData::from_static(include_bytes!("../assets/FredokaOne-Regular.ttf")).into(),
    );
    fonts
        .families
        .get_mut(&FontFamily::Proportional)
        .unwrap()
        .insert(0, "fredoka".into());
    ctx.set_fonts(fonts)
}
struct App {
    updater: update::Updater,
    p: Prefs,
    page: usize,
    query: String,
    table: Table,
    snap: Snapshot,
    feed: Feed,
    icons: HashMap<String, TextureHandle>,
    logo: TextureHandle,
    dialog: Option<Dialog>,
    chart: usize,
    toast: Option<(String, f64)>,
    focus_search: bool,
    pending_service: Option<std::sync::mpsc::Receiver<std::io::Result<()>>>,
    last: f64,
}
impl App {
    fn new(ctx: &Context, icon: IconData) -> Self {
        fonts(ctx);
        let p = std::fs::read(config())
            .ok()
            .and_then(|b| serde_json::from_slice::<Prefs>(&b).ok())
            .filter(|p| {
                p.start < 7
                    && (0.5..=2.).contains(&p.tempo)
                    && matches!(p.speed, 0 | 500 | 1000 | 2000 | 4000)
            })
            .unwrap_or_default();
        let page = std::env::args()
            .nth(1)
            .and_then(|a| {
                PAGES
                    .iter()
                    .position(|p| p.eq_ignore_ascii_case(a.trim_start_matches('-')))
            })
            .unwrap_or(p.start);
        let feed = Feed::new(ctx.clone(), p.speed);
        if p.top {
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop))
        }
        let mut app = Self {
            updater: Default::default(),
            feed,
            p,
            page,
            query: String::new(),
            table: Table::default(),
            snap: Snapshot::default(),
            icons: HashMap::new(),
            logo: ctx.load_texture(
                "Gauge",
                ColorImage::from_rgba_unmultiplied([64, 64], &icon.rgba),
                Default::default(),
            ),
            dialog: None,
            chart: 0,
            toast: None,
            focus_search: false,
            pending_service: None,
            last: 0.,
        };
        app.navigate(page);
        app
    }
    fn request(&self, r: Request) {
        let _ = self.feed.tx.send(r);
    }
    fn navigate(&mut self, page: usize) {
        self.page = page;
        self.query.clear();
        self.table.reset(page);
        self.request(Request::Page(page))
    }
    fn notify(&mut self, ctx: &Context, s: impl ToString) {
        self.toast = Some((s.to_string(), ctx.input(|i| i.time) + 4.));
        ctx.request_repaint_after(Duration::from_secs(4))
    }
    fn style(&self, ctx: &Context, c: Colors) {
        let mut v = if self.p.light {
            Visuals::light()
        } else {
            Visuals::dark()
        };
        v.override_text_color = Some(c.fg);
        v.window_fill = c.bg;
        v.panel_fill = c.bg;
        v.extreme_bg_color = c.bar;
        v.widgets.inactive.bg_fill = c.hover;
        v.widgets.inactive.weak_bg_fill = c.hover;
        v.widgets.hovered.weak_bg_fill = c.edge;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, c.edge);
        v.selection.bg_fill = motion::mix(c.hover, c.accent, 0.22);
        v.selection.stroke = Stroke::new(1_f32, c.accent);
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.active,
            &mut v.widgets.hovered,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(8);
            w.bg_stroke = Stroke::NONE;
            w.fg_stroke = Stroke::new(1.4_f32, c.fg);
            w.expansion = 0.;
        }
        v.window_stroke = Stroke::new(1_f32, c.edge);
        v.window_corner_radius = CornerRadius::same(15);
        v.menu_corner_radius = CornerRadius::same(12);
        ctx.style_mut(|s| {
            s.visuals = v;
            s.animation_time = if self.p.reduce {
                0.
            } else {
                0.16 / self.p.tempo
            };
            s.spacing.button_padding = vec2(11., 7.);
            s.spacing.item_spacing = vec2(7., 6.);
            s.text_styles
                .insert(TextStyle::Button, FontId::proportional(14.));
            s.text_styles
                .insert(TextStyle::Body, FontId::proportional(14.));
        });
    }
    fn frame(&mut self, ui: &mut Ui, c: Colors, max: bool) {
        let ctx = ui.ctx().clone();
        let area = ui.available_rect_before_wrap();
        let title = Rect::from_min_size(area.min, vec2(area.width(), 50.));
        let center =
            Rect::from_center_size(title.center(), vec2((area.width() * 0.38).min(440.), 34.));
        let left = Rect::from_min_size(title.min + vec2(5., 0.), vec2(148., 50.));
        row(ui, left, |ui| {
            if tool(ui, "Menu", c) {
                self.p.compact = !self.p.compact
            }
            ui.image((self.logo.id(), Vec2::splat(25.)));
            ui.add_space(1.);
            ui.label(RichText::new("Gauge").size(19.));
        });
        let right = Rect::from_min_max(pos2(area.right() - 135., area.top()), title.max);
        row(ui, right, |ui| {
            if tool(ui, "Minimize", c) {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true))
            }
            if tool(ui, if max { "Restore" } else { "Maximize" }, c) {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!max))
            }
            if tool(ui, "Close", c) {
                ctx.send_viewport_cmd(ViewportCommand::Close)
            }
        });
        let searchable = !matches!(self.page, 1 | 7);
        let gap = if searchable {
            center
        } else {
            Rect::from_center_size(title.center(), Vec2::ZERO)
        };
        for (k, x, y) in [
            (0, left.right(), gap.left()),
            (1, gap.right(), right.left()),
        ] {
            let drag = ui.interact(
                Rect::from_min_max(pos2(x, title.top()), pos2(y, title.bottom())),
                Id::new(("drag", k)),
                Sense::click_and_drag(),
            );
            if drag.drag_started() {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag)
            }
            if drag.double_clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!max))
            }
        }
        if searchable {
            ui.painter().rect_filled(center, 10, c.hover);
            row(ui, center, |ui| {
                ui.add_space(10.);
                ui.label(RichText::new("\u{e721}").font(symbol(15.)).color(c.dim));
                let r = ui.add(
                    TextEdit::singleline(&mut self.query)
                        .id(Id::new("search"))
                        .frame(false)
                        .desired_width(center.width() - 76.)
                        .hint_text("Search name, PID or path"),
                );
                if self.focus_search {
                    r.request_focus();
                    self.focus_search = false
                }
                if r.changed() {
                    self.table.dirty = true
                }
                if !self.query.is_empty() && ui.button("×").animated(ui).clicked() {
                    self.query.clear();
                    self.table.dirty = true
                }
            });
        }
        let expanded = motion::phase(&ctx, "sidebar", !self.p.compact, &self.p);
        let rail = 62. + 137. * expanded;
        let top = title.bottom() + 7.;
        for (i, label) in PAGES.iter().enumerate() {
            let y = if i == 7 {
                area.bottom() - 53.
            } else {
                top + i as f32 * 48.
            };
            let rect = Rect::from_min_size(pos2(area.left() + 6., y), vec2(rail - 12., 42.));
            let res = ui.interact(rect, Id::new(("page", i)), Sense::click());
            let t = motion::phase(&ctx, &format!("nav{i}"), i == self.page, &self.p);
            let hover = ctx.animate_bool_with_time(
                res.id.with("hover"),
                res.hovered(),
                ui.style().animation_time,
            );
            let p = ui.painter();
            p.rect_filled(
                rect,
                11,
                motion::mix(motion::mix(c.bar, c.bg, hover), c.hover, t),
            );
            if t > 0. {
                p.rect_filled(
                    Rect::from_center_size(rect.left_center() + vec2(2., 0.), vec2(3., 21. * t)),
                    2,
                    c.accent,
                );
            }
            let color = motion::mix(c.dim, c.fg, t.max(hover));
            p.text(
                rect.left_center() + vec2(24., 0.),
                Align2::CENTER_CENTER,
                SYMBOLS[i],
                symbol(18.),
                motion::mix(color, c.accent, t),
            );
            if expanded > 0. {
                p.with_clip_rect(rect).text(
                    rect.left_center() + vec2(47., 0.),
                    Align2::LEFT_CENTER,
                    *label,
                    FontId::proportional(15.),
                    color.gamma_multiply(expanded),
                );
            }
            if res.clicked() {
                self.navigate(i)
            }
            if self.p.compact {
                res.on_hover_text(*label);
            }
        }
        let body = Rect::from_min_max(pos2(area.left() + rail + 5., top), area.max - vec2(5., 5.));
        ui.painter().rect_filled(body, 15, c.bg);
        let body = body.shrink2(vec2(17., 10.));
        ui.scope_builder(UiBuilder::new().max_rect(body).id_salt(self.page), |ui| {
            ui.set_clip_rect(body);
            motion::entrance(ui);
            self.toolbar(ui, c);
            ui.add_space(7.);
            let r = ui.available_rect_before_wrap();
            let foot = Rect::from_min_max(pos2(r.left(), r.bottom() - 27.), r.max);
            row(ui, foot, |ui| {
                if self.updater.ready() {
                    if ui.button("Restart To Update").animated(ui).clicked() {
                        self.updater.restart(ui.ctx())
                    }
                    ui.weak(&self.updater.message);
                    return;
                }
                let now = ui.input(|i| i.time);
                let status = if self.updater.busy() {
                    self.updater.message.clone()
                } else if let Some((s, end)) = &self.toast
                    && now < *end
                {
                    s.clone()
                } else if !self.snap.error.is_empty() {
                    self.snap.error.clone()
                } else if self.page == 2 {
                    "Since Gauge opened   ·   Process read and write totals".into()
                } else if self.page == 3 {
                    "Run entries and Startup folders".into()
                } else if self.page == 6 {
                    format!("{} services", self.snap.services.len())
                } else {
                    format!(
                        "{} processes     ·     Up {}",
                        self.snap.tasks.len(),
                        monitor::duration(self.snap.uptime)
                    )
                };
                ui.add_sized(
                    [ui.available_width() - 142., 24.],
                    Label::new(RichText::new(status).size(12.).color(c.dim))
                        .truncate()
                        .halign(Align::Min),
                );
                let speed = if self.p.speed == 0 {
                    "Paused".into()
                } else {
                    format!("Live   ·   {:.1} s", self.p.speed as f32 / 1000.)
                };
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            Button::new(
                                RichText::new(speed).size(12.).color(if self.p.speed == 0 {
                                    c.dim
                                } else {
                                    c.accent
                                }),
                            )
                            .frame(false),
                        )
                        .on_hover_text("Pause or resume updates")
                        .clicked()
                    {
                        self.pause()
                    }
                });
            });
            let rect = r.with_max_y(foot.top() - 4.);
            ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                ui.set_clip_rect(rect);
                if self.page == 7 {
                    self.settings(ui, c)
                } else if self.snap.tasks.is_empty() {
                    ui.centered_and_justified(|ui| {
                        ui.spinner();
                    });
                } else if self.page == 1 {
                    self.performance(ui, c)
                } else {
                    self.grid(ui, c)
                }
            });
        });
    }
    fn pause(&mut self) {
        self.p.speed = if self.p.speed == 0 { 1000 } else { 0 }
    }
}
impl App {
    fn update(&mut self, ctx: &Context) {
        let old = self.p.clone();
        while let Ok(mut snapshot) = self.feed.rx.try_recv() {
            self.icons.extend(snapshot.icons.drain(..));
            self.snap = snapshot;
            self.last = ctx.input(|i| i.time);
            self.table.dirty = true;
        }
        if let Some(rx) = &self.pending_service
            && let Ok(result) = rx.try_recv()
        {
            self.pending_service = None;
            self.finish(ctx, result)
        }
        if self.dialog.is_none() {
            if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::F)) {
                self.focus_search = true
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::N)) {
                self.dialog = Some(Dialog::run())
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F5)) {
                self.request(Request::Refresh)
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                self.query.clear();
                self.table.dirty = true;
            }
            if !ctx.wants_keyboard_input() {
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Space)) {
                    self.pause()
                }
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete))
                    && matches!(self.table.selected, Target::Process(_) | Target::Group(_))
                {
                    self.command(ctx, Command::End)
                }
            }
        }
        let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let c = Colors::animated(ctx, &self.p);
        self.style(ctx, c);
        CentralPanel::default()
            .frame(
                Frame::new()
                    .inner_margin(5)
                    .corner_radius(if max { 0 } else { 15 })
                    .fill(c.bar),
            )
            .show(ctx, |ui| self.frame(ui, c, max));
        self.modal(ctx, c);
        if !max {
            chrome::resize(ctx)
        }
        if old != self.p {
            if old.speed != self.p.speed {
                self.request(Request::Speed(self.p.speed))
            }
            if old.top != self.p.top {
                ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if self.p.top {
                    WindowLevel::AlwaysOnTop
                } else {
                    WindowLevel::Normal
                }))
            }
            self.table.dirty = true;
            let path = config();
            if let Err(e) = std::fs::create_dir_all(path.parent().unwrap())
                .and_then(|_| std::fs::write(&path, serde_json::to_vec_pretty(&self.p).unwrap()))
            {
                self.notify(ctx, e)
            }
            ctx.request_repaint();
        }
    }
}
