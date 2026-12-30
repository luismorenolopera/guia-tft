//! Posicionamiento: dónde va cada campeón, según tableros reales que publica OP.GG.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::data::{Comp, cache_dir, get_text, normalize};

/// Casilla del tablero. `x` va de 1 a 7; `y` va de 1 (fila de atrás) a 4 (fila del frente).
pub type Cell = (u8, u8);

/// Id de Data Dragon -> casilla.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, Deserialize)]
pub struct Board {
    pub cells: BTreeMap<String, Cell>,
    /// Partidas en las que se basa.
    pub games: u32,
    /// Campeones sin tableros en esta compo: su casilla es la habitual en otras compos.
    #[serde(default)]
    pub estimated: Vec<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Snapshot {
    pub patch: String,
    pub boards: BTreeMap<String, Board>,
}

/// Un tablero observado y cuántas veces se jugó.
pub struct Seen {
    pub level: u32,
    pub plays: u32,
    pub units: Vec<(String, Cell)>,
}

pub enum State {
    Loading,
    Ready(Board),
    Failed,
}

pub fn read(text: &str) -> Result<Snapshot, String> {
    serde_json::from_str(text).map_err(|e| format!("tableros: {e}"))
}

/// Tableros que vienen con los datos, si son del mismo parche.
pub fn included(text: &str, patch: &str) -> HashMap<String, State> {
    let Ok(snapshot) = read(text) else { return HashMap::new() };
    if snapshot.patch != patch {
        return HashMap::new();
    }
    snapshot.boards.into_iter().map(|(slug, b)| (slug, State::Ready(b))).collect()
}

/// Nombre de la página de la compo en OP.GG: "Trickshot Kai'Sa/Draven" -> "trickshot-draven-kaisa".
pub fn slug(comp: &Comp) -> String {
    let name = comp.key.split(" (").next().unwrap_or(&comp.key);
    let part = |s: &str| {
        let clean: String = s.to_lowercase().replace('\'', "");
        clean.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join("-")
    };
    let prefix = comp.main_trait.as_deref().unwrap_or("");
    let mut carries: Vec<String> = name[prefix.len()..].split('/').map(part).filter(|p| !p.is_empty()).collect();
    carries.sort();
    let mut all = vec![part(prefix)];
    all.extend(carries);
    all.retain(|p| !p.is_empty());
    all.join("-")
}

/// Lee el tablero de la caché de este parche o lo descarga.
pub fn load(patch: &str, slug: &str) -> Result<Board, String> {
    let path = cache_dir().map(|d| d.join("tableros").join(normalize(patch)).join(format!("{slug}.json")));
    if let Some(p) = &path
        && let Ok(text) = std::fs::read_to_string(p)
        && let Ok(board) = serde_json::from_str(&text)
    {
        return Ok(board);
    }
    let board = parse_page(&get_text(&format!("https://op.gg/tft/meta-trends/comps/{slug}"))?)?;
    if let Some(p) = path
        && let Some(parent) = p.parent()
        && std::fs::create_dir_all(parent).is_ok()
        && let Ok(text) = serde_json::to_string(&board)
    {
        let _ = std::fs::write(p, text);
    }
    Ok(board)
}

/// Primer valor JSON que sigue a `key` dentro del texto.
fn value_after(text: &str, key: &str) -> Option<Value> {
    text.match_indices(key).find_map(|(i, _)| {
        let rest = &text[i + key.len()..];
        if !rest.starts_with(['[', '{']) {
            return None;
        }
        serde_json::Deserializer::from_str(rest).into_iter::<Value>().next()?.ok()
    })
}

fn parse_page(html: &str) -> Result<Board, String> {
    let (order, seen) = read_page(html)?;
    let board = place(&order, &seen);
    if board.cells.is_empty() { Err("OP.GG no tiene tableros de esta compo".into()) } else { Ok(board) }
}

/// Campeones de la compo, del más al menos importante, y los tableros que publica la página.
pub fn read_page(html: &str) -> Result<(Vec<String>, Vec<Seen>), String> {
    // Los datos vienen dentro de cadenas de JavaScript, con las comillas escapadas.
    let text = html.replace("\\\"", "\"").replace("\\\\", "\\");
    let missing = |what: &str| format!("OP.GG cambió el formato de la página: falta {what}");
    let champions = value_after(&text, "\"tables\":{\"champions\":").ok_or_else(|| missing("campeones"))?;
    let comp = value_after(&text, "\"comp\":").ok_or_else(|| missing("compo"))?;
    let boards = value_after(&text, "\"buildUp\":").ok_or_else(|| missing("tableros"))?;

    let id = |unit: &Value| -> Option<String> {
        let index = unit["champion"].as_u64()? as usize;
        Some(champions[index]["key"].as_str()?.to_string())
    };
    let order: Vec<String> = comp["units"].as_array().into_iter().flatten().filter_map(id).collect();
    let seen: Vec<Seen> = boards
        .as_array()
        .into_iter()
        .flatten()
        .map(|b| Seen {
            level: b["level"].as_u64().unwrap_or(0) as u32,
            plays: b["play"].as_u64().unwrap_or(0) as u32,
            units: b["units"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|u| {
                    let cell = (u["cell"]["x"].as_u64()? as u8, u["cell"]["y"].as_u64()? as u8);
                    ((1..=7).contains(&cell.0) && (1..=4).contains(&cell.1)).then_some((id(u)?, cell))
                })
                .collect(),
        })
        .collect();
    Ok((order, seen))
}

/// Casilla más usada de cada campeón, sin repetir casillas.
pub fn place(order: &[String], seen: &[Seen]) -> Board {
    let Some(carry) = order.first() else { return Board::default() };
    let mut votes: HashMap<&str, BTreeMap<Cell, f64>> = HashMap::new();
    for b in seen {
        // Un tablero y su reflejo son la misma idea: se orientan con el carry a la izquierda.
        let side = b.units.iter().find(|(u, _)| u == carry).map(|(_, c)| c.0);
        // Los niveles altos se parecen más al tablero final. Sin carry no se sabe la orientación.
        let trust = if side.is_some() { 1.0 } else { 0.2 };
        let weight = f64::from(b.plays * b.level * b.level) * trust;
        for (unit, (x, y)) in &b.units {
            let x = if side.is_some_and(|s| s > 4) { 8 - x } else { *x };
            *votes.entry(unit).or_default().entry((x, *y)).or_default() += weight;
        }
    }
    let mut cells: BTreeMap<String, Cell> = BTreeMap::new();
    for unit in order {
        let Some(options) = votes.get(unit.as_str()) else { continue };
        if cells.contains_key(unit) {
            continue;
        }
        let taken = |c: &Cell| cells.values().any(|t| t == c);
        // Primero la fila y luego la casilla: un tanque repartido por todo el frente
        // no debe terminar atrás porque ahí se concentre una minoría.
        let mut rows: BTreeMap<u8, f64> = BTreeMap::new();
        for (c, w) in options {
            *rows.entry(c.1).or_default() += w;
        }
        let mut rows: Vec<(u8, f64)> = rows.into_iter().collect();
        rows.sort_by(|a, b| b.1.total_cmp(&a.1));
        let cell = rows.iter().find_map(|(y, _)| {
            let mut used: Vec<(Cell, f64)> = options.iter().filter(|(c, _)| c.1 == *y).map(|(c, w)| (*c, *w)).collect();
            used.sort_by(|a, b| b.1.total_cmp(&a.1));
            let favorite = used[0].0.0;
            // Si las casillas usadas están ocupadas, la libre más cercana de la fila.
            used.iter()
                .map(|(c, _)| *c)
                .find(|c| !taken(c))
                .or_else(|| (1..=7).map(|x| (x, *y)).filter(|c| !taken(c)).min_by_key(|c| c.0.abs_diff(favorite)))
        });
        if let Some(cell) = cell {
            cells.insert(unit.clone(), cell);
        }
    }
    Board { cells, games: seen.iter().map(|b| b.plays).sum(), estimated: Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{GameData, Sources};

    fn seen(plays: u32, level: u32, units: &[(&str, Cell)]) -> Seen {
        Seen { level, plays, units: units.iter().map(|(u, c)| (u.to_string(), *c)).collect() }
    }

    #[test]
    fn mirrored_boards_count_as_one() {
        let order = ["A".to_string(), "B".to_string()];
        let b =
            place(&order, &[seen(3, 8, &[("A", (1, 1)), ("B", (3, 4))]), seen(2, 8, &[("A", (7, 1)), ("B", (5, 4))])]);
        assert_eq!(b.cells["A"], (1, 1));
        assert_eq!(b.cells["B"], (3, 4));
        assert_eq!(b.games, 5);
    }

    #[test]
    fn the_row_matters_more_than_one_popular_cell() {
        let order = ["A".to_string(), "T".to_string()];
        let b = place(
            &order,
            &[
                seen(3, 8, &[("A", (1, 1)), ("T", (3, 4))]),
                seen(3, 8, &[("A", (1, 1)), ("T", (4, 4))]),
                seen(4, 8, &[("A", (1, 1)), ("T", (6, 1))]),
            ],
        );
        assert_eq!(b.cells["T"].1, 4);
    }

    #[test]
    fn two_units_never_share_a_cell() {
        let order: Vec<String> = ["A", "B", "C"].map(String::from).to_vec();
        let b =
            place(&order, &[seen(1, 5, &[("A", (1, 1))]), seen(1, 5, &[("B", (1, 1))]), seen(1, 5, &[("C", (1, 1))])]);
        let mut cells: Vec<_> = b.cells.values().collect();
        cells.sort();
        cells.dedup();
        assert_eq!(cells.len(), 3);
    }

    #[test]
    fn reads_a_page() {
        let page = r#"x \"tables\":{\"champions\":[{\"key\":\"DA_A\",\"name\":\"a \\\"b\\\"\"},{\"key\":\"DA_B\"}]} \"comp\":{\"units\":[{\"champion\":1},{\"champion\":0}]},\"buildUp\":[{\"level\":8,\"play\":4,\"units\":[{\"champion\":1,\"cell\":{\"x\":7,\"y\":1}},{\"champion\":0,\"cell\":{\"x\":4,\"y\":4}},{\"champion\":0,\"cell\":null}]}]"#;
        let b = parse_page(page).unwrap();
        assert_eq!(b.cells["DA_B"], (1, 1));
        assert_eq!(b.cells["DA_A"], (4, 4));
        assert!(parse_page("<html></html>").is_err());
    }

    #[test]
    fn every_comp_has_an_embedded_board() {
        let d = GameData::parse(&Sources::embedded()).unwrap();
        let text = Sources::embedded().extras.boards;
        let boards = included(&text, &d.patch);
        for c in &d.comps {
            let Some(State::Ready(b)) = boards.get(&slug(c)) else { panic!("{} -> {}", c.key, slug(c)) };
            let placed =
                c.units.iter().filter(|u| d.champions[*u].ids.iter().any(|id| b.cells.contains_key(id))).count();
            assert!(placed == c.units.len(), "{}: {placed} de {}", c.key, c.units.len());
        }
        assert!(included(&text, "20.1").is_empty());
    }
}
