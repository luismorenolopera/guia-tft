//! Tableros finales con campeones de costo 7: qué compo los usa, en qué nivel entran y a quién reemplazan.
//!
//! La lista de compos de OP.GG casi no los trae, así que salen de los tableros más jugados en la página de cada compo.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::boards::{Seen, slug};
use crate::data::{Champion, Comp};

/// Costo de los campeones que se desbloquean durante la partida.
pub const COST: u32 = 7;

#[derive(Serialize, Deserialize)]
pub struct Snapshot {
    pub patch: String,
    /// Condiciones para desbloquear a cada campeón.
    pub unlock: BTreeMap<String, Vec<String>>,
    pub boards: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
pub struct Entry {
    /// Página de la compo en OP.GG.
    pub comp: String,
    pub unit: String,
    pub level: u32,
    pub games: u32,
    /// Campeones de la compo que salen.
    pub out: Vec<String>,
    /// Otros que entran.
    pub also: Vec<String>,
}

/// Versión final de una compo con un campeón de costo 7.
#[derive(Debug, Clone)]
pub struct Late {
    pub unit: String,
    pub level: u32,
    /// Partidas del tablero en el que se basa.
    pub games: u32,
    pub out: Vec<String>,
    pub also: Vec<String>,
    pub team_code: String,
}

pub fn read(text: &str) -> Result<Snapshot, String> {
    serde_json::from_str(text).map_err(|e| format!("costo 7: {e}"))
}

/// Partidas mínimas del tablero para mostrarlo.
const MIN_GAMES: u32 = 20;
/// Campeones que pueden salir. Con más cambios ya es otra compo.
const MAX_OUT: usize = 2;

/// Por cada campeón de costo 7 que la compo no trae, el tablero más jugado que lo incluye.
pub fn find(comp: &Comp, seen: &[Seen], champions: &BTreeMap<String, Champion>) -> Vec<Entry> {
    // Sona cambia de id según su rasgo ("DA_Sona19_KDA"). Lo que no es un campeón, como una invocación, se ignora.
    let name = |id: &str| {
        let is =
            |own: &String| id.strip_prefix(own.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('_'));
        champions.values().find(|c| c.ids.iter().any(is)).map(|c| c.key.clone())
    };
    let boards: Vec<(&Seen, Vec<String>)> = seen
        .iter()
        .filter(|b| b.plays >= MIN_GAMES)
        .map(|b| (b, b.units.iter().filter_map(|(id, _)| name(id)).collect::<Vec<_>>()))
        .filter(|(_, units)| {
            let out = comp.units.iter().filter(|u| !units.contains(u)).count();
            out <= MAX_OUT && comp.carries.first().is_none_or(|c| units.contains(&c.unit))
        })
        .collect();
    let sevens = champions.values().filter(|c| c.cost == COST && !comp.units.contains(&c.key));
    let mut found = Vec::new();
    for c in sevens {
        let with = boards.iter().filter(|(_, units)| units.contains(&c.key));
        let Some((board, units)) = with.max_by_key(|(b, _)| b.plays) else { continue };
        let mut also: Vec<String> = units.iter().filter(|u| **u != c.key && !comp.units.contains(u)).cloned().collect();
        also.sort();
        also.dedup();
        found.push(Entry {
            comp: slug(comp),
            unit: c.key.clone(),
            level: board.level,
            games: board.plays,
            out: comp.units.iter().filter(|u| !units.contains(u)).cloned().collect(),
            also,
        });
    }
    found
}

impl Entry {
    /// Aplica el cambio a los campeones actuales de la compo. `None` si ya incluye al de costo 7.
    pub fn apply(&self, units: &[String], team_code: impl Fn(&[String]) -> String) -> Option<Late> {
        if units.contains(&self.unit) {
            return None;
        }
        // La lista de OP.GG puede haber cambiado desde la copia.
        let out: Vec<String> = self.out.iter().filter(|u| units.contains(u)).cloned().collect();
        let also: Vec<String> = self.also.iter().filter(|u| !units.contains(u)).cloned().collect();
        let mut all: Vec<String> = units.iter().filter(|u| !out.contains(u)).cloned().collect();
        all.extend(also.iter().cloned());
        all.push(self.unit.clone());
        let team_code = team_code(&all);
        Some(Late { unit: self.unit.clone(), level: self.level, games: self.games, out, also, team_code })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{GameData, Sources};

    #[test]
    fn every_name_is_known() {
        let d = GameData::parse(&Sources::embedded()).unwrap();
        let s = read(&Sources::embedded().extras.late).unwrap();
        for e in &s.boards {
            assert_eq!(d.champions[&e.unit].cost, COST);
            assert!(s.unlock.contains_key(&e.unit));
            assert!(e.out.iter().chain(&e.also).all(|u| d.champions.contains_key(u)), "{} {}", e.comp, e.unit);
        }
    }

    #[test]
    fn finds_the_most_played_board_with_a_seven() {
        let d = GameData::parse(&Sources::embedded()).unwrap();
        let comp = d.comps.iter().find(|c| c.key == "Classical Jhin").unwrap();
        let id = |u: &str| d.champions[u].ids[0].clone();
        let board = |plays: u32, extra: &str, out: &str| Seen {
            level: 9,
            plays,
            units: comp
                .units
                .iter()
                .filter(|u| *u != out)
                .map(|u| id(u))
                .chain([extra.into()])
                .map(|u| (u, (1, 1)))
                .collect(),
        };
        let seen = [
            board(30, "DA_Rakan19", ""),
            board(90, "DA_Rakan19", "Smeech"),
            board(40, "DA_Sona19_KDA", ""),
            board(5, "DA_BaronNashor19", ""),
            // Sin Jhin, o con casi todo cambiado, no es esta compo.
            board(500, "DA_Rakan19", "Jhin"),
            Seen { level: 9, plays: 900, units: vec![(id("Jhin"), (1, 1)), ("DA_Rakan19".into(), (2, 1))] },
        ];
        let found = find(comp, &seen, &d.champions);
        let short: Vec<_> = found.iter().map(|e| (e.unit.as_str(), e.games, e.out.len(), e.also.len())).collect();
        assert_eq!(short, [("Rakan", 90, 1, 0), ("Sona", 40, 0, 0)]);
    }

    #[test]
    fn rakan_replaces_smeech_in_the_jhin_comp() {
        let d = GameData::parse(&Sources::embedded()).unwrap();
        let comp = d.comps.iter().find(|c| c.key == "Classical Jhin").unwrap();
        let late = comp.late.iter().find(|l| l.unit == "Rakan").unwrap();
        assert_eq!(late.out, ["Smeech"]);
        // 1096 y 1066 en el planificador.
        assert!(late.team_code.contains("448") && !late.team_code.contains("42a"));
        assert!(comp.late.iter().all(|l| l.unit != "Smeech"));
    }
}
