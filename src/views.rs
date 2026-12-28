use super::*;
fn button(ui: &mut Ui, label: &str, on: bool) -> bool {
    ui.add_enabled(on, Button::new(label))
        .animated(ui)
        .clicked()
}
fn menu(ui: &mut Ui, row: &table::Row, snap: &Snapshot) -> Option<Command> {
    motion::entrance(ui);
    ui.set_min_width(174.);
    let mut action = None;
    let mut item = |ui: &mut Ui, name: &str, cmd: Command, on: bool| {
        if button(ui, name, on) {
            action = Some(cmd);
            ui.close()
        }
    };
    match &row.target {
        Target::Group(_) | Target::Process(_) => {
            let task = snap
                .tasks
                .iter()
                .find(|t| row.target == Target::Process(t.key()));
            if let Some(t) = task {
                if t.window.handle != 0 {
                    item(ui, "Switch to", Command::Focus, true)
                }
                item(ui, "End task", Command::End, !t.protected());
                item(ui, "End process tree", Command::Tree, !t.protected());
                item(
                    ui,
                    if t.info.eco {
                        "Turn off efficiency"
                    } else {
                        "Efficiency mode"
                    },
                    Command::Eco,
                    !t.protected(),
                );
                ui.menu_button("Set priority", |ui| {
                    for (name, value) in native::PRIORITIES {
                        item(
                            ui,
                            name,
                            Command::Priority(value),
                            !t.protected() && value != t.info.priority,
                        )
                    }
                });
                item(
                    ui,
                    "Set affinity",
                    Command::Affinity,
                    !t.protected() && t.info.available != 0,
                );
                item(ui, "Go to service(s)", Command::Services, true);
            } else {
                item(ui, "End group", Command::End, true);
                item(ui, "Efficiency mode", Command::Eco, true);
            }
            item(ui, "Go to details", Command::Details, true);
        }
        Target::Service(name) => {
            if let Some(s) = snap.services.iter().find(|s| s.name == *name) {
                for a in ["Start", "Stop", "Restart"] {
                    item(
                        ui,
                        a,
                        Command::Service(a),
                        if a == "Start" {
                            s.status == "Stopped"
                        } else {
                            s.status == "Running"
                        },
                    )
                }
                item(ui, "Go to details", Command::Details, s.pid != 0);
            }
        }
        Target::Session(_, _) => {
            item(ui, "Disconnect", Command::Session(false), true);
            item(ui, "Sign out", Command::Session(true), true);
        }
        Target::Startup(_, _) => item(
            ui,
            if row.cells[1].text == "Enabled" {
                "Disable"
            } else {
                "Enable"
            },
            Command::ToggleStartup,
            row.cells[1].text != "Unknown",
        ),
        _ => {}
    }
    if !row.path.is_empty() {
        item(ui, "Open file location", Command::Location, true);
        item(ui, "Properties", Command::Properties, true)
    }
    item(ui, "Copy row", Command::Copy, true);
    action
}
fn fitted(p: &Painter, r: Rect, s: &str, size: f32, color: Color32, right: bool) {
    let p = p.with_clip_rect(r);
    let font = FontId::proportional(size);
    p.text(
        if right {
            r.right_center()
        } else {
            r.left_center()
        },
        if right {
            Align2::RIGHT_CENTER
        } else {
            Align2::LEFT_CENTER
        },
        s,
        font,
        color,
    );
}
impl App {
    pub fn toolbar(&mut self, ui: &mut Ui, _c: Colors) {
        let ctx = ui.ctx().clone();
        let mut cmd = None;
        ui.horizontal(|ui| {
            ui.set_height(42.);
            ui.label(RichText::new(PAGES[self.page]).size(23.));
            let wide = ui.available_width() > 560.;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.page != 7 {
                    ui.menu_button("•••", |ui| {
                        motion::entrance(ui);
                        if button(ui, "Refresh     F5", true) {
                            self.request(Request::Refresh);
                            ui.close()
                        }
                        if button(
                            ui,
                            if self.p.speed == 0 {
                                "Resume updates"
                            } else {
                                "Pause updates"
                            },
                            true,
                        ) {
                            self.pause();
                            ui.close()
                        }
                        if button(ui, "Resource Monitor", true) {
                            if let Err(e) = native::launch("resmon.exe", "", false) {
                                self.notify(&ctx, e)
                            }
                            ui.close()
                        }
                        ui.checkbox(&mut self.p.top, "Always on top");
                        if button(ui, "Settings", true) {
                            self.navigate(7);
                            ui.close()
                        }
                    })
                    .response
                    .animated(ui);
                }
                let tasks = self.selected_tasks();
                let enabled = tasks.iter().any(|t| !t.protected());
                match self.page {
                    0 | 5 => {
                        if wide && button(ui, "Efficiency mode", enabled) {
                            cmd = Some(Command::Eco)
                        }
                        if button(ui, "End task", enabled) {
                            cmd = Some(Command::End)
                        }
                    }
                    1 => {
                        if self.chart == 0 {
                            ui.checkbox(&mut self.p.cores, "Logical processors");
                        }
                    }
                    2 => {
                        if button(ui, "Delete history", true) {
                            cmd = Some(Command::Reset)
                        }
                    }
                    3 => {
                        let selected = self
                            .table
                            .rows
                            .iter()
                            .find(|r| r.target == self.table.selected);
                        if button(
                            ui,
                            if selected.is_some_and(|r| r.cells[1].text == "Disabled") {
                                "Enable"
                            } else {
                                "Disable"
                            },
                            selected.is_some_and(|r| r.cells[1].text != "Unknown"),
                        ) {
                            cmd = Some(Command::ToggleStartup)
                        }
                        if button(ui, "Startup settings", true)
                            && let Err(e) = native::launch("ms-settings:startupapps", "", false)
                        {
                            self.notify(&ctx, e)
                        }
                    }
                    4 => {
                        if button(
                            ui,
                            "Disconnect",
                            matches!(self.table.selected, Target::Session(..)),
                        ) {
                            cmd = Some(Command::Session(false))
                        }
                    }
                    6 => {
                        if button(ui, "Open Services", true)
                            && let Err(e) = native::launch("services.msc", "", false)
                        {
                            self.notify(&ctx, e)
                        }
                        let service = self.selected_service();
                        for a in ["Restart", "Stop", "Start"] {
                            if button(
                                ui,
                                a,
                                self.pending_service.is_none()
                                    && service.is_some_and(|s| {
                                        if a == "Start" {
                                            s.status == "Stopped"
                                        } else {
                                            s.status == "Running"
                                        }
                                    }),
                            ) {
                                cmd = Some(Command::Service(a))
                            }
                        }
                    }
                    _ => {}
                }
                if self.page != 7
                    && (self.page != 6 || wide)
                    && button(ui, "+   Run new task", true)
                {
                    self.dialog = Some(Dialog::run())
                }
            });
        });
        if let Some(cmd) = cmd {
            self.command(&ctx, cmd)
        }
    }
    pub fn grid(&mut self, ui: &mut Ui, c: Colors) {
        if self.table.dirty {
            self.table
                .rebuild(self.page, &self.snap, &self.query, self.p.group)
        }
        let columns = table::columns(self.page);
        let summary = matches!(self.page, 0 | 4);
        let width = (ui.available_width() - 10.).max(60.);
        let min = columns.iter().map(|x| x.1).sum::<f32>();
        let scale = if self.page == 5 {
            1.
        } else {
            (width / min).clamp(0.82, 1.)
        };
        let mut widths = columns.iter().map(|col| col.1 * scale).collect::<Vec<_>>();
        let flexible = if self.page == 6 {
            2
        } else if self.page == 3 {
            3
        } else {
            0
        };
        widths[flexible] += (width - min * scale).max(0.);
        let total = widths.iter().sum::<f32>();
        let row_height = if self.p.dense { 30. } else { 38. };
        let mut command = None;
        let mut navigate = None;
        let ctx = ui.ctx().clone();
        let mut expand = None;
        let mut collapse = None;
        let mut selected = None;
        let mut sort = None;
        let view = ui.available_rect_before_wrap();
        let height = if summary { 62. } else { 40. };
        let mut xoffset = 0.;
        let body = view.with_min_y(view.top() + height + 4.);
        let mut jump = None;
        if self.table.scroll && !self.table.rows.is_empty() {
            jump = self
                .table
                .rows
                .iter()
                .position(|r| r.target == self.table.selected);
            if jump.is_some() {
                self.table.scroll = false
            }
        }
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            ui.set_clip_rect(body);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let mut scroll = ScrollArea::both()
                .auto_shrink(false)
                .id_salt(("table", self.page));
            if let Some(i) = jump {
                scroll = scroll
                    .vertical_scroll_offset((i as f32 * row_height - body.height() / 2.).max(0.))
            }
            let out = scroll.show_rows(ui, row_height, self.table.rows.len(), |ui, range| {
                ui.set_min_width(total);
                for i in range {
                    let data = &self.table.rows[i];
                    let (r, res) = ui.allocate_exact_size(vec2(total, row_height), Sense::click());
                    let p = ui.painter();
                    let active = data.target != Target::None && self.table.selected == data.target;
                    let highlight = ctx.animate_bool_with_time(
                        res.id.with("focus"),
                        active,
                        ui.style().animation_time,
                    );
                    let hover = ctx.animate_bool_with_time(
                        res.id.with("hot"),
                        res.hovered(),
                        ui.style().animation_time,
                    );
                    if data.heading {
                        let collapsed = self.table.collapsed[data.depth] && self.query.is_empty();
                        p.text(
                            r.left_center() + vec2(12., 0.),
                            Align2::CENTER_CENTER,
                            if collapsed { "\u{e76c}" } else { "\u{e70d}" },
                            symbol(11.),
                            c.dim,
                        );
                        p.text(
                            r.left_center() + vec2(29., 0.),
                            Align2::LEFT_CENTER,
                            &data.cells[0].text,
                            FontId::proportional(14.),
                            c.accent,
                        );
                        if res.clicked() {
                            collapse = Some(data.depth)
                        }
                        continue;
                    }
                    let base = motion::mix(c.bg, c.hover, hover * 0.68);
                    let base = motion::mix(base, motion::mix(c.hover, c.accent, 0.12), highlight);
                    p.rect_filled(r.shrink2(vec2(0., 1.)), 7, base);
                    if active {
                        p.rect_filled(
                            Rect::from_center_size(r.left_center() + vec2(1.5, 0.), vec2(3., 21.)),
                            2,
                            c.accent,
                        );
                    }
                    let mut x = r.left();
                    for (j, (cell, w)) in data.cells.iter().zip(&widths).enumerate() {
                        let cell_rect = Rect::from_min_size(pos2(x, r.top()), vec2(*w, r.height()));
                        x += w;
                        let mut rect = cell_rect.shrink2(vec2(12., 0.));
                        let mut color = c.fg;
                        if j == 0 {
                            rect.min.x += if data.depth == 1 { 32. } else { 0. };
                            if data.expandable {
                                let key = match &data.target {
                                    Target::Group(k) => k.clone(),
                                    Target::Session(id, _) => id.to_string(),
                                    _ => String::new(),
                                };
                                let open = self.table.expanded.contains(&key);
                                p.text(
                                    rect.left_center(),
                                    Align2::CENTER_CENTER,
                                    if open { "\u{e70d}" } else { "\u{e76c}" },
                                    symbol(11.),
                                    c.dim,
                                );
                                if res.double_clicked()
                                    || res.clicked()
                                        && res.hover_pos().is_some_and(|p| p.x < r.left() + 31.)
                                {
                                    expand = Some(key)
                                }
                            }
                            if matches!(self.page, 0 | 4) {
                                rect.min.x += 18.
                            }
                            let icon = Rect::from_center_size(
                                rect.left_center() + vec2(10., 0.),
                                Vec2::splat(21.),
                            );
                            if let Some(tex) = self.icons.get(&data.path) {
                                p.image(
                                    tex.id(),
                                    icon,
                                    Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                                    Color32::WHITE,
                                );
                            } else {
                                p.rect_filled(icon, 6, c.hover);
                                p.text(
                                    icon.center(),
                                    Align2::CENTER_CENTER,
                                    if self.page == 6 {
                                        "\u{e90f}"
                                    } else if matches!(data.target, Target::Session(..)) {
                                        "\u{e77b}"
                                    } else {
                                        "\u{e737}"
                                    },
                                    symbol(13.),
                                    c.dim,
                                );
                            }
                            rect.min.x += 32.;
                        }
                        let numeric = cell.value.is_some();
                        if summary && j >= 2 {
                            let value = cell.value.unwrap_or_default() as f32;
                            let level = match j {
                                2 | 5 => value / 22.,
                                3 => value / 1_500_000_000.,
                                _ => value / 7_000_000.,
                            };
                            let heat = motion::mix(
                                base,
                                c.accent,
                                0.035 + level.clamp(0., 1.).sqrt() * 0.22,
                            );
                            p.rect_filled(cell_rect.shrink2(vec2(1., 1.)), 4, heat);
                        }
                        if matches!(
                            cell.text.as_str(),
                            "Stopped" | "Disabled" | "N/A" | "Disconnected"
                        ) || cell.text == "Running" && self.page != 6
                        {
                            color = c.dim
                        }
                        if cell.text == "Efficiency"
                            || cell.text == "Enabled"
                            || cell.text == "Running" && self.page == 6
                        {
                            color = c.accent
                        }
                        if cell.text == "Not responding" {
                            color = c.red
                        }
                        fitted(
                            p,
                            rect,
                            &cell.text,
                            if j == 0 { 14. } else { 13. },
                            color,
                            numeric || summary && j >= 2,
                        );
                    }
                    if res.clicked() || res.secondary_clicked() {
                        selected = Some(data.target.clone())
                    }
                    if res.double_clicked()
                        && !data.expandable
                        && matches!(data.target, Target::Process(_))
                    {
                        navigate = Some(Command::Focus)
                    }
                    res.context_menu(|ui| {
                        if let Some(action) = menu(ui, data, &self.snap) {
                            selected = Some(data.target.clone());
                            command = Some(action);
                        }
                    });
                    if !data.hint.is_empty() || !data.path.is_empty() {
                        res.on_hover_text(format!("{}\n{}", data.hint, data.path).trim());
                    }
                }
            });
            xoffset = out.state.offset.x;
        });
        let header = Rect::from_min_size(view.min, vec2(view.width(), height));
        ui.painter().rect_filled(header, 9, c.bar);
        let mut x = header.left() - xoffset;
        for (i, ((label, _), width)) in columns.iter().zip(&widths).enumerate() {
            let r = Rect::from_min_size(pos2(x, header.top()), vec2(*width, height));
            x += width;
            let visible = r.intersect(header);
            if !visible.is_positive() {
                continue;
            }
            let response = ui.interact(visible, Id::new(("sort", self.page, i)), Sense::click());
            if response.clicked() {
                sort = Some(i)
            }
            let p = ui.painter().with_clip_rect(visible);
            let active = i == self.table.sort;
            let numeric = summary && i >= 2
                || self.page == 5 && matches!(i, 1 | 4 | 5 | 6 | 7 | 9 | 10 | 11)
                || self.page == 2 && i > 0
                || self.page == 6 && i == 1;
            let anchor = if numeric {
                Align2::RIGHT_CENTER
            } else {
                Align2::LEFT_CENTER
            };
            let at = if numeric {
                r.right() - 12.
            } else {
                r.left() + 12.
            };
            if summary && i >= 2 {
                let value = match i {
                    2 => format!("{:.0}%", self.snap.cpu),
                    3 => format!("{:.0}%", self.snap.memory),
                    4 => format!("{}/s", bytes_compact(self.snap.disk)),
                    _ => self.snap.gpu.map_or("N/A".into(), |v| format!("{v:.0}%")),
                };
                p.text(
                    pos2(at, r.top() + 19.),
                    anchor,
                    value,
                    FontId::proportional(if i == 4 { 16. } else { 19. }),
                    c.fg,
                );
            }
            let y = if summary && i >= 2 {
                r.bottom() - 17.
            } else {
                r.center().y
            };
            p.text(
                pos2(at, y),
                anchor,
                *label,
                FontId::proportional(13.),
                if active { c.accent } else { c.dim },
            );
            if active {
                p.text(
                    pos2(
                        if numeric {
                            r.left() + 9.
                        } else {
                            r.right() - 11.
                        },
                        y,
                    ),
                    Align2::CENTER_CENTER,
                    if self.table.descending {
                        "\u{e70d}"
                    } else {
                        "\u{e70e}"
                    },
                    symbol(10.),
                    c.accent,
                );
            }
            response.animated(ui);
        }
        if self.table.rows.is_empty() {
            ui.painter().text(
                body.center(),
                Align2::CENTER_CENTER,
                if self.query.is_empty() {
                    "No entries"
                } else {
                    "No matches"
                },
                FontId::proportional(16.),
                c.dim,
            );
        }
        if let Some(i) = sort {
            self.table.descending = if i == self.table.sort {
                !self.table.descending
            } else {
                columns[i].0 != "Name" && columns[i].0 != "User"
            };
            self.table.sort = i;
            self.table.dirty = true;
            ctx.request_repaint()
        }
        if let Some(i) = collapse {
            self.table.collapsed[i] = !self.table.collapsed[i];
            self.table.dirty = true;
            ctx.request_repaint()
        }
        if let Some(key) = expand {
            self.table.toggle(&key);
            ctx.request_repaint()
        }
        if let Some(target) = selected {
            self.table.selected = target;
            ctx.request_repaint()
        }
        if let Some(cmd) = command.or(navigate) {
            self.command(&ctx, cmd)
        }
    }
    pub fn settings(&mut self, ui: &mut Ui, c: Colors) {
        ScrollArea::vertical().show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(630.));
            ui.spacing_mut().item_spacing.y = 9.;
            ui.colored_label(c.accent, "Monitoring");
            ui.horizontal(|ui| {
                ui.label("Refresh speed");
                ComboBox::from_id_salt("refresh")
                    .selected_text(speed(self.p.speed))
                    .show_ui(ui, |ui| {
                        for ms in [500, 1000, 2000, 4000, 0] {
                            ui.selectable_value(&mut self.p.speed, ms, speed(ms));
                        }
                    });
            });
            ui.horizontal(|ui| {
                ui.label("Start page");
                ComboBox::from_id_salt("start")
                    .selected_text(PAGES[self.p.start])
                    .show_ui(ui, |ui| {
                        for (i, name) in PAGES[..7].iter().enumerate() {
                            ui.selectable_value(&mut self.p.start, i, *name);
                        }
                    });
            });
            motion::toggle(ui, "Group processes by executable", &mut self.p.group);
            motion::toggle(ui, "Always on top", &mut self.p.top);
            ui.add_space(6.);
            ui.colored_label(c.accent, "Appearance");
            motion::toggle(ui, "Light theme", &mut self.p.light);
            motion::toggle(ui, "Compact navigation", &mut self.p.compact);
            motion::toggle(ui, "Compact rows", &mut self.p.dense);
            motion::toggle(ui, "Reduce motion", &mut self.p.reduce);
            ui.add(
                Slider::new(&mut self.p.tempo, 0.5..=2.)
                    .text("Animation speed")
                    .step_by(0.1),
            );
            ui.add_space(10.);
            self.updater.controls(ui, &mut self.p.updates);
            ui.weak("Ctrl+F   Search     Ctrl+N   Run task     Space   Pause     F5   Refresh");
            ui.weak(format!(
                "Gauge {}     ·     64-bit Windows",
                env!("CARGO_PKG_VERSION")
            ));
            if button(ui, "Restore defaults", true) {
                self.p = Prefs::default()
            }
        });
    }
}
fn bytes_compact(n: f64) -> String {
    monitor::bytes(n).replace(' ', "")
}
fn speed(ms: u64) -> &'static str {
    match ms {
        0 => "Paused",
        500 => "High (0.5 s)",
        1000 => "Normal (1 s)",
        2000 => "Low (2 s)",
        _ => "Very low (4 s)",
    }
}
