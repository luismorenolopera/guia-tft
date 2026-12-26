//! Artefactos: qué hace cada uno y qué campeones rinden más cuando lo llevan.
//!
//! `assets/artifacts.json` trae los datos de un parche. Con otro parche se consulta OP.GG al marcar el artefacto y,
//! mientras llega la respuesta, se usa la copia incluida.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::data::{Comp, cache_dir, get_text, normalize, table_rows};

/// Mejora mínima en puestos para recomendar a un campeón.
const MIN_GAIN: f32 = 0.05;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "(String, f32, f32)", into = "(String, f32, f32)")]
pub struct Holder {
    /// Nombre en inglés, como en OP.GG: "Akali (K/DA)".
    unit: String,
    /// Puesto medio con el artefacto.
    pub place: f32,
    /// Puestos que mejora frente al promedio del campeón.
    pub gain: f32,
}

impl From<(String, f32, f32)> for Holder {
    fn from((unit, place, gain): (String, f32, f32)) -> Self {
        Self { unit, place, gain }
    }
}

impl From<Holder> for (String, f32, f32) {
    fn from(h: Holder) -> Self {
        (h.unit, h.place, h.gain)
    }
}

impl Holder {
    /// Clave del campeón en la app, que no distingue a las dos Akali.
    pub fn key(&self) -> &str {
        self.unit.split(" (").next().unwrap_or(&self.unit)
    }

    /// La Akali de K/DA solo va en compos K/DA.
    fn plays_in(&self, comp: &Comp) -> bool {
        let kda = comp.main_trait.as_deref() == Some("K/DA");
        comp.units.iter().any(|u| u == self.key()) && (!self.unit.contains('(') || self.unit.contains("K/DA") == kda)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Artifact {
    pub effect: String,
    /// De mayor a menor mejora.
    pub holders: Vec<Holder>,
}

#[derive(Deserialize)]
pub struct Snapshot {
    pub patch: String,
    pub artifacts: BTreeMap<String, Artifact>,
}

pub fn embedded() -> Result<Snapshot, String> {
    serde_json::from_str(include_str!("../assets/artifacts.json")).map_err(|e| format!("artefactos: {e}"))
}

/// Mejor portador del artefacto en una compo y los puntos que le da.
pub fn best_holder<'a>(artifact: &'a Artifact, comp: &Comp) -> Option<(&'a Holder, f32)> {
    let points = |h: &Holder| {
        let role = match comp.carries.iter().position(|c| c.unit == h.key()) {
            Some(0) => 1.0,
            Some(_) => 0.85,
            None => 0.6,
        };
        (4.0 + 10.0 * h.gain).min(18.0) * role
    };
    artifact.holders.iter().filter(|h| h.plays_in(comp)).map(|h| (h, points(h))).max_by(|a, b| a.1.total_cmp(&b.1))
}

/// Portadores en el parche actual: de la caché o de OP.GG.
pub fn load(patch: &str, id: &str) -> Result<Vec<Holder>, String> {
    let dir = cache_dir().map(|d| d.join("artefactos").join(normalize(patch)));
    let path = dir.as_ref().map(|d| d.join(format!("{id}.json")));
    if let Some(p) = &path
        && let Ok(text) = std::fs::read_to_string(p)
        && let Ok(holders) = serde_json::from_str(&text)
    {
        return Ok(holders);
    }
    let averages = get_text("https://op.gg/tft/meta-trends/champion.md")?;
    let page = get_text(&format!("https://op.gg/tft/meta-trends/item/{id}.md"))?;
    let holders = parse(&averages, &page)?;
    if let Some(d) = dir
        && let Some(p) = path
        && std::fs::create_dir_all(d).is_ok()
        && let Ok(text) = serde_json::to_string(&holders)
    {
        let _ = std::fs::write(p, text);
    }
    Ok(holders)
}

/// Las filas con número de puesto tienen al menos 1.000 partidas; las demás se descartan.
fn parse(averages: &str, page: &str) -> Result<Vec<Holder>, String> {
    let ranked = |md| table_rows(md).filter(|c| c.len() >= 6 && c[0].parse::<u32>().is_ok());
    let averages: HashMap<&str, f32> = ranked(averages).filter_map(|c| Some((c[1], c[3].parse().ok()?))).collect();
    let (_, table) =
        page.split_once("## Champions holding this item").ok_or("OP.GG cambió el formato de los objetos")?;
    let mut holders: Vec<Holder> = ranked(table)
        .filter_map(|c| {
            let place: f32 = c[2].parse().ok()?;
            Some(Holder { unit: c[1].to_string(), place, gain: averages.get(c[1])? - place })
        })
        .filter(|h| h.gain >= MIN_GAIN - 0.001)
        .collect();
    if averages.is_empty() {
        return Err("OP.GG cambió el formato de los campeones".into());
    }
    holders.sort_by(|a, b| b.gain.total_cmp(&a.gain));
    Ok(holders)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{GameData, Sources};

    #[test]
    fn every_artifact_and_holder_is_known() {
        let d = GameData::parse(&Sources::embedded()).unwrap();
        let ids: Vec<_> = d.items.keys().filter(|id| id.contains("Artifact")).collect();
        assert_eq!(ids, d.artifacts.keys().collect::<Vec<_>>());
        for (id, a) in &d.artifacts {
            assert!(!a.holders.is_empty() && !a.effect.is_empty(), "{id}");
            assert!(a.holders.iter().all(|h| d.champions.contains_key(h.key())), "{id}");
            assert!(a.holders.is_sorted_by(|a, b| a.gain >= b.gain), "{id}");
        }
    }

    #[test]
    fn reads_a_page() {
        let averages = "| Rank | Champion | Cost | Avg. place | Top 4 rate | Win rate | Games | Most used items |\n\
            | --- | --- | --- | --- | --- | --- | --- | --- |\n\
            | 1 | Jhin | 4 | 4.23 | 54.9% | 15.4% | 435,725 | Infinity Edge |\n\
            | 2 | Qiyana | 2 | 4.46 | 50.4% | 12.3% | 459,389 | Deathblade |\n\
            | 3 | Kayle | 4 | 4.21 | 56.9% | 11.7% | 546,845 | Void Staff |\n";
        let page = "## Fishbones\n\n| Item | Recipe | Avg. place | Top 4 rate | Win rate | Games |\n\
            | Fishbones | — | 4.33 | 53.4% | 12.7% | 57,847 |\n\n## Champions holding this item\n\n\
            | Rank | Champion | Avg. place | Top 4 rate | Win rate | Games |\n| --- | --- | --- | --- | --- | --- |\n\
            | 1 | Jhin | 3.97 | 60.0% | 17.4% | 5,413 |\n| 2 | Qiyana | 3.76 | 64.0% | 18.8% | 2,250 |\n\
            | 3 | Kayle | 4.78 | 45.8% | 6.7% | 1,522 |\n\
            | — (fewer than 1,000 games, not ranked) | Sona | 2.25 | 100.0% | 37.5% | 8 |\n";
        let holders = parse(averages, page).unwrap();
        // Kayle empeora con él, y Sona casi no tiene partidas.
        assert_eq!(holders.iter().map(|h| h.key()).collect::<Vec<_>>(), ["Qiyana", "Jhin"]);
        assert!((holders[0].gain - 0.70).abs() < 0.001);
        assert!(parse(averages, "<html>").is_err());
    }

    #[test]
    fn each_akali_only_fits_her_comps() {
        let d = GameData::parse(&Sources::embedded()).unwrap();
        let comp = |key: &str| d.comps.iter().find(|c| c.key == key).unwrap();
        let kda = Holder { unit: "Akali (K/DA)".into(), place: 4.0, gain: 0.1 };
        assert!(kda.plays_in(comp("K/DA Ahri")) && !kda.plays_in(comp("True Damage Senna")));
    }
}
