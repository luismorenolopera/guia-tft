//! Recorridos completos con los datos incluidos: de los archivos de origen a la lista ordenada.

use guia_tft::data::{GameData, Sources};
use guia_tft::score::{Selection, add, rank, remove};
use guia_tft::{boards, late};

#[test]
fn a_game_from_start_to_finish() {
    let data = GameData::parse(&Sources::embedded()).unwrap();
    let mut s = Selection::default();
    let meta = rank(&data, &s);
    assert_eq!(meta.len(), data.comps.len());

    // Primera ronda: dos componentes que arman un objeto de Jhin.
    let jhin = data.comps.iter().position(|c| c.key == "Classical Jhin").unwrap();
    let place = |s: &Selection| rank(&data, s).iter().position(|m| m.comp == jhin).unwrap();
    let start = place(&s);
    let [a, b] = &data.recipes[&data.comps[jhin].carries[0].items[0]];
    add(&mut s.components, a);
    add(&mut s.components, b);
    s.units.insert("Jhin".into());
    s.units.insert("Thresh".into());
    assert_eq!(place(&s), 0, "empezó en el puesto {start}");

    // Quitar todo vuelve al orden del meta.
    remove(&mut s.components, a);
    remove(&mut s.components, b);
    s.units.clear();
    assert!(s.is_empty());
    let order = |m: &[guia_tft::score::Match]| m.iter().map(|m| m.comp).collect::<Vec<_>>();
    assert_eq!(order(&rank(&data, &s)), order(&meta));
}

/// La página recibe los datos recortados: debe mostrar lo mismo que el escritorio.
#[test]
fn the_web_data_says_the_same_as_the_desktop() {
    let full = Sources::embedded();
    let json = serde_json::to_string(&full.trimmed().unwrap()).unwrap();
    let web: Sources = serde_json::from_str(&json).unwrap();
    let (a, b) = (GameData::parse(&full).unwrap(), GameData::parse(&web).unwrap());
    assert_eq!(a.champions.keys().collect::<Vec<_>>(), b.champions.keys().collect::<Vec<_>>());
    assert_eq!(a.items.len(), b.items.len());
    assert_eq!(a.augments.len(), b.augments.len());
    assert_eq!(a.artifacts.len(), b.artifacts.len());
    for (x, y) in a.comps.iter().zip(&b.comps) {
        assert_eq!((&x.name, &x.team_code, x.traits.len()), (&y.name, &y.team_code, y.traits.len()));
        assert_eq!(x.late.len(), y.late.len());
    }
}

#[test]
fn a_new_comp_page_becomes_a_board_and_a_final() {
    let data = GameData::parse(&Sources::embedded()).unwrap();
    let comp = data.comps.iter().find(|c| c.key == "Juggernaut Ashe").unwrap();
    // Una página como las de OP.GG, con el tablero de Ashe y Rakan.
    let ids: Vec<&str> = comp.units.iter().map(|u| data.champions[u].ids[0].as_str()).chain(["DA_Rakan19"]).collect();
    let table: Vec<String> = ids.iter().map(|id| format!(r#"{{"key":"{id}"}}"#)).collect();
    let cells: Vec<String> = (0..ids.len())
        .map(|i| format!(r#"{{"champion":{i},"cell":{{"x":{},"y":{}}}}}"#, i % 7 + 1, i / 7 + 1))
        .collect();
    let order: Vec<String> = (0..comp.units.len()).map(|i| format!(r#"{{"champion":{i}}}"#)).collect();
    let page = format!(
        r#"{{"tables":{{"champions":[{}]}},"comp":{{"units":[{}]}},"buildUp":[{{"level":9,"play":50,"units":[{}]}}]}}"#,
        table.join(","),
        order.join(","),
        cells.join(",")
    )
    .replace('"', "\\\"");

    let (order, seen) = boards::read_page(&page).unwrap();
    assert_eq!(boards::place(&order, &seen).cells.len(), comp.units.len());
    let finals = late::find(comp, &seen, &data.champions);
    assert_eq!(finals.len(), 1);
    assert_eq!((finals[0].unit.as_str(), finals[0].level, finals[0].games), ("Rakan", 9, 50));
    assert!(finals[0].out.is_empty() && finals[0].also.is_empty());
}
