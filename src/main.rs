#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod data;
mod images;
mod score;

use std::sync::mpsc::{Receiver, channel};

use eframe::egui::{self, Color32, CornerRadius, RichText, Sense, Stroke, StrokeKind, Vec2};

use data::{GameData, Sources, normalize};
use images::Images;
use score::{ItemState, Match, Selection};

const GOLD: Color32 = Color32::from_rgb(232, 186, 88);
const GREEN: Color32 = Color32::from_rgb(92, 200, 130);
const MUTED: Color32 = Color32::from_rgb(150, 156, 172);

type Update = Result<(Sources, GameData), String>;

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Champions,
    Augments,
    Items,
}

/// Clic del jugador sobre un elemento de los selectores.
enum Action {
    Component(String, bool),
    Item(String, bool),
    Unit(String),
    Augment(String),
}

struct App {
    sources: Sources,
    data: GameData,
    images: Images,
    selection: Selection,
    ranking: Vec<Match>,
    search: String,
    tab: Tab,
    on_top: bool,
    update: Option<Receiver<Update>>,
    status: String,
    /// Detalle del último fallo al actualizar; se ve al pasar el cursor sobre el estado.
    error: Option<String>,
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1180.0, 800.0]).with_min_inner_size([820.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native("Guía TFT", options, Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))))
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        ctx.set_theme(egui::Theme::Dark);
        let (sources, data) = data::load_initial();
        let ranking = score::rank(&data, &Selection::default());
        let mut app = Self {
            sources,
            data,
            images: Images::new(ctx),
            selection: Selection::default(),
            ranking,
            search: String::new(),
            tab: Tab::Champions,
            on_top: false,
            update: None,
            status: String::new(),
            error: None,
        };
        app.start_update(ctx);
        app
    }

    fn start_update(&mut self, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let (current, ctx) = (self.sources.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(data::refresh(&current));
            ctx.request_repaint();
        });
        self.update = Some(rx);
        self.status = "Actualizando…".into();
        self.error = None;
    }

    fn poll_update(&mut self) {
        let Some(result) = self.update.as_ref().and_then(|rx| rx.try_recv().ok()) else { return };
        self.update = None;
        match result {
            Ok((sources, data)) => {
                self.sources = sources;
                self.data = data;
                self.status = "Datos al día".into();
                self.images.retry_failed();
                self.ranking = score::rank(&self.data, &self.selection);
            }
            Err(e) => {
                self.status = "No se pudo actualizar; uso los últimos datos guardados".into();
                self.error = Some(e);
            }
        }
    }

    fn apply(&mut self, action: Action) {
        let s = &mut self.selection;
        match action {
            Action::Component(id, true) => score::add(&mut s.components, &id),
            Action::Component(id, false) => score::remove(&mut s.components, &id),
            Action::Item(id, true) => score::add(&mut s.items, &id),
            Action::Item(id, false) => score::remove(&mut s.items, &id),
            Action::Unit(id) => toggle(&mut s.units, id),
            Action::Augment(id) => toggle(&mut s.augments, id),
        }
        self.ranking = score::rank(&self.data, &self.selection);
    }

    fn clear(&mut self) {
        self.selection = Selection::default();
        self.search.clear();
        self.ranking = score::rank(&self.data, &self.selection);
    }
}

fn toggle(set: &mut std::collections::BTreeSet<String>, id: String) {
    if !set.remove(&id) {
        set.insert(id);
    }
}

fn cost_color(cost: u32) -> Color32 {
    match cost {
        1 => Color32::from_rgb(140, 148, 160),
        2 => Color32::from_rgb(60, 170, 100),
        3 => Color32::from_rgb(70, 130, 225),
        4 => Color32::from_rgb(190, 80, 215),
        _ => GOLD,
    }
}

fn tier_color(tier: &str) -> Color32 {
    match tier {
        "OP" | "S" => Color32::from_rgb(240, 98, 98),
        "A" => Color32::from_rgb(240, 158, 84),
        "B" => Color32::from_rgb(222, 200, 92),
        "C" => Color32::from_rgb(122, 190, 122),
        _ => MUTED,
    }
}

fn rarity_name(rarity: &str) -> &str {
    match rarity {
        "Silver" => "Plata",
        "Gold" => "Oro",
        "Prismatic" => "Prismático",
        _ => "Sin clasificar en OP.GG",
    }
}

fn matches(query: &str, names: [&str; 2]) -> bool {
    query.is_empty() || names.iter().any(|n| normalize(n).contains(query))
}

/// Ícono con borde. Mientras no hay imagen, muestra las primeras letras del nombre.
fn icon(ui: &mut egui::Ui, texture: Option<egui::TextureId>, name: &str, size: f32, border: Stroke, dim: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let painter = ui.painter();
    let radius = CornerRadius::same(4);
    match texture {
        Some(id) => {
            let tint = if dim { Color32::from_gray(105) } else { Color32::WHITE };
            egui::Image::new((id, rect.size())).corner_radius(radius).tint(tint).paint_at(ui, rect);
        }
        None => {
            painter.rect_filled(rect, radius, Color32::from_gray(if dim { 34 } else { 52 }));
            let short: String = name.chars().take(3).collect();
            let color = if dim { MUTED } else { Color32::WHITE };
            painter.text(rect.center(), egui::Align2::CENTER_CENTER, short, egui::FontId::proportional(size * 0.34), color);
        }
    }
    let border = if response.hovered() { Stroke::new(border.width.max(1.5), Color32::WHITE) } else { border };
    ui.painter().rect_stroke(rect, radius, border, StrokeKind::Inside);
    response.on_hover_text(name)
}

fn count_badge(ui: &egui::Ui, rect: egui::Rect, n: u32) {
    let center = rect.right_bottom() - Vec2::splat(8.0);
    ui.painter().circle_filled(center, 9.0, GOLD);
    ui.painter().text(center, egui::Align2::CENTER_CENTER, n, egui::FontId::proportional(12.0), Color32::BLACK);
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(text).strong().color(GOLD));
}

impl App {
    fn picker(&mut self, ui: &mut egui::Ui) -> Option<Action> {
        let Self { data, images, selection, search, tab, .. } = self;
        let version = data.version.as_str();
        let mut action = None;

        heading(ui, "Componentes");
        ui.label(RichText::new("Clic suma, clic derecho resta").small().color(MUTED));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
            for id in &data.components {
                let item = &data.items[id];
                let n = selection.components.get(id).copied().unwrap_or(0);
                let border = if n > 0 { Stroke::new(2.0, GOLD) } else { Stroke::new(1.0, Color32::from_gray(70)) };
                let r = icon(ui, images.get(version, &item.icon), &item.name, 62.0, border, false);
                if n > 0 {
                    count_badge(ui, r.rect, n);
                }
                if r.clicked() {
                    action = Some(Action::Component(id.clone(), true));
                } else if r.secondary_clicked() {
                    action = Some(Action::Component(id.clone(), false));
                }
            }
        });

        ui.add_space(8.0);
        let field = egui::TextEdit::singleline(search).hint_text("Buscar campeón, aumento u objeto (Ctrl+F)").desired_width(f32::INFINITY);
        let field = ui.add(field);
        if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F)) {
            field.request_focus();
        }
        let query = normalize(search.trim());

        ui.horizontal(|ui| {
            ui.selectable_value(tab, Tab::Champions, "Campeones");
            ui.selectable_value(tab, Tab::Augments, "Aumentos");
            ui.selectable_value(tab, Tab::Items, "Objetos y emblemas");
        });
        // Al buscar se muestran las tres secciones a la vez.
        let shows = |t: Tab| !query.is_empty() || *tab == t;

        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            if shows(Tab::Champions) {
                let mut costs: Vec<u32> = data.champions.values().map(|c| c.cost).collect();
                costs.sort_unstable();
                costs.dedup();
                for cost in costs {
                    let list: Vec<_> = data.champions.values().filter(|c| c.cost == cost && matches(&query, [&c.name, &c.key])).collect();
                    if list.is_empty() {
                        continue;
                    }
                    heading(ui, &format!("Costo {cost}"));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                        for c in list {
                            let on = selection.units.contains(&c.key);
                            let width = if on { 3.5 } else { 1.5 };
                            let color = if on { GREEN } else { cost_color(cost) };
                            if icon(ui, images.get(version, &c.icon), &c.name, 42.0, Stroke::new(width, color), false).clicked() {
                                action = Some(Action::Unit(c.key.clone()));
                            }
                        }
                    });
                }
            }
            if shows(Tab::Items) {
                let list = data.items.iter().filter(|(id, i)| {
                    let useful = data.recipes.contains_key(*id) || i.key.ends_with(" Emblem");
                    useful && matches(&query, [&i.name, &i.key])
                });
                let list: Vec<_> = list.collect();
                if !list.is_empty() {
                    heading(ui, "Objetos y emblemas");
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                        for (id, item) in list {
                            let n = selection.items.get(id).copied().unwrap_or(0);
                            let border = if n > 0 { Stroke::new(2.0, GOLD) } else { Stroke::new(1.0, Color32::from_gray(70)) };
                            let r = icon(ui, images.get(version, &item.icon), &item.name, 42.0, border, false);
                            if n > 0 {
                                count_badge(ui, r.rect, n);
                            }
                            if r.clicked() {
                                action = Some(Action::Item(id.clone(), true));
                            } else if r.secondary_clicked() {
                                action = Some(Action::Item(id.clone(), false));
                            }
                        }
                    });
                }
            }
            if shows(Tab::Augments) {
                let list: Vec<_> = data.augments.iter().filter(|a| matches(&query, [&a.name, &a.key])).collect();
                if !list.is_empty() {
                    heading(ui, "Aumentos");
                }
                for a in list {
                    let on = selection.augments.contains(&a.key);
                    let r = ui
                        .horizontal(|ui| {
                            let texture = a.icon.as_ref().and_then(|i| images.get(version, i));
                            let border = Stroke::new(if on { 2.5 } else { 1.0 }, if on { GREEN } else { Color32::from_gray(70) });
                            let clicked = icon(ui, texture, &a.name, 30.0, border, false).clicked();
                            ui.label(RichText::new(&a.tier).strong().color(tier_color(&a.tier)));
                            let text = RichText::new(&a.name).color(if on { GREEN } else { Color32::from_gray(225) });
                            let label = ui.add(egui::Label::new(text).selectable(false).sense(Sense::click()).truncate());
                            let tip = format!("{} · {}\n{}", a.name, rarity_name(&a.rarity), a.description);
                            label.on_hover_text(tip).clicked() || clicked
                        })
                        .inner;
                    if r {
                        action = Some(Action::Augment(a.key.clone()));
                    }
                }
            }
        });
        action
    }

    /// Lo elegido, a la vista. Un clic lo quita.
    fn chosen(&mut self, ui: &mut egui::Ui) -> Option<Action> {
        let Self { data, images, selection, .. } = self;
        let version = data.version.as_str();
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Tienes:").color(MUTED));
            let border = Stroke::new(1.5, GREEN);
            for (list, is_component) in [(&selection.components, true), (&selection.items, false)] {
                for (id, n) in list {
                    let Some(item) = data.items.get(id) else { continue };
                    for _ in 0..*n {
                        if icon(ui, images.get(version, &item.icon), &item.name, 30.0, border, false).clicked() {
                            action = Some(if is_component { Action::Component(id.clone(), false) } else { Action::Item(id.clone(), false) });
                        }
                    }
                }
            }
            for key in &selection.units {
                let Some(c) = data.champions.get(key) else { continue };
                if icon(ui, images.get(version, &c.icon), &c.name, 30.0, border, false).clicked() {
                    action = Some(Action::Unit(key.clone()));
                }
            }
            for a in data.augments.iter().filter(|a| selection.augments.contains(&a.key)) {
                if ui.button(format!("{}  ×", a.name)).clicked() {
                    action = Some(Action::Augment(a.key.clone()));
                }
            }
        });
        action
    }

    fn comp_card(&mut self, ui: &mut egui::Ui, position: usize) {
        let Self { data, images, selection, ranking, .. } = self;
        let version = data.version.as_str();
        let m = &ranking[position];
        let comp = &data.comps[m.comp];
        let best = position == 0 && !selection.is_empty();
        let border = if best { Stroke::new(1.5, GOLD) } else { Stroke::new(1.0, Color32::from_gray(55)) };
        egui::Frame::new().fill(Color32::from_rgb(28, 31, 40)).stroke(border).corner_radius(6).inner_margin(10).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&comp.tier).size(20.0).strong().color(tier_color(&comp.tier)));
                ui.label(RichText::new(&comp.name).size(17.0).strong().color(Color32::WHITE)).on_hover_text(&comp.key);
                ui.add_space(8.0);
                let stats = format!("Puesto {:.2}   Top 4 {}   Victorias {}", comp.avg_place, comp.top4, comp.win);
                ui.label(RichText::new(stats).color(MUTED)).on_hover_text(format!("{} partidas", comp.games));
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                for key in &comp.units {
                    let c = &data.champions[key];
                    let on = selection.units.contains(key);
                    let border = if on { Stroke::new(3.5, GREEN) } else { Stroke::new(1.5, cost_color(c.cost)) };
                    icon(ui, images.get(version, &c.icon), &c.name, 40.0, border, false);
                }
            });
            ui.add_space(6.0);
            let has_items = !selection.components.is_empty() || !selection.items.is_empty();
            ui.horizontal_wrapped(|ui| {
                // Misma altura que los íconos, para que los nombres queden centrados.
                ui.spacing_mut().interact_size.y = 30.0;
                for (carry, states) in comp.carries.iter().zip(&m.items) {
                    let name = data.champions.get(&carry.unit).map_or(carry.unit.as_str(), |c| &c.name);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        ui.label(RichText::new(name).color(Color32::from_gray(215)));
                        for (id, state) in carry.items.iter().zip(states) {
                            let item = &data.items[id];
                            let (border, dim, note) = match state {
                                ItemState::Owned => (Stroke::new(2.5, GREEN), false, " (ya lo tienes)"),
                                ItemState::Craftable => (Stroke::new(2.5, GREEN), false, " (lo puedes armar)"),
                                ItemState::Half => (Stroke::new(2.0, GOLD), false, " (tienes un componente)"),
                                ItemState::Missing => (Stroke::new(1.0, Color32::from_gray(70)), has_items, ""),
                            };
                            let mut tip = format!("{}{note}", item.name);
                            if let Some([a, b]) = data.recipes.get(id) {
                                let part = |id: &String| data.items.get(id).map_or("?", |i| i.name.as_str());
                                tip = format!("{tip}\n{} + {}", part(a), part(b));
                            }
                            icon(ui, images.get(version, &item.icon), &tip, 30.0, border, dim);
                        }
                    });
                    ui.add_space(12.0);
                }
            });
            if !m.augments.is_empty() {
                let names: Vec<_> = data.augments.iter().filter(|a| m.augments.contains(&a.key)).map(|a| a.name.as_str()).collect();
                ui.label(RichText::new(format!("Encaja con: {}", names.join(", "))).color(GREEN));
            }
        });
        ui.add_space(6.0);
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_update();
        self.images.poll(&ctx);
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.clear();
        }

        egui::Panel::top("barra").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Set {} · parche {}", data::SET, self.data.patch)).strong());
                if ui.button("Limpiar (Esc)").clicked() {
                    self.clear();
                }
                if ui.checkbox(&mut self.on_top, "Siempre visible").changed() {
                    let level = if self.on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal };
                    ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
                }
                if ui.add_enabled(self.update.is_none(), egui::Button::new("Actualizar")).clicked() {
                    self.start_update(&ctx);
                }
                ui.add(egui::Label::new(RichText::new(&self.status).small().color(MUTED)).truncate()).on_hover_text(self.error.as_deref().unwrap_or(&self.status));
            });
            ui.add_space(4.0);
        });
        egui::Panel::bottom("fuentes").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new("Compos y aumentos:").small().color(MUTED));
                ui.hyperlink_to(RichText::new("OP.GG").small(), "https://op.gg/tft/meta-trends/comps");
                ui.label(RichText::new(format!("({}). Proyecto de fans, sin aval de Riot Games.", self.data.updated)).small().color(MUTED));
            });
        });

        let mut action = egui::Panel::left("selector").resizable(true).default_size(370.0).show(ui, |ui| self.picker(ui)).inner;
        egui::CentralPanel::default().show(ui, |ui| {
            if self.selection.is_empty() {
                ui.label(RichText::new("Las mejores compos del meta. Marca lo que te salió y se reordenan.").color(MUTED));
            } else if let Some(a) = self.chosen(ui) {
                action = Some(a);
            }
            ui.add_space(6.0);
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                for i in 0..self.ranking.len() {
                    self.comp_card(ui, i);
                }
            });
        });
        if let Some(a) = action {
            self.apply(a);
        }
    }
}
