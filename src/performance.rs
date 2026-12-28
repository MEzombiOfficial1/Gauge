use super::*;
use monitor::{Metric, bytes};
use std::collections::VecDeque;
fn tint(kind: usize, light: bool) -> Color32 {
    let rgb = if light {
        [0x048065u32, 0x3271c8, 0xb65c10, 0x7955cc, 0xc34075]
    } else {
        [0x72e2bb, 0x83b9ff, 0xf6b779, 0xc19aff, 0xf790ae]
    };
    let [_, r, g, b] = rgb[kind].to_be_bytes();
    Color32::from_rgb(r, g, b)
}
fn limit(m: &Metric) -> f32 {
    if m.percent {
        100.
    } else {
        let max = m.values.iter().copied().fold(1024_f32, f32::max);
        2_f32.powf(max.log2().ceil())
    }
}
fn graph(
    p: &Painter,
    r: Rect,
    values: &VecDeque<f32>,
    max: f32,
    color: Color32,
    grid: bool,
    progress: f32,
) {
    let p = p.with_clip_rect(r);
    if grid {
        let s = Stroke::new(1_f32, color.gamma_multiply(0.13));
        for n in 0..=12 {
            let x = r.left() + n as f32 / 12. * r.width();
            p.vline(x, r.y_range(), s);
        }
        for n in 0..=8 {
            let y = r.top() + n as f32 / 8. * r.height();
            p.hline(r.x_range(), y, s);
        }
    }
    let mut points = Vec::with_capacity(values.len());
    let mut mesh = Mesh::default();
    for (i, &v) in values.iter().rev().enumerate() {
        let x = r.right() - (i as f32 - 1. + progress).max(0.) * r.width() / 59.;
        let v = if i == 0 && values.len() > 1 {
            egui::lerp(values[values.len() - 2]..=v, progress)
        } else {
            v
        };
        let pt = pos2(
            x,
            r.bottom() - 1. - (r.height() - 3.) * (v / max).clamp(0., 1.),
        );
        points.push(pt);
        mesh.colored_vertex(pt, color.gamma_multiply(0.27));
        mesh.colored_vertex(pos2(x, r.bottom()), color.gamma_multiply(0.025));
        if i > 0 {
            let a = (i * 2) as u32;
            mesh.add_triangle(a - 2, a - 1, a);
            mesh.add_triangle(a - 1, a, a + 1);
        }
    }
    if points.len() >= 2 {
        p.add(Shape::mesh(mesh));
        p.add(Shape::line(
            points,
            Stroke::new(if grid { 2_f32 } else { 1.35_f32 }, color),
        ));
    } else if let Some(pt) = points.first() {
        p.circle_filled(*pt, 2., color);
    }
}
impl App {
    pub fn performance(&mut self, ui: &mut Ui, c: Colors) {
        let area = ui.available_rect_before_wrap();
        if self.snap.charts.is_empty() {
            ui.spinner();
            return;
        }
        let progress = if self.p.reduce || self.p.speed == 0 {
            1.
        } else {
            motion::smooth(((ui.input(|i| i.time) - self.last) as f32 / 0.18).clamp(0., 1.))
        };
        if progress < 1. {
            ui.ctx().request_repaint()
        }
        let side = area.with_max_x(area.left() + if area.width() > 790. { 238. } else { 187. });
        ui.scope_builder(UiBuilder::new().max_rect(side), |ui| {
            ScrollArea::vertical().id_salt("metrics").show(ui, |ui| {
                for (i, m) in self.snap.charts.iter().enumerate() {
                    let (rect, res) =
                        ui.allocate_exact_size(vec2(side.width() - 9., 74.), Sense::click());
                    let p = ui.painter();
                    let on = ui.ctx().animate_bool_with_time(
                        res.id,
                        self.chart == i,
                        ui.style().animation_time,
                    );
                    let hover = ui.ctx().animate_bool_with_time(
                        res.id.with("hover"),
                        res.hovered(),
                        ui.style().animation_time,
                    );
                    let color = tint(m.kind, self.p.light);
                    p.rect_filled(rect, 11, motion::mix(c.bg, c.hover, on.max(hover * 0.6)));
                    let gr =
                        Rect::from_center_size(rect.left_center() + vec2(44., 0.), vec2(66., 43.));
                    p.rect_stroke(
                        gr,
                        5,
                        Stroke::new(1_f32, color.gamma_multiply(0.36)),
                        StrokeKind::Inside,
                    );
                    graph(
                        p,
                        gr.shrink(2.),
                        &m.values,
                        limit(m),
                        color,
                        false,
                        progress,
                    );
                    let p = p.with_clip_rect(rect);
                    p.text(
                        rect.left_center() + vec2(89., -10.),
                        Align2::LEFT_CENTER,
                        &m.label,
                        FontId::proportional(15.),
                        c.fg,
                    );
                    p.text(
                        rect.left_center() + vec2(89., 12.),
                        Align2::LEFT_CENTER,
                        &m.text,
                        FontId::proportional(12.),
                        c.dim,
                    );
                    if res.on_hover_text(&m.model).clicked() {
                        self.chart = i;
                    }
                }
            });
        });
        self.chart = self.chart.min(self.snap.charts.len() - 1);
        let m = &self.snap.charts[self.chart];
        let color = tint(m.kind, self.p.light);
        let body = area.with_min_x(side.right() + 16.).shrink2(vec2(5., 6.));
        let p = ui.painter().with_clip_rect(body);
        let title = p.text(
            body.left_top(),
            Align2::LEFT_TOP,
            &m.label,
            FontId::proportional(27.),
            c.fg,
        );
        p.with_clip_rect(body.with_min_x(title.right() + 10.)).text(
            body.right_top() + vec2(0., 9.),
            Align2::RIGHT_TOP,
            &m.model,
            FontId::proportional(15.),
            c.dim,
        );
        let cols = if body.width() > 560. { 4 } else { 3 };
        let lines = m.stats.len().div_ceil(cols);
        let stat_h = if body.height() > 460. { 68. } else { 50. };
        let chart = body
            .with_min_y(body.top() + 66.)
            .with_max_y(body.bottom() - lines as f32 * stat_h - 40.);
        let max = limit(m);
        p.text(
            chart.left_top() - vec2(0., 6.),
            Align2::LEFT_BOTTOM,
            if m.percent {
                "Utilization"
            } else {
                "Throughput"
            },
            FontId::proportional(13.),
            c.dim,
        );
        p.text(
            chart.right_top() - vec2(0., 6.),
            Align2::RIGHT_BOTTOM,
            if m.percent {
                "100%".into()
            } else {
                format!("{}/s", bytes(max as f64))
            },
            FontId::proportional(13.),
            c.dim,
        );
        if self.p.cores && !m.cores.is_empty() {
            let across =
                ((m.cores.len() as f32 * chart.aspect_ratio()).sqrt().ceil() as usize).max(1);
            let down = m.cores.len().div_ceil(across);
            let size = chart.size() / vec2(across as f32, down as f32);
            for (i, values) in m.cores.iter().enumerate() {
                let r = Rect::from_min_size(
                    chart.min + vec2((i % across) as f32, (i / across) as f32) * size,
                    size,
                )
                .shrink(3.);
                graph(&p, r, values, max, color, true, progress);
                ui.interact(r, Id::new(("cpu", i)), Sense::hover())
                    .on_hover_text(format!("CPU {i}    {:.1}%", values.back().unwrap_or(&0.)));
            }
        } else {
            graph(&p, chart, &m.values, max, color, true, progress);
            if let Some(pos) = ui
                .ctx()
                .pointer_hover_pos()
                .filter(|pos| chart.contains(*pos))
            {
                let index = ((chart.right() - pos.x) / chart.width() * 59.).round() as usize;
                if let Some(value) = m.values.iter().rev().nth(index) {
                    p.vline(pos.x, chart.y_range(), Stroke::new(1_f32, c.dim));
                    let label = if m.percent {
                        format!("{value:.1}%")
                    } else {
                        format!("{}/s", bytes(*value as f64))
                    };
                    p.text(
                        pos2(
                            pos.x.clamp(chart.left() + 50., chart.right() - 50.),
                            chart.top() + 12.,
                        ),
                        Align2::CENTER_TOP,
                        label,
                        FontId::proportional(14.),
                        color,
                    );
                }
            }
        }
        p.text(
            chart.left_bottom() + vec2(0., 8.),
            Align2::LEFT_TOP,
            "60 samples",
            FontId::proportional(12.),
            c.dim,
        );
        p.text(
            chart.right_bottom() + vec2(0., 8.),
            Align2::RIGHT_TOP,
            "Now",
            FontId::proportional(12.),
            c.dim,
        );
        for (i, (key, value)) in m.stats.iter().enumerate() {
            let x = body.left() + (i % cols) as f32 * body.width() / cols as f32;
            let y = chart.bottom() + 40. + (i / cols) as f32 * stat_h;
            p.text(
                pos2(x, y),
                Align2::LEFT_TOP,
                key,
                FontId::proportional(13.),
                c.dim,
            );
            p.text(
                pos2(x, y + 20.),
                Align2::LEFT_TOP,
                value,
                FontId::proportional(if body.width() > 520. { 21. } else { 16. }),
                if i == 0 { color } else { c.fg },
            );
        }
    }
}
