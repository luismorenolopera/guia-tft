//! La ventana de verdad, sin pantalla: se hace clic en lo que ve el jugador y se revisa lo que cambia.

use eframe::egui::{Key, OutputCommand, Vec2};
use egui_kittest::kittest::Queryable;
use egui_kittest::{Harness, HarnessBuilder};
use guia_tft::app::App;
use guia_tft::data::Sources;

fn open(size: Vec2) -> Harness<'static, App> {
    let mut window = HarnessBuilder::default()
        .with_size(size)
        .build_eframe(|cc| App::offline(&cc.egui_ctx, Sources::embedded(), &[]).unwrap());
    window.run();
    window
}

fn desktop() -> Harness<'static, App> {
    open(Vec2::new(1180.0, 800.0))
}

/// Altura a la que se ve la compo, o `None` si no está en pantalla.
fn height(window: &Harness<App>, comp: &str) -> Option<f32> {
    window.query_all_by_label(comp).map(|n| n.rect().top()).next()
}

#[test]
fn an_artifact_reorders_the_list_and_escape_clears_it() {
    let mut w = desktop();
    assert!(w.query_by_label("Tienes").is_none());
    let first = height(&w, "Pentakill Mordekaiser").expect("la mejor del meta va primero");

    w.get_by_label("Artefactos").click();
    w.run();
    w.get_by_label("Hidra Titánica").click();
    w.run();
    assert!(w.query_by_label("Tienes").is_some());
    let kaisa = height(&w, "Tirotruco Kai'Sa/Draven").expect("sube la compo de Kai'Sa");
    assert!(height(&w, "Pentakill Mordekaiser").is_none_or(|y| y > kaisa));

    w.key_press(Key::Escape);
    w.run();
    assert!(w.query_by_label("Tienes").is_none());
    assert_eq!(height(&w, "Pentakill Mordekaiser"), Some(first));
}

#[test]
fn copy_puts_the_team_code_in_the_clipboard() {
    let mut w = desktop();
    w.get_all_by_label("Copiar").next().unwrap().click();
    // Un solo paso: después de ese cuadro el comando ya se entregó.
    let mut copied = None;
    for _ in 0..4 {
        w.step();
        copied = copied.or(w.output().platform_output.commands.iter().find_map(|c| match c {
            OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        }));
    }
    assert_eq!(copied.as_deref(), Some("0244b43f41940141d42243940b447000TFTSet19"));
}

#[test]
fn the_board_opens_and_closes() {
    let mut w = desktop();
    w.get_all_by_label("Tablero").next().unwrap().click();
    w.run();
    assert!(w.query_by_label("POSICIONAMIENTO").is_some());
    w.get_all_by_label("Tablero").next().unwrap().click();
    w.run();
    assert!(w.query_by_label("POSICIONAMIENTO").is_none());
}

#[test]
fn a_phone_shows_one_view_at_a_time() {
    let mut w = open(Vec2::new(390.0, 800.0));
    assert!(w.query_by_label("COMPONENTES").is_some());
    assert!(height(&w, "Pentakill Mordekaiser").is_none());
    w.get_by_label("Compos").click();
    w.run();
    assert!(w.query_by_label("COMPONENTES").is_none());
    w.get_all_by_label("Tablero").next().unwrap().click();
    w.run();
    assert!(w.query_by_label("POSICIONAMIENTO").is_some());
    // Nada se sale de la pantalla.
    for node in w.query_all_by_label("Copiar") {
        assert!(node.rect().right() <= 390.0, "{:?}", node.rect());
    }
}

#[test]
fn the_name_never_overlaps_the_numbers() {
    for width in [820.0, 1024.0, 1100.0, 1180.0] {
        let w = open(Vec2::new(width, 800.0));
        let name = w.query_all_by_label("Fast 9").next().map(|n| n.rect());
        let name = name.unwrap_or_else(|| w.get_by_label("Pentakill Mordekaiser").rect());
        let number = w.query_all_by_label("4.16").next().unwrap().rect();
        assert!(!name.intersects(number), "ancho {width}: {name:?} y {number:?}");
        for node in w.query_all_by_label("Copiar") {
            assert!(node.rect().right() <= width, "ancho {width}: {:?}", node.rect());
        }
    }
}
