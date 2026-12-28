use super::*;
#[derive(Clone, Copy)]
pub struct Colors {
    pub bg: Color32,
    pub fg: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub red: Color32,

    pub edge: Color32,
    pub bar: Color32,
    pub hover: Color32,
}
impl Colors {
    pub fn animated(ctx: &Context, p: &Prefs) -> Self {
        let t = motion::phase(ctx, "theme", p.light, p);
        let a = Self::new(false);
        let b = Self::new(true);
        Self {
            bg: motion::mix(a.bg, b.bg, t),
            fg: motion::mix(a.fg, b.fg, t),
            dim: motion::mix(a.dim, b.dim, t),
            accent: motion::mix(a.accent, b.accent, t),
            red: motion::mix(a.red, b.red, t),
            edge: motion::mix(a.edge, b.edge, t),
            bar: motion::mix(a.bar, b.bar, t),
            hover: motion::mix(a.hover, b.hover, t),
        }
    }
    pub fn new(light: bool) -> Self {
        let [bg, fg, dim, accent, red, edge, bar, hover] = if light {
            [
                0xffffffu32,
                0x24212c,
                0x696576,
                0x08765d,
                0xbb2041,
                0xdedce7,
                0xf3f3f5,
                0xe6e4ee,
            ]
        } else {
            [
                0x101113, 0xf1f1f2, 0x929296, 0x73e2bd, 0xff818b, 0x28282a, 0x080809, 0x202022,
            ]
        }
        .map(|x| {
            let [_, r, g, b] = x.to_be_bytes();
            Color32::from_rgb(r, g, b)
        });
        Self {
            bg,
            fg,
            dim,
            accent,
            red,
            edge,
            bar,
            hover,
        }
    }
}
pub fn resize(ctx: &Context) {
    use egui::viewport::ResizeDirection::*;
    let Some(p) = ctx.pointer_hover_pos() else {
        return;
    };
    let r = ctx.content_rect();
    let side = |v: f32, max: f32| {
        if v < 5. {
            -1
        } else if v > max - 5. {
            1
        } else {
            0
        }
    };
    let (dir, icon) = match (side(p.x, r.width()), side(p.y, r.height())) {
        (-1, -1) => (NorthWest, CursorIcon::ResizeNwSe),
        (1, 1) => (SouthEast, CursorIcon::ResizeNwSe),
        (1, -1) => (NorthEast, CursorIcon::ResizeNeSw),
        (-1, 1) => (SouthWest, CursorIcon::ResizeNeSw),
        (0, -1) => (North, CursorIcon::ResizeVertical),
        (0, 1) => (South, CursorIcon::ResizeVertical),
        (-1, 0) => (West, CursorIcon::ResizeHorizontal),
        (1, 0) => (East, CursorIcon::ResizeHorizontal),
        _ => return,
    };
    ctx.set_cursor_icon(icon);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir))
    }
}
pub fn tool(ui: &mut Ui, name: &str, c: Colors) -> bool {
    let (r, res) = ui.allocate_exact_size(vec2(38., 30.), Sense::click());
    let p = ui.painter();
    let hover = ui.ctx().animate_bool_with_time(
        res.id.with("hover"),
        res.hovered(),
        ui.style().animation_time,
    );
    if hover > 0. {
        p.rect_filled(
            r.shrink(4. * (1. - hover)),
            6,
            if name == "Close" {
                Color32::from_rgb(192, 45, 68)
            } else {
                c.hover
            }
            .gamma_multiply(hover),
        );
    }
    let mid = r.center()
        - vec2(
            0.,
            if res.is_pointer_button_down_on() {
                -1.
            } else {
                hover
            },
        );
    let col = if name == "Close" && res.hovered() {
        Color32::WHITE
    } else {
        c.fg
    };
    let s = Stroke::new(1.5_f32, col);
    let line = |x, y, a, b| p.line_segment([mid + vec2(x, y), mid + vec2(a, b)], s);
    match name {
        "Close" => {
            line(-5., -5., 5., 5.);
            line(5., -5., -5., 5.);
        }
        "Menu" => {
            for y in [-5., 0., 5.] {
                line(-7., y, 7., y);
            }
        }
        "Minimize" => {
            line(-5., 0., 5., 0.);
        }
        "Maximize" | "Restore" => {
            p.rect_stroke(
                Rect::from_center_size(mid, Vec2::splat(10.)),
                2,
                s,
                StrokeKind::Middle,
            );
        }
        "Find" => {
            p.circle_stroke(mid - Vec2::splat(1.5), 5.5, s);
            line(3., 3., 7., 7.);
        }
        _ => {
            for (y, x) in [(-5., 3.), (0., -3.), (5., 2.)] {
                line(-7., y, x - 2., y);
                line(x + 2., y, 7., y);
                p.circle_stroke(mid + vec2(x, y), 1.8, s);
            }
        }
    }
    res.on_hover_text(name).clicked()
}
pub fn row(ui: &mut Ui, r: Rect, add: impl FnOnce(&mut Ui)) {
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(r)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            add(ui);
        },
    );
}
