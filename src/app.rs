//! La ventana: qué se muestra y cómo responde a los clics.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui::{self, RichText, Sense, Stroke, Vec2};

use crate::{artifacts, boards, data, late, score, theme, traits};

use crate::data::{GameData, Sources, Style, normalize};
use crate::images::Images;
use crate::score::{ItemState, Match, Selection};
use crate::theme::{
    ACCENT, CARD, CARD_HOVER, GOLD, GREEN, IconLook, LINE, MUTED, ORANGE, PANEL, TEXT, bold, heading, icon,
};

/// Página de descargas de la app de escritorio.
const DOWNLOADS: &str = "https://github.com/luismorenolopera/guia-tft/releases/latest";

/// Con menos ancho que esto (un celular) se ve una sola columna.
const NARROW: f32 = 760.0;

/// Segundos que el botón muestra "¡Copiada!".
const COPIED_TIME: f64 = 1.6;

type HoldersResult = (String, String, Result<Vec<artifacts::Holder>, String>);
type BoardResult = (String, Result<boards::Board, String>);
type Update = Result<(Sources, GameData), String>;

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Champions,
    Augments,
    Items,
    Artifacts,
}

/// Lo que pidió el jugador con un clic.
enum Action {
    Component(String, bool),
    Item(String, bool),
    Unit(String),
    Augment(String),
    /// Abrir o cerrar el tablero de una compo.
    Board(usize),
}

pub struct App {
    /// Consulta la red al abrir y cuando falta algo. La web y las pruebas usan solo lo que reciben.
    live: bool,
    sources: Sources,
    data: GameData,
    images: Images,
    selection: Selection,
    ranking: Vec<Match>,
    search: String,
    tab: Tab,
    /// Estilos marcados en el filtro. Vacío = todos.
    styles: Vec<Style>,
    /// Mostrar solo las compos que usan campeones de costo 7.
    sevens: bool,
    /// Último código copiado y el momento en que se copió.
    copied: Option<(String, f64)>,
    /// Tableros por página de OP.GG.
    boards: HashMap<String, boards::State>,
    board_jobs: (Sender<BoardResult>, Receiver<BoardResult>),
    /// Artefactos y tableros incompletos ya pedidos a OP.GG, y las respuestas de los artefactos con su parche.
    asked: HashSet<String>,
    holder_jobs: (Sender<HoldersResult>, Receiver<HoldersResult>),
    /// Compo con el tablero abierto.
    open: Option<usize>,
    mirrored: bool,
    on_top: bool,
    /// En pantallas angostas: se ve la selección en vez de las compos.
    picking: bool,
    update: Option<Receiver<Update>>,
    status: String,
    /// Detalle del último fallo al actualizar; se ve al pasar el cursor sobre el estado.
    error: Option<String>,
}

impl App {
    /// Abre con la última copia guardada y busca datos nuevos en segundo plano.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn desktop(ctx: &egui::Context) -> Self {
        let (sources, data) = data::load_initial();
        let mut app = Self::new(ctx, true, sources, data, Images::new(ctx));
        app.start_update(ctx);
        app
    }

    /// Usa solo los datos y los íconos recibidos.
    pub fn offline(ctx: &egui::Context, sources: Sources, icons: &[u8]) -> Result<Self, String> {
        let data = GameData::parse(&sources)?;
        Ok(Self::new(ctx, false, sources, data, Images::packed(ctx, icons)?))
    }

    fn new(ctx: &egui::Context, live: bool, sources: Sources, data: GameData, images: Images) -> Self {
        theme::install(ctx);
        let ranking = score::rank(&data, &Selection::default());
        let boards = boards::included(&sources.extras.boards, &data.patch);
        Self {
            live,
            sources,
            data,
            images,
            selection: Selection::default(),
            ranking,
            search: String::new(),
            tab: Tab::Champions,
            styles: Vec::new(),
            sevens: false,
            copied: None,
            boards,
            board_jobs: channel(),
            asked: HashSet::new(),
            holder_jobs: channel(),
            open: None,
            mirrored: false,
            on_top: false,
            picking: true,
            update: None,
            status: String::new(),
            error: None,
        }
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

    fn poll_update(&mut self, ctx: &egui::Context) {
        let Some(result) = self.update.as_ref().and_then(|rx| rx.try_recv().ok()) else {
            return;
        };
        self.update = None;
        match result {
            Ok((sources, data)) => {
                if data.patch != self.data.patch {
                    self.boards = boards::included(&sources.extras.boards, &data.patch);
                }
                // Los índices de las compos pueden haber cambiado.
                self.open = None;
                self.sources = sources;
                self.data = data;
                self.status = "Datos al día".into();
                self.images.retry_failed();
                self.asked.clear();
                self.ask_holders(ctx);
                self.ranking = score::rank(&self.data, &self.selection);
            }
            Err(e) => {
                self.status = "No se pudo actualizar; uso los últimos datos guardados".into();
                self.error = Some(e);
            }
        }
    }

    /// Abre el tablero y, si no está guardado, lo pide en segundo plano.
    fn toggle_board(&mut self, comp: usize, ctx: &egui::Context) {
        if self.open == Some(comp) {
            self.open = None;
            return;
        }
        self.open = Some(comp);
        if !self.live {
            return;
        }
        let slug = boards::slug(&self.data.comps[comp]);
        match self.boards.get(&slug) {
            Some(boards::State::Loading) => return,
            Some(boards::State::Ready(board)) => {
                // Si OP.GG cambió los campeones de la compo, se busca el tablero nuevo sin quitar el que hay.
                let placed = |u: &String| self.data.champions[u].ids.iter().any(|id| board.cells.contains_key(id));
                if self.data.comps[comp].units.iter().all(placed) || !self.asked.insert(slug.clone()) {
                    return;
                }
            }
            _ => {
                self.boards.insert(slug.clone(), boards::State::Loading);
            }
        }
        let (tx, ctx, patch) = (self.board_jobs.0.clone(), ctx.clone(), self.data.patch.clone());
        std::thread::spawn(move || {
            let result = boards::load(&patch, &slug);
            let _ = tx.send((slug, result));
            ctx.request_repaint();
        });
    }

    fn poll_boards(&mut self) {
        while let Ok((slug, result)) = self.board_jobs.1.try_recv() {
            let state = match result {
                Ok(board) => boards::State::Ready(board),
                Err(e) => {
                    eprintln!("tablero {slug}: {e}");
                    if matches!(self.boards.get(&slug), Some(boards::State::Ready(_))) {
                        continue;
                    }
                    boards::State::Failed
                }
            };
            self.boards.insert(slug, state);
        }
    }

    /// Pide los portadores de los artefactos marcados si los incluidos son de otro parche.
    fn ask_holders(&mut self, ctx: &egui::Context) {
        if !self.live || self.data.patch == self.data.artifacts_patch {
            return;
        }
        for id in self.selection.items.keys().filter(|id| self.data.artifacts.contains_key(*id)) {
            if !self.asked.insert(id.clone()) {
                continue;
            }
            let (tx, ctx, patch, id) = (self.holder_jobs.0.clone(), ctx.clone(), self.data.patch.clone(), id.clone());
            std::thread::spawn(move || {
                let result = artifacts::load(&patch, &id);
                let _ = tx.send((patch, id, result));
                ctx.request_repaint();
            });
        }
    }

    fn poll_holders(&mut self) {
        while let Ok((patch, id, result)) = self.holder_jobs.1.try_recv() {
            match result {
                Ok(holders) if patch == self.data.patch => {
                    if let Some(a) = self.data.artifacts.get_mut(&id) {
                        a.holders = holders;
                    }
                    self.ranking = score::rank(&self.data, &self.selection);
                }
                Ok(_) => {}
                // Se queda con la copia incluida y lo reintenta la próxima vez que se marque.
                Err(e) => {
                    eprintln!("artefacto {id}: {e}");
                    self.asked.remove(&id);
                }
            }
        }
    }

    fn apply(&mut self, action: Action, ctx: &egui::Context) {
        if let Action::Board(comp) = action {
            return self.toggle_board(comp, ctx);
        }
        let s = &mut self.selection;
        match action {
            Action::Component(id, true) => score::add(&mut s.components, &id),
            Action::Component(id, false) => score::remove(&mut s.components, &id),
            Action::Item(id, true) => score::add(&mut s.items, &id),
            Action::Item(id, false) => score::remove(&mut s.items, &id),
            Action::Unit(id) => toggle(&mut s.units, id),
            Action::Augment(id) => toggle(&mut s.augments, id),
            Action::Board(_) => {}
        }
        self.ask_holders(ctx);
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

/// Borde de un elemento que se puede marcar.
fn pick_border(on: bool, base: egui::Color32) -> Stroke {
    if on { Stroke::new(3.0, GREEN) } else { Stroke::new(1.5, base) }
}

impl App {
    fn picker(&mut self, ui: &mut egui::Ui) -> Option<Action> {
        let Self { data, images, selection, search, tab, .. } = self;
        let version = data.version.as_str();
        let mut action = None;

        let narrow = ui.ctx().content_rect().width() < NARROW;
        let help = if narrow {
            "Toca para sumar · para quitar, tócalo en Compos"
        } else {
            "Clic suma · clic derecho resta"
        };
        heading(ui, "COMPONENTES");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(7.0);
            for id in &data.components {
                let item = &data.items[id];
                let n = selection.components.get(id).copied().unwrap_or(0);
                let border = if n > 0 { Stroke::new(2.5, GOLD) } else { Stroke::new(1.0, LINE) };
                let r =
                    icon(ui, images.get(version, &item.icon), &item.name, IconLook { size: 62.0, border, dim: false });
                if n > 0 {
                    theme::count_badge(ui, r.id, r.rect, n);
                }
                if r.clicked() {
                    action = Some(Action::Component(id.clone(), true));
                } else if r.secondary_clicked() {
                    action = Some(Action::Component(id.clone(), false));
                }
            }
        });
        ui.label(RichText::new(help).small().color(MUTED));

        ui.add_space(6.0);
        let hint = RichText::new("Buscar campeón, aumento u objeto (Ctrl+F)").color(MUTED);
        let field = egui::TextEdit::singleline(search)
            .hint_text(hint)
            .margin(egui::Margin::symmetric(12, 8))
            .desired_width(f32::INFINITY);
        let field = ui.add(field);
        if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F)) {
            field.request_focus();
        }
        let query = normalize(search.trim());

        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
            for (t, name) in [
                (Tab::Champions, "Campeones"),
                (Tab::Augments, "Aumentos"),
                (Tab::Items, "Objetos"),
                (Tab::Artifacts, "Artefactos"),
            ] {
                // Al buscar se muestran todas las secciones a la vez.
                let on = !query.is_empty() || *tab == t;
                if theme::pill(ui, name, on, ACCENT).clicked() {
                    *tab = t;
                    search.clear();
                }
            }
        });
        let shows = |t: Tab| !query.is_empty() || *tab == t;

        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            if shows(Tab::Champions) {
                let mut costs: Vec<u32> = data.champions.values().map(|c| c.cost).collect();
                costs.sort_unstable();
                costs.dedup();
                for cost in costs {
                    let list: Vec<_> = data
                        .champions
                        .values()
                        .filter(|c| c.cost == cost && matches(&query, [&c.name, &c.key]))
                        .collect();
                    if list.is_empty() {
                        continue;
                    }
                    ui.add_space(6.0);
                    ui.label(RichText::new(format!("COSTO {cost}")).font(bold(12.0)).color(theme::cost_color(cost)));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                        for c in list {
                            let border = pick_border(selection.units.contains(&c.key), theme::cost_color(cost));
                            if icon(
                                ui,
                                images.get(version, &c.icon),
                                &c.name,
                                IconLook { size: 42.0, border, dim: false },
                            )
                            .clicked()
                            {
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
                    heading(ui, "OBJETOS Y EMBLEMAS");
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                        for (id, item) in list {
                            let n = selection.items.get(id).copied().unwrap_or(0);
                            let border = if n > 0 { Stroke::new(2.5, GOLD) } else { Stroke::new(1.0, LINE) };
                            let r = icon(
                                ui,
                                images.get(version, &item.icon),
                                &item.name,
                                IconLook { size: 42.0, border, dim: false },
                            );
                            if n > 0 {
                                theme::count_badge(ui, r.id, r.rect, n);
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
            if shows(Tab::Artifacts) {
                let list = data.artifacts.iter().filter_map(|(id, a)| Some((id, a, data.items.get(id)?)));
                let list: Vec<_> = list.filter(|(_, _, i)| matches(&query, [&i.name, &i.key])).collect();
                if !list.is_empty() {
                    heading(ui, "ARTEFACTOS");
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                        for (id, artifact, item) in list {
                            let on = selection.items.contains_key(id);
                            let look = IconLook { size: 48.0, border: pick_border(on, ORANGE), dim: false };
                            let tip = format!("{}\n{}", item.name, artifact.effect);
                            if icon(ui, images.get(version, &item.icon), &tip, look).clicked() {
                                action = Some(Action::Item(id.clone(), !on));
                            }
                        }
                    });
                }
            }
            if shows(Tab::Augments) {
                let list: Vec<_> = data.augments.iter().filter(|a| matches(&query, [&a.name, &a.key])).collect();
                if !list.is_empty() {
                    heading(ui, "AUMENTOS");
                }
                for a in list {
                    let on = selection.augments.contains(&a.key);
                    let clicked = ui
                        .horizontal(|ui| {
                            let texture = a.icon.as_ref().and_then(|i| images.get(version, i));
                            let look = IconLook { size: 32.0, border: pick_border(on, LINE), dim: false };
                            let clicked = icon(ui, texture, &a.name, look).clicked();
                            ui.add_sized(
                                [24.0, 20.0],
                                egui::Label::new(
                                    RichText::new(&a.tier).font(bold(13.0)).color(theme::tier_color(&a.tier)),
                                ),
                            );
                            let text = RichText::new(&a.name).color(if on { GREEN } else { TEXT });
                            let label =
                                ui.add(egui::Label::new(text).selectable(false).sense(Sense::click()).truncate());
                            let tip = format!("{} · {}\n{}", a.name, rarity_name(&a.rarity), a.description);
                            label.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked()
                                || clicked
                        })
                        .inner;
                    if clicked {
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
            ui.spacing_mut().interact_size.y = 32.0;
            ui.label(RichText::new("Tienes").color(MUTED));
            let look = || IconLook { size: 32.0, border: Stroke::new(1.5, GREEN), dim: false };
            for (list, is_component) in [(&selection.components, true), (&selection.items, false)] {
                for (id, n) in list {
                    let Some(item) = data.items.get(id) else {
                        continue;
                    };
                    for _ in 0..*n {
                        if icon(ui, images.get(version, &item.icon), &item.name, look()).clicked() {
                            action = Some(if is_component {
                                Action::Component(id.clone(), false)
                            } else {
                                Action::Item(id.clone(), false)
                            });
                        }
                    }
                }
            }
            for key in &selection.units {
                let Some(c) = data.champions.get(key) else {
                    continue;
                };
                if icon(ui, images.get(version, &c.icon), &c.name, look()).clicked() {
                    action = Some(Action::Unit(key.clone()));
                }
            }
            for a in data.augments.iter().filter(|a| selection.augments.contains(&a.key)) {
                if theme::pill(ui, &format!("{}  ×", a.name), false, GREEN).clicked() {
                    action = Some(Action::Augment(a.key.clone()));
                }
            }
        });
        action
    }

    /// Cómo se juega cada artefacto marcado: qué hace y a quién dárselo.
    fn artifact_guide(&mut self, ui: &mut egui::Ui) -> Option<Action> {
        const SHOWN: usize = 6;
        let Self { data, images, selection, .. } = self;
        let version = data.version.as_str();
        let mut action = None;
        for (id, artifact) in data.artifacts.iter().filter(|(id, _)| selection.items.contains_key(*id)) {
            let item = &data.items[id];
            let frame =
                egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, ORANGE.gamma_multiply(0.6))).corner_radius(12);
            // El margen derecho deja la tarjeta alineada con las compos, que ceden espacio a la barra.
            frame
                .inner_margin(egui::Margin::symmetric(14, 10))
                .outer_margin(egui::Margin { right: 6, ..Default::default() })
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        icon(
                            ui,
                            images.get(version, &item.icon),
                            &item.name,
                            IconLook { size: 40.0, border: Stroke::new(1.5, ORANGE), dim: false },
                        );
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&item.name).font(bold(14.0)));
                            ui.label(RichText::new(&artifact.effect).color(MUTED));
                        });
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.add_sized([62.0, 34.0], egui::Label::new(RichText::new("Dáselo a").color(MUTED)));
                        for h in artifact.holders.iter().take(SHOWN) {
                            let Some(c) = data.champions.get(h.key()) else {
                                continue;
                            };
                            let border = pick_border(selection.units.contains(&c.key), theme::cost_color(c.cost));
                            let tip = format!(
                                "{}\nCon él queda en promedio {:.2}, y mejora {:.2} puestos",
                                c.name, h.place, h.gain
                            );
                            if icon(ui, images.get(version, &c.icon), &tip, IconLook { size: 34.0, border, dim: false })
                                .clicked()
                            {
                                action = Some(Action::Unit(c.key.clone()));
                            }
                            ui.label(RichText::new(format!("+{:.2}", h.gain)).font(bold(12.0)).color(GREEN));
                        }
                        ui.label(RichText::new("puestos mejor que su promedio").small().color(MUTED));
                    });
                });
        }
        action
    }

    fn style_filter(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
            if theme::pill(ui, "Todas", self.styles.is_empty() && !self.sevens, GOLD).clicked() {
                self.styles.clear();
                self.sevens = false;
            }
            for style in Style::ALL {
                let n = self.data.comps.iter().filter(|c| c.style == style).count();
                let on = self.styles.contains(&style);
                let r = theme::pill(ui, &format!("{}  {n}", style.label()), on, style_color(style));
                if r.on_hover_text(style.hint()).clicked() {
                    if on {
                        self.styles.retain(|s| *s != style);
                    } else {
                        self.styles.push(style);
                    }
                }
            }
            let n = self.data.comps.iter().filter(|c| c.has_seven(&self.data.champions)).count();
            let r = theme::pill(ui, &format!("Costo 7  {n}"), self.sevens, theme::cost_color(late::COST));
            if r.on_hover_text("Compos que terminan con Rakan, Sona, Barón Nashor o Smeech").clicked() {
                self.sevens = !self.sevens;
            }
        });
    }

    fn comp_card(&mut self, ui: &mut egui::Ui, position: usize, first: bool) -> Option<Action> {
        let Self { data, images, selection, ranking, copied, boards, open, mirrored, .. } = self;
        let version = data.version.as_str();
        let m = &ranking[position];
        let comp = &data.comps[m.comp];
        let mut action = None;
        let id = egui::Id::unique(("compo", m.comp));

        // Se usa el rectángulo del cuadro anterior para saber si el cursor está encima.
        let last = ui.data(|d| d.get_temp::<egui::Rect>(id));
        let hovered = last.is_some_and(|r| ui.rect_contains_pointer(r));
        let hover = ui.ctx().animate_bool_with_time(id.with("cursor"), hovered, theme::FAST);
        let best = first && !selection.is_empty();
        let glow = ui.ctx().animate_bool_with_time(id.with("mejor"), best, theme::MOVE);
        let border = theme::mix(theme::mix(LINE, ACCENT, hover * 0.8), GOLD, glow);

        let frame = egui::Frame::new()
            .fill(theme::mix(CARD, CARD_HOVER, hover))
            .stroke(Stroke::new(1.0 + 0.5 * glow, border))
            .corner_radius(12)
            .inner_margin(egui::Margin { left: 18, right: 14, top: 12, bottom: 12 });
        let shown = frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Por debajo de esto, el nombre y las cifras no caben en la misma línea.
            let narrow = ui.available_width() < 700.0;
            let phone = ui.available_width() < 560.0;
            let mut buttons = |ui: &mut egui::Ui| {
                copy_button(ui, "Copiar", &comp.team_code, copied);
                let is_open = *open == Some(m.comp);
                if theme::pill(ui, "Tablero", is_open, ACCENT).on_hover_text("Dónde poner cada campeón").clicked() {
                    action = Some(Action::Board(m.comp));
                }
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.add_space(6.0);
                for (name, value) in
                    [("victorias", &comp.win), ("top 4", &comp.top4), ("puesto", &format!("{:.2}", comp.avg_place))]
                {
                    if phone && name == "victorias" {
                        continue;
                    }
                    ui.label(RichText::new(name).small().color(MUTED))
                        .on_hover_text(format!("{} partidas", comp.games));
                    ui.label(RichText::new(value).font(bold(13.0)));
                    ui.add_space(8.0);
                }
            };
            let title = |ui: &mut egui::Ui| {
                ui.spacing_mut().interact_size.y = 32.0;
                theme::tier_badge(ui, &comp.tier, 30.0);
                ui.label(RichText::new(&comp.name).font(bold(17.0))).on_hover_text(&comp.key);
                theme::tag(ui, comp.style.label(), style_color(comp.style)).on_hover_text(comp.style.hint());
                if !narrow {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), &mut buttons);
                }
            };
            if narrow {
                ui.horizontal_wrapped(title);
            } else {
                ui.horizontal(title);
            }
            if narrow {
                ui.horizontal(|ui| ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), &mut buttons));
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                for key in &comp.units {
                    let c = &data.champions[key];
                    let border = pick_border(selection.units.contains(key), theme::cost_color(c.cost));
                    if icon(ui, images.get(version, &c.icon), &c.name, IconLook { size: 44.0, border, dim: false })
                        .clicked()
                    {
                        action = Some(Action::Unit(key.clone()));
                    }
                }
            });
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(5.0);
                for t in &comp.traits {
                    let Some(info) = data.traits.get(&t.id) else { continue };
                    let unique = t.rank == traits::Rank::Unique;
                    let count = (!unique).then(|| if t.stars { format!("{}★", t.count) } else { t.count.to_string() });
                    let chip = theme::trait_chip(
                        ui,
                        images.get(version, &info.icon),
                        count.as_deref(),
                        &info.name,
                        theme::rank_color(t.rank),
                    );
                    chip.on_hover_ui(|ui| {
                        ui.label(RichText::new(&info.name).font(bold(13.0)));
                        let mut names: Vec<_> = t.units.iter().map(|u| data.champions[u].name.as_str()).collect();
                        if t.emblem {
                            names.push("un emblema");
                        }
                        ui.label(names.join(", "));
                        if t.stars {
                            ui.label(
                                RichText::new("Cuenta las estrellas de estos campeones. El total es un estimado.")
                                    .color(MUTED),
                            );
                        }
                        if let Some(next) = t.next {
                            ui.label(RichText::new(format!("Siguiente nivel: {next}")).color(MUTED));
                        }
                    });
                }
            });
            ui.add_space(4.0);
            let has_items =
                !selection.components.is_empty() || selection.items.keys().any(|id| !data.artifacts.contains_key(id));
            let carries = |ui: &mut egui::Ui| {
                // Misma altura que los íconos, para que los nombres queden centrados.
                ui.spacing_mut().interact_size.y = 30.0;
                for (carry, states) in comp.carries.iter().zip(&m.items) {
                    let name = data.champions.get(&carry.unit).map_or(carry.unit.as_str(), |c| &c.name);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(RichText::new(name).color(MUTED));
                        for (id, state) in carry.items.iter().zip(states) {
                            let item = &data.items[id];
                            let (border, dim, note) = match state {
                                ItemState::Owned => (Stroke::new(2.5, GREEN), false, " (ya lo tienes)"),
                                ItemState::Craftable => (Stroke::new(2.5, GREEN), false, " (lo puedes armar)"),
                                ItemState::Half => (Stroke::new(2.0, GOLD), false, " (tienes un componente)"),
                                ItemState::Missing => (Stroke::new(1.0, LINE), has_items, ""),
                            };
                            let mut tip = format!("{}{note}", item.name);
                            if let Some([a, b]) = data.recipes.get(id) {
                                let part = |id: &String| data.items.get(id).map_or("?", |i| i.name.as_str());
                                tip = format!("{tip}\n{} + {}", part(a), part(b));
                            }
                            icon(ui, images.get(version, &item.icon), &tip, IconLook { size: 30.0, border, dim });
                        }
                    });
                    ui.add_space(if phone { 0.0 } else { 10.0 });
                }
            };
            // En una columna angosta, un portador por línea.
            if phone {
                ui.vertical(carries);
            } else {
                ui.horizontal_wrapped(carries);
            }
            for l in &comp.late {
                let seven = &data.champions[&l.unit];
                let names = |list: &[String]| {
                    list.iter().map(|u| data.champions[u].name.as_str()).collect::<Vec<_>>().join(", ")
                };
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().interact_size.y = 30.0;
                    let border = pick_border(selection.units.contains(&l.unit), theme::cost_color(seven.cost));
                    let mut tip = seven.name.clone();
                    if let Some(steps) = data.unlock.get(&l.unit) {
                        tip = format!("{tip}\nCómo se desbloquea:\n• {}", steps.join("\n• "));
                    }
                    if icon(ui, images.get(version, &seven.icon), &tip, IconLook { size: 30.0, border, dim: false })
                        .clicked()
                    {
                        action = Some(Action::Unit(l.unit.clone()));
                    }
                    let mut text = format!("Final con {} en nivel {}", seven.name, l.level);
                    if !l.also.is_empty() {
                        text += &format!(", entra {}", names(&l.also));
                    }
                    if !l.out.is_empty() {
                        text += &format!(", sale {}", names(&l.out));
                    }
                    ui.label(RichText::new(text).color(theme::cost_color(seven.cost))).on_hover_text(format!(
                        "Tablero final más jugado con {}: {} partidas del parche {}",
                        seven.name, l.games, data.late_patch
                    ));
                    copy_button(ui, "Copiar final", &l.team_code, copied);
                });
            }
            for a in &m.artifacts {
                let (item, unit) = (&data.items[&a.item], &data.champions[&a.unit]);
                ui.horizontal(|ui| {
                    ui.spacing_mut().interact_size.y = 30.0;
                    let look = IconLook { size: 30.0, border: Stroke::new(2.0, ORANGE), dim: false };
                    icon(ui, images.get(version, &item.icon), &item.name, look);
                    ui.label(RichText::new(format!("Dáselo a {}", unit.name)).color(ORANGE)).on_hover_text(format!(
                        "Con él queda en promedio {:.2}, y mejora {:.2} puestos",
                        a.place, a.gain
                    ));
                });
            }
            if !m.augments.is_empty() {
                let names: Vec<_> =
                    data.augments.iter().filter(|a| m.augments.contains(&a.key)).map(|a| a.name.as_str()).collect();
                ui.label(RichText::new(format!("Encaja con {}", names.join(", "))).color(GREEN));
            }
            let fade = ui.ctx().animate_bool_with_time(id.with("tablero"), *open == Some(m.comp), theme::MOVE);
            if *open == Some(m.comp) {
                board_view(ui, data, images, comp, boards.get(&boards::slug(comp)), mirrored, fade);
            }
        });
        let rect = shown.response.rect;
        ui.data_mut(|d| d.insert_temp(id, rect));
        // Franja del color del nivel, a la izquierda.
        let strip =
            egui::Rect::from_min_size(rect.left_top() + Vec2::new(6.0, 14.0), Vec2::new(3.0, rect.height() - 28.0));
        ui.painter().rect_filled(strip, 2, theme::tier_color(&comp.tier));
        action
    }

    /// Lista de compos. Al reordenarse, cada tarjeta se desliza hasta su nuevo lugar.
    fn comp_list(&mut self, ui: &mut egui::Ui) -> Option<Action> {
        let mut action = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            let top = ui.cursor().top();
            let view = ui.clip_rect().height();
            let visible: Vec<usize> = (0..self.ranking.len())
                .filter(|i| {
                    let comp = &self.data.comps[self.ranking[*i].comp];
                    (self.styles.is_empty() || self.styles.contains(&comp.style))
                        && (!self.sevens || comp.has_seven(&self.data.champions))
                })
                .collect();
            for (n, i) in visible.into_iter().enumerate() {
                let id = egui::Id::unique(("lugar", self.ranking[i].comp));
                // Relativo al contenido, para que desplazar la lista no dispare la animación.
                let target = ui.cursor().top() - top;
                let shown = ui.ctx().animate_value_with_time(id, target, theme::MOVE);
                // Sin recorridos más largos que la ventana: solo estorban.
                let offset = (shown - target).clamp(-view, view);
                let shift = egui::emath::TSTransform::from_translation(Vec2::new(0.0, offset));
                let clicked = ui.with_visual_transform(shift, |ui| {
                    // El recorte también se desplaza; se compensa para no pintar fuera de la lista.
                    ui.set_clip_rect(ui.clip_rect().translate(-shift.translation));
                    self.comp_card(ui, i, n == 0)
                });
                let clicked = clicked.inner;
                action = clicked.or(action.take());
            }
        });
        action
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Guía TFT").font(bold(19.0)));
            let narrow = ui.available_width() + 100.0 < NARROW;
            if !narrow {
                theme::tag(ui, &format!("Set {} · {}", data::SET, self.data.patch), ACCENT);
            }
            ui.add(egui::Label::new(RichText::new(&self.status).small().color(MUTED)).truncate())
                .on_hover_text(self.error.as_deref().unwrap_or(&self.status));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::pill(ui, if narrow { "Limpiar" } else { "Limpiar (Esc)" }, false, GOLD).clicked() {
                    self.clear();
                }
                if !self.live {
                    let r = theme::pill(ui, "Descargar app", false, GREEN);
                    if r.on_hover_text("Versión de escritorio para Windows y Linux, en GitHub").clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(DOWNLOADS));
                    }
                    return;
                }
                let label = if self.update.is_some() { "Actualizando…" } else { "Actualizar" };
                if theme::pill(ui, label, false, ACCENT).clicked() && self.update.is_none() {
                    self.start_update(ui.ctx());
                }
                if theme::pill(ui, "Siempre visible", self.on_top, ACCENT)
                    .on_hover_text("Mantiene la ventana encima del juego")
                    .clicked()
                {
                    self.on_top = !self.on_top;
                    let level = if self.on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal };
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
                }
            });
        });
    }
}

/// Copia un código del planificador y lo confirma por un momento en el mismo botón.
fn copy_button(ui: &mut egui::Ui, label: &str, code: &str, copied: &mut Option<(String, f64)>) {
    let now = ui.input(|i| i.time);
    let done = copied.as_ref().is_some_and(|(last, at)| last == code && now - at < COPIED_TIME);
    let r = theme::pill(ui, if done { "¡Copiada!" } else { label }, done, GREEN);
    if r.on_hover_text("Copia el código. En TFT, abre el Planificador de equipos y pégalo.").clicked() {
        ui.ctx().copy_text(code.to_string());
        *copied = Some((code.to_string(), now));
        // Un cuadro más cuando toca volver al texto normal.
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(COPIED_TIME + 0.05));
    }
}

/// Tablero de 4 filas por 7 casillas, con el frente arriba, como se ve en la partida.
fn board_view(
    ui: &mut egui::Ui,
    data: &GameData,
    images: &mut Images,
    comp: &data::Comp,
    state: Option<&boards::State>,
    mirrored: &mut bool,
    fade: f32,
) {
    // En un celular el tablero se encoge y el texto va debajo.
    let narrow = ui.available_width() < 560.0;
    let size = ((ui.available_width() - 4.0) / 13.5).min(29.0);
    let version = data.version.as_str();
    ui.add_space(6.0);
    let board = match state {
        Some(boards::State::Ready(board)) => board,
        Some(boards::State::Loading) => {
            ui.label(RichText::new("Buscando el tablero en OP.GG…").color(MUTED));
            return;
        }
        None => {
            ui.label(RichText::new("OP.GG aún no tiene tableros de esta compo.").color(MUTED));
            return;
        }
        Some(boards::State::Failed) => {
            ui.label(RichText::new("No pude obtener el tablero. Ciérralo y ábrelo para reintentar.").color(MUTED));
            return;
        }
    };
    let cell_of = |unit: &str| data.champions[unit].ids.iter().find_map(|id| board.cells.get(id)).copied();
    let (dx, dy) = (size * 1.8, size * 1.56);
    let body = |ui: &mut egui::Ui| {
        let (area, _) = ui.allocate_exact_size(Vec2::new(dx * 7.5 + 4.0, dy * 3.0 + size * 2.0 + 8.0), Sense::hover());
        // De atrás hacia el frente, para que los objetos de una fila no queden tapados por la siguiente.
        for y in 1..=4u8 {
            for x in 1..=7u8 {
                // La 2.ª y la 4.ª fila desde el frente van corridas media casilla.
                let row = f32::from(4 - y);
                let indent = if (4 - y) % 2 == 1 { 0.5 } else { 0.0 };
                let center = area.min + Vec2::new((f32::from(x) - 0.5 + indent) * dx + 2.0, row * dy + size + 4.0);
                let source = if *mirrored { 8 - x } else { x };
                let unit = comp.units.iter().find(|u| cell_of(u) == Some((source, y)));
                let id = ui.scope_id().with(("casilla", &comp.key, x, y));
                let Some(key) = unit else {
                    theme::hex(ui, id, center, size, fade, None);
                    continue;
                };
                let c = &data.champions[key];
                let items: Vec<&data::Item> = comp
                    .carries
                    .iter()
                    .filter(|k| k.unit == *key)
                    .flat_map(|k| &k.items)
                    .filter_map(|i| data.items.get(i))
                    .collect();
                let look = theme::HexUnit {
                    texture: images.get(version, &c.icon),
                    name: &c.name,
                    border: theme::cost_color(c.cost),
                    items: items.iter().map(|i| images.get(version, &i.icon)).collect(),
                };
                let mut tip = c.name.clone();
                for i in &items {
                    tip = format!("{tip}\n{}", i.name);
                }
                theme::hex(ui, id, center, size, fade, Some(look)).on_hover_text(tip);
            }
        }
        ui.add_space(12.0);
        ui.vertical(|ui| {
            ui.label(RichText::new("POSICIONAMIENTO").font(bold(12.0)).color(MUTED));
            ui.label("El frente va arriba.");
            if board.games > 0 {
                ui.label(
                    RichText::new(format!("Casillas más usadas en {} tableros de OP.GG.", board.games))
                        .small()
                        .color(MUTED),
                );
            }
            let guessed = |u: &&String| data.champions[*u].ids.iter().any(|id| board.estimated.contains(id));
            let names: Vec<_> = comp.units.iter().filter(guessed).map(|u| data.champions[u].name.as_str()).collect();
            if !names.is_empty() {
                let who = if names.len() == comp.units.len() { "toda la compo".to_string() } else { names.join(", ") };
                ui.label(RichText::new(format!("Estimado según otras compos: {who}")).small().color(GOLD));
            }
            let out: Vec<_> =
                comp.units.iter().filter(|u| cell_of(u).is_none()).map(|u| data.champions[u].name.as_str()).collect();
            if !out.is_empty() {
                ui.label(RichText::new(format!("Sin datos de posición: {}", out.join(", "))).small().color(GOLD));
            }
            ui.add_space(4.0);
            if theme::pill(ui, "Reflejar", *mirrored, ACCENT).on_hover_text("Pasa el tablero al otro lado").clicked() {
                *mirrored = !*mirrored;
            }
        });
    };
    if narrow {
        ui.vertical(body);
    } else {
        ui.horizontal_top(body);
    }
}

fn style_color(style: Style) -> egui::Color32 {
    // El mismo color del costo del carry que define cada estilo.
    theme::cost_color(match style {
        Style::RerollLow => 2,
        Style::Reroll3 => 3,
        Style::Fast8 => 4,
        Style::Fast9 => 5,
    })
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_update(&ctx);
        self.poll_boards();
        self.poll_holders();
        self.images.poll(&ctx);
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.clear();
        }

        let bar = egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(14, 8));
        egui::Panel::top("barra").frame(bar).show_separator_line(false).show(ui, |ui| self.top_bar(ui));
        let foot = egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(14, 4));
        egui::Panel::bottom("fuentes").frame(foot).show_separator_line(false).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new("Compos y aumentos:").small().color(MUTED));
                ui.hyperlink_to(RichText::new("OP.GG").small(), "https://op.gg/tft/meta-trends/comps");
                ui.label(
                    RichText::new(format!("({}). Proyecto de fans, sin aval de Riot Games.", self.data.updated))
                        .small()
                        .color(MUTED),
                );
            });
        });

        let side = egui::Frame::new().fill(PANEL).inner_margin(egui::Margin { left: 14, right: 10, top: 2, bottom: 6 });
        let picker =
            egui::Panel::left("selector").frame(side).resizable(true).show_separator_line(false).default_size(400.0);
        let mut action = None;
        let narrow = ui.available_width() < NARROW;
        if narrow {
            let tabs = egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(14, 6));
            egui::Panel::top("vistas").frame(tabs).show_separator_line(false).show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (picking, name) in [(true, "Lo que tengo"), (false, "Compos")] {
                        if theme::pill(ui, name, self.picking == picking, GOLD).clicked() {
                            self.picking = picking;
                        }
                    }
                });
            });
        }
        if narrow && self.picking {
            action = egui::CentralPanel::default().frame(side).show(ui, |ui| self.picker(ui)).inner;
            if let Some(a) = action {
                self.apply(a, &ctx);
            }
            return;
        }
        if !narrow {
            action = picker.show(ui, |ui| self.picker(ui)).inner;
        }
        let body =
            egui::Frame::new().fill(theme::BG).inner_margin(egui::Margin { left: 14, right: 8, top: 10, bottom: 0 });
        egui::CentralPanel::default().frame(body).show(ui, |ui| {
            self.style_filter(ui);
            if self.selection.is_empty() {
                ui.label(
                    RichText::new("Las mejores compos del meta. Marca lo que te salió y se reordenan.").color(MUTED),
                );
            } else {
                action = self.chosen(ui).or(action.take());
                action = self.artifact_guide(ui).or(action.take());
            }
            ui.add_space(4.0);
            action = self.comp_list(ui).or(action.take());
        });
        if let Some(a) = action {
            self.apply(a, &ctx);
        }
    }
}
