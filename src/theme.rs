//! Colores, tipografía y piezas visuales reutilizables.
//!
//! Las animaciones usan `Context::animate_*`: solo piden cuadros nuevos mientras algo se mueve,
//! así que la app no gasta CPU en reposo.

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, RichText, Sense, Stroke, StrokeKind, Vec2};

use crate::traits::Rank;

pub const BG: Color32 = Color32::from_rgb(13, 15, 26);
pub const PANEL: Color32 = Color32::from_rgb(19, 22, 37);
pub const CARD: Color32 = Color32::from_rgb(25, 29, 48);
pub const CARD_HOVER: Color32 = Color32::from_rgb(33, 38, 62);
pub const LINE: Color32 = Color32::from_rgb(46, 52, 82);
pub const TEXT: Color32 = Color32::from_rgb(226, 230, 244);
pub const MUTED: Color32 = Color32::from_rgb(143, 151, 182);
pub const GOLD: Color32 = Color32::from_rgb(245, 196, 92);
/// Artefactos.
pub const ORANGE: Color32 = Color32::from_rgb(255, 146, 72);
pub const GREEN: Color32 = Color32::from_rgb(84, 222, 150);
pub const ACCENT: Color32 = Color32::from_rgb(124, 108, 255);

/// Duración de las animaciones, en segundos. Corta a propósito: no deben hacer esperar.
pub const FAST: f32 = 0.10;
pub const MOVE: f32 = 0.16;

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, bytes) in [
        ("inter", include_bytes!("../assets/fonts/Inter-Medium.otf").as_slice()),
        ("inter-bold", include_bytes!("../assets/fonts/Inter-Bold.otf").as_slice()),
    ] {
        fonts.font_data.insert(name.into(), egui::FontData::from_static(bytes).into());
    }
    // La web no lleva las fuentes de egui: Inter cubre todo lo que se muestra.
    let normal = fonts.families.entry(FontFamily::Proportional).or_default();
    let fallback = normal.clone();
    normal.insert(0, "inter".into());
    fonts.families.entry(FontFamily::Monospace).or_default().push("inter".into());
    let mut heavy = vec!["inter-bold".to_string()];
    heavy.extend(fallback);
    fonts.families.insert(FontFamily::Name("bold".into()), heavy);
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut_of(egui::Theme::Dark, |style| {
        style.animation_time = FAST;
        style.spacing.button_padding = Vec2::new(12.0, 6.0);
        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
        style.spacing.scroll = egui::style::ScrollStyle::thin();
        style.interaction.tooltip_delay = 0.25;
        let v = &mut style.visuals;
        v.panel_fill = BG;
        v.window_fill = CARD_HOVER;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.extreme_bg_color = Color32::from_rgb(10, 12, 21);
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = ACCENT.gamma_multiply(0.55);
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.hyperlink_color = ACCENT;
        for (w, fill) in
            [(&mut v.widgets.inactive, CARD), (&mut v.widgets.hovered, CARD_HOVER), (&mut v.widgets.active, LINE)]
        {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::new(1.0, LINE);
            w.corner_radius = CornerRadius::same(8);
            w.expansion = 0.0;
        }
    });
}

pub fn cost_color(cost: u32) -> Color32 {
    match cost {
        1 => Color32::from_rgb(142, 152, 178),
        2 => Color32::from_rgb(56, 189, 118),
        3 => Color32::from_rgb(72, 144, 255),
        4 => Color32::from_rgb(214, 84, 232),
        // Se desbloquean durante la partida.
        7 => Color32::from_rgb(92, 220, 226),
        _ => GOLD,
    }
}

pub fn tier_color(tier: &str) -> Color32 {
    match tier {
        "OP" | "S" => Color32::from_rgb(255, 105, 120),
        "A" => Color32::from_rgb(255, 168, 92),
        "B" => Color32::from_rgb(240, 214, 100),
        "C" => Color32::from_rgb(130, 206, 140),
        _ => MUTED,
    }
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t)
}

pub fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(text).font(bold(13.0)).color(MUTED));
}

/// Cómo se ve un ícono.
pub struct IconLook {
    pub size: f32,
    pub border: Stroke,
    pub dim: bool,
}

/// Ícono que crece un poco al pasar el cursor. Mientras no hay imagen, muestra las primeras letras.
pub fn icon(ui: &mut egui::Ui, texture: Option<egui::TextureId>, name: &str, look: IconLook) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(look.size), Sense::click());
    if ui.is_rect_visible(rect) {
        let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), FAST);
        let press = if response.is_pointer_button_down_on() { 2.0 } else { 0.0 };
        let rect = rect.expand(hover * 2.0 - press);
        let radius = CornerRadius::same((look.size * 0.16) as u8);
        let painter = ui.painter();
        match texture {
            Some(id) => {
                let light = if look.dim { 88.0 + 100.0 * hover } else { 255.0 };
                egui::Image::new((id, rect.size()))
                    .corner_radius(radius)
                    .tint(Color32::from_gray(light as u8))
                    .paint_at(ui, rect);
            }
            None => {
                painter.rect_filled(rect, radius, CARD_HOVER);
                let short: String = name.chars().take(3).collect();
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    short,
                    bold(look.size * 0.3),
                    if look.dim { MUTED } else { TEXT },
                );
            }
        }
        let border = Stroke::new(look.border.width + hover * 0.5, mix(look.border.color, Color32::WHITE, hover * 0.7));
        ui.painter().rect_stroke(rect, radius, border, StrokeKind::Inside);
    }
    let title = name.lines().next().unwrap_or_default();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
    response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(name)
}

/// Contador en la esquina. Da un pequeño salto cada vez que cambia el número.
pub fn count_badge(ui: &egui::Ui, id: egui::Id, rect: egui::Rect, n: u32) {
    let shown = ui.ctx().animate_value_with_time(id.with("contador"), n as f32, MOVE);
    let pop = (n as f32 - shown).abs().min(1.0);
    let center = rect.right_bottom() - Vec2::splat(9.0);
    ui.painter().circle_filled(center, 10.0 + 4.0 * pop, GOLD);
    ui.painter().text(center, egui::Align2::CENTER_CENTER, n, bold(12.0), BG);
}

/// Botón tipo píldora que se llena de color al activarse.
pub fn pill(ui: &mut egui::Ui, text: &str, on: bool, color: Color32) -> egui::Response {
    let font = bold(13.0);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, Color32::PLACEHOLDER);
    let (rect, response) = ui.allocate_exact_size(galley.size() + Vec2::new(24.0, 14.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let active = ui.ctx().animate_bool_with_time(response.id.with("activo"), on, MOVE);
        let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), FAST);
        let fill = mix(mix(CARD, CARD_HOVER, hover), color, active);
        let border = mix(mix(LINE, color, hover), color, active);
        let ink = mix(mix(MUTED, TEXT, hover), BG, active);
        ui.painter().rect(rect, CornerRadius::same(255), fill, Stroke::new(1.0, border), StrokeKind::Inside);
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, ink);
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, text));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Etiqueta pequeña de color, sin interacción.
pub fn tag(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(text.to_string(), bold(11.0), color);
    let (rect, response) = ui.allocate_exact_size(galley.size() + Vec2::new(14.0, 8.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(255), color.gamma_multiply(0.16));
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
    response
}

/// Rasgo activo: ícono, cantidad y nombre, con el color de su nivel.
pub fn trait_chip(
    ui: &mut egui::Ui,
    texture: Option<egui::TextureId>,
    count: Option<&str>,
    name: &str,
    color: Color32,
) -> egui::Response {
    const ICON: f32 = 16.0;
    let count = count.map(|c| ui.painter().layout_no_wrap(c.to_string(), bold(12.0), color));
    let name = ui.painter().layout_no_wrap(name.to_string(), FontId::proportional(12.0), TEXT);
    let count_width = count.as_ref().map_or(0.0, |c| c.size().x + 4.0);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ICON + 4.0 + count_width + name.size().x + 14.0, 24.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect(
            rect,
            CornerRadius::same(7),
            color.gamma_multiply(0.12),
            Stroke::new(1.0, color.gamma_multiply(0.45)),
            StrokeKind::Inside,
        );
        let slot = egui::Rect::from_center_size(
            egui::pos2(rect.left() + 6.0 + ICON / 2.0, rect.center().y),
            Vec2::splat(ICON),
        );
        match texture {
            Some(texture) => egui::Image::new((texture, slot.size())).tint(color).paint_at(ui, slot),
            None => _ = painter.circle_filled(slot.center(), 4.0, color.gamma_multiply(0.6)),
        }
        let mut x = slot.right() + 4.0;
        for galley in count.into_iter().chain([name]) {
            let size = galley.size();
            ui.painter().galley(egui::pos2(x, rect.center().y - size.y / 2.0), galley, TEXT);
            x += size.x + 4.0;
        }
    }
    response
}

pub fn rank_color(rank: Rank) -> Color32 {
    match rank {
        Rank::Prismatic => Color32::from_rgb(120, 230, 235),
        Rank::Gold => GOLD,
        Rank::Silver => Color32::from_rgb(178, 194, 214),
        Rank::Bronze => Color32::from_rgb(205, 142, 100),
        Rank::Unique => Color32::from_rgb(190, 156, 255),
    }
}

/// Cuadro con la letra del nivel (S, A, B…).
pub fn tier_badge(ui: &mut egui::Ui, tier: &str, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(7), tier_color(tier));
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, tier, bold(size * 0.58), BG);
}

/// Hexágono con punta arriba, inscrito en un círculo de radio `r`.
fn hexagon(center: egui::Pos2, r: f32) -> Vec<egui::Pos2> {
    (0..6)
        .map(|i| center + r * Vec2::angled(std::f32::consts::PI / 3.0 * i as f32 - std::f32::consts::FRAC_PI_2))
        .collect()
}

/// Lo que se dibuja en una casilla ocupada del tablero.
pub struct HexUnit<'a> {
    pub texture: Option<egui::TextureId>,
    pub name: &'a str,
    pub border: Color32,
    pub items: Vec<Option<egui::TextureId>>,
}

/// Casilla hexagonal del tablero. Devuelve la respuesta para poder mostrar una ayuda.
pub fn hex(
    ui: &mut egui::Ui,
    id: egui::Id,
    center: egui::Pos2,
    r: f32,
    alpha: f32,
    unit: Option<HexUnit>,
) -> egui::Response {
    let area = egui::Rect::from_center_size(center, Vec2::new(r * 1.7, r * 1.9));
    let response = ui.interact(area, id, Sense::hover());
    let painter = ui.painter();
    let Some(unit) = unit else {
        painter.add(egui::Shape::convex_polygon(
            hexagon(center, r),
            BG.gamma_multiply(alpha),
            Stroke::new(1.0, LINE.gamma_multiply(alpha)),
        ));
        return response;
    };
    let hover = ui.ctx().animate_bool_with_time(id, response.hovered(), FAST);
    let r = r + 2.0 * hover;
    let points = hexagon(center, r);
    match unit.texture {
        Some(texture) => {
            let mut mesh = egui::Mesh::with_texture(texture);
            for p in &points {
                let uv = egui::pos2(0.5, 0.5) + (*p - center) / (2.0 * r);
                mesh.vertices.push(egui::epaint::Vertex { pos: *p, uv, color: Color32::WHITE.gamma_multiply(alpha) });
            }
            for i in 1..5 {
                mesh.add_triangle(0, i, i + 1);
            }
            painter.add(mesh);
        }
        None => {
            painter.add(egui::Shape::convex_polygon(points.clone(), CARD_HOVER, Stroke::NONE));
            let short: String = unit.name.chars().take(3).collect();
            painter.text(center, egui::Align2::CENTER_CENTER, short, bold(r * 0.5), TEXT);
        }
    }
    painter.add(egui::Shape::closed_line(points, Stroke::new(2.5, unit.border.gamma_multiply(alpha))));
    let size = r * 0.52;
    let left = center.x - size * unit.items.len() as f32 / 2.0;
    for (i, texture) in unit.items.into_iter().enumerate() {
        let slot =
            egui::Rect::from_min_size(egui::pos2(left + size * i as f32, center.y + r * 0.42), Vec2::splat(size));
        if let Some(texture) = texture {
            egui::Image::new((texture, slot.size()))
                .corner_radius(2)
                .tint(Color32::WHITE.gamma_multiply(alpha))
                .paint_at(ui, slot);
        }
        ui.painter().rect_stroke(slot, 2, Stroke::new(1.0, BG.gamma_multiply(alpha)), StrokeKind::Outside);
    }
    response
}
