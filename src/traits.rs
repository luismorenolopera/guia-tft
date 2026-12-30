//! Rasgos activos de una compo: se cuentan a partir de sus campeones y emblemas.

use std::collections::{BTreeMap, HashMap};

use serde::Deserialize;

use crate::data::{Champion, Comp, Item, Style};

/// Sus niveles no cuentan campeones, sino las estrellas que suman.
const BY_STARS: &str = "DA_KDA19";

/// `assets/traits.json`. Es fijo por set.
#[derive(Deserialize)]
pub struct Table {
    /// Por rasgo, cada nivel como [cantidad, categoría]. Los rasgos únicos no aparecen.
    levels: HashMap<String, Vec<(u32, u8)>>,
    /// Por campeón, sus rasgos.
    units: HashMap<String, Vec<String>>,
}

#[derive(Debug, Clone)]
pub struct Trait {
    pub name: String,
    pub icon: String,
}

/// En orden: así se listan en cada compo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    Prismatic,
    Gold,
    Silver,
    Bronze,
    Unique,
}

#[derive(Debug, Clone)]
pub struct Active {
    /// Id de Data Dragon.
    pub id: String,
    /// Campeones, o estrellas si `stars`.
    pub count: u32,
    pub stars: bool,
    /// La cuenta incluye un emblema que no se sabe quién lleva.
    pub emblem: bool,
    pub rank: Rank,
    pub next: Option<u32>,
    /// Campeones (en inglés) que lo suman.
    pub units: Vec<String>,
}

pub fn table() -> Result<Table, String> {
    serde_json::from_str(include_str!("../assets/traits.json")).map_err(|e| format!("rasgos: {e}"))
}

/// Estrellas con las que suele terminar un campeón según el estilo de la compo. OP.GG no las publica en su lista.
fn usual_stars(cost: u32, style: Style) -> u32 {
    match (style, cost) {
        (Style::RerollLow, 0..=2) | (Style::Reroll3, 3) => 3,
        (Style::RerollLow, 4..) | (_, 5..) => 1,
        _ => 2,
    }
}

/// `traits` lleva los rasgos del set por id, con el nombre en inglés, para reconocer los emblemas.
pub fn active(
    table: &Table,
    traits: &BTreeMap<String, String>,
    champions: &BTreeMap<String, Champion>,
    items: &BTreeMap<String, Item>,
    comp: &Comp,
) -> Vec<Active> {
    let kda = comp.main_trait.as_deref() == Some("K/DA");
    let by_name = |name: &str| traits.iter().find(|(_, en)| en.eq_ignore_ascii_case(name)).map(|(id, _)| id.as_str());
    let mut members: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for unit in &comp.units {
        let Some(champion) = champions.get(unit) else { continue };
        // Hay dos Akali con el mismo nombre; la de K/DA solo va en compos K/DA.
        let id = champion.ids.iter().find(|id| champion.ids.len() == 1 || id.contains("KDA") == kda);
        for t in id.and_then(|id| table.units.get(id)).into_iter().flatten() {
            members.entry(t).or_default().push(unit);
        }
    }
    // OP.GG pone el emblema en el nombre, "Compo (Beach Pop Emblem)", aunque no diga quién lo lleva.
    let titled = comp.key.split_once('(').and_then(|(_, t)| t.strip_suffix(" Emblem)")).and_then(by_name);
    let mut loose = titled;
    for carry in comp.carries.iter().filter(|c| comp.units.contains(&c.unit)) {
        for item in carry.items.iter().filter_map(|i| items.get(i)) {
            let Some(name) = item.key.strip_suffix(" Emblem") else { continue };
            let Some(id) = by_name(name) else { continue };
            loose = loose.filter(|t| *t != id);
            let list = members.entry(id).or_default();
            if !list.contains(&carry.unit.as_str()) {
                list.push(&carry.unit);
            }
        }
    }

    let mut active: Vec<Active> = members
        .into_iter()
        .filter_map(|(id, units)| {
            let stars = id == BY_STARS;
            let emblem = loose == Some(id);
            let count = if stars {
                units.iter().map(|u| usual_stars(champions[*u].cost, comp.style)).sum()
            } else {
                units.len() as u32 + u32::from(emblem)
            };
            let (rank, next) = match table.levels.get(id) {
                None => (Rank::Unique, None),
                Some(levels) => {
                    let (_, category) = levels.iter().rfind(|(n, _)| *n <= count)?;
                    let rank = match category {
                        2 => Rank::Bronze,
                        3 => Rank::Silver,
                        6 => Rank::Prismatic,
                        _ => Rank::Gold,
                    };
                    (rank, levels.iter().map(|(n, _)| *n).find(|n| *n > count))
                }
            };
            Some(Active {
                id: id.to_string(),
                count,
                stars,
                emblem,
                rank,
                next,
                units: units.into_iter().map(String::from).collect(),
            })
        })
        .collect();
    active.sort_by(|a, b| a.rank.cmp(&b.rank).then(b.count.cmp(&a.count)));
    active
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{GameData, Sources};

    fn counts(d: &GameData, comp: &str) -> Vec<(String, u32)> {
        let comp = d.comps.iter().find(|c| c.key == comp).unwrap();
        let mut v: Vec<_> =
            comp.traits.iter().map(|t| (t.id.trim_start_matches("DA_").replace("19", ""), t.count)).collect();
        v.sort();
        v
    }

    #[test]
    fn active_traits_match_the_published_ones() {
        // Lo que muestra OP.GG en la página de estas compos.
        let d = GameData::parse(&Sources::embedded()).unwrap();
        for (comp, want) in [
            // OP.GG suma además Hitmaker 2, por un emblema de Smeech que no viene en su lista.
            (
                "Classical Jhin",
                "Arcanist 2, Bodyguard 2, Encore 2, Frontman 2, Heartsteel 1, Jazz 3, RnB 1, Virtuosos 4",
            ),
            (
                "Juggernaut Ashe",
                "Arcanist 2, Choreographer 2, GlitterBomb 2, Juggernaut 4, OceanSong 4, Swiftstriker 2",
            ),
            // Con emblema.
            ("Pentakill Kayle", "Arcanist 2, DemonVision 3, Juggernaut 2, Pentakill 8, Swiftstriker 2"),
            // Suma estrellas, con emblema y con la Akali de K/DA.
            ("K/DA Seraphine", "Bodyguard 2, Juggernaut 2, KDA 15, Prodigy 2, Seraphine_IndieTrait 1"),
            ("K/DA Ahri", "Bodyguard 2, KDA 15"),
            // Con la otra Akali.
            (
                "True Damage Senna",
                "Akali_TrueDamage_UniqueTrait 1, Amumu_UniqueTrait 1, Heartsteel 1, Hitmaker 2, Mosher 2, TrueDamage 5",
            ),
        ] {
            let got: Vec<String> = counts(&d, comp).iter().map(|(t, n)| format!("{t} {n}")).collect();
            assert_eq!(got.join(", "), want, "{comp}");
        }
    }

    #[test]
    fn every_champion_and_trait_is_known() {
        let d = GameData::parse(&Sources::embedded()).unwrap();
        let table = table().unwrap();
        for id in d.champions.values().flat_map(|c| &c.ids) {
            let traits = table.units.get(id).unwrap_or_else(|| panic!("{id} sin rasgos"));
            assert!(traits.iter().all(|t| d.traits.contains_key(t)), "{id}: {traits:?}");
        }
        assert!(table.levels.keys().all(|t| d.traits.contains_key(t)));
    }

    #[test]
    fn emblem_in_the_title_counts_once() {
        let beach_pop = |src: &Sources| {
            let d = GameData::parse(src).unwrap();
            let comp = d.comps.iter().find(|c| c.key.ends_with("(Beach Pop Emblem)")).unwrap();
            let t = comp.traits.iter().find(|t| t.id == "DA_OceanSong19").unwrap();
            (t.count, t.emblem)
        };
        let mut src = Sources::embedded();
        assert_eq!(beach_pop(&src), (7, false));
        src.comps = src.comps.replace("Yuumi: Beach Pop Emblem, ", "Yuumi: ");
        assert_eq!(beach_pop(&src), (7, true));
    }

    #[test]
    fn next_level_and_rank() {
        let d = GameData::parse(&Sources::embedded()).unwrap();
        let comp = d.comps.iter().find(|c| c.key == "Classical Jhin").unwrap();
        let classical = &comp.traits.iter().find(|t| t.id == "DA_Virtuosos19").unwrap();
        assert_eq!((classical.rank, classical.next), (Rank::Silver, Some(6)));
        assert!(comp.traits.is_sorted_by_key(|t| t.rank));
    }
}
