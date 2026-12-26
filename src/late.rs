//! Tableros finales con campeones de costo 7: qué compo los usa, en qué nivel entran y a quién reemplazan.
//!
//! La lista de compos de OP.GG casi no los trae, así que salen de los tableros más jugados en la página de cada compo.

use std::collections::HashMap;

use serde::Deserialize;

/// Costo de los campeones que se desbloquean durante la partida.
pub const COST: u32 = 7;

#[derive(Deserialize)]
pub struct Snapshot {
    pub patch: String,
    /// Condiciones para desbloquear a cada campeón.
    pub unlock: HashMap<String, Vec<String>>,
    pub boards: Vec<Entry>,
}

#[derive(Deserialize)]
pub struct Entry {
    /// Página de la compo en OP.GG.
    pub comp: String,
    pub unit: String,
    level: u32,
    games: u32,
    /// Campeones de la compo que salen.
    out: Vec<String>,
    /// Otros que entran.
    also: Vec<String>,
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

pub fn embedded() -> Result<Snapshot, String> {
    serde_json::from_str(include_str!("../assets/late.json")).map_err(|e| format!("costo 7: {e}"))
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
        let s = embedded().unwrap();
        for e in &s.boards {
            assert_eq!(d.champions[&e.unit].cost, COST);
            assert!(s.unlock.contains_key(&e.unit));
            assert!(e.out.iter().chain(&e.also).all(|u| d.champions.contains_key(u)), "{} {}", e.comp, e.unit);
        }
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
