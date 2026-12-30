//! Ordena las compos según lo que el jugador ya tiene.

use std::collections::{BTreeMap, BTreeSet};

use crate::artifacts;
use crate::data::{Comp, GameData};
use crate::late;

#[derive(Default, Clone, PartialEq)]
pub struct Selection {
    pub components: BTreeMap<String, u32>,
    pub items: BTreeMap<String, u32>,
    pub units: BTreeSet<String>,
    pub augments: BTreeSet<String>,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.components.is_empty() && self.items.is_empty() && self.units.is_empty() && self.augments.is_empty()
    }
}

pub fn add(map: &mut BTreeMap<String, u32>, id: &str) {
    *map.entry(id.to_string()).or_default() += 1;
}

pub fn remove(map: &mut BTreeMap<String, u32>, id: &str) {
    if let Some(n) = map.get_mut(id) {
        *n -= 1;
        if *n == 0 {
            map.remove(id);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemState {
    Missing,
    /// Tienes uno de sus dos componentes.
    Half,
    /// Lo puedes armar con tus componentes.
    Craftable,
    /// Ya lo tienes armado.
    Owned,
}

#[derive(Debug, Clone)]
pub struct Match {
    pub comp: usize,
    pub score: f32,
    /// Mismo orden que `carries[i].items[j]`.
    pub items: Vec<Vec<ItemState>>,
    /// Aumentos elegidos que favorecen esta compo.
    pub augments: Vec<String>,
    /// Artefactos elegidos y el campeón de la compo que mejor los usa.
    pub artifacts: Vec<ArtifactUse>,
}

#[derive(Debug, Clone)]
pub struct ArtifactUse {
    pub item: String,
    pub unit: String,
    pub place: f32,
    pub gain: f32,
}

/// Peso de los objetos según la importancia del portador (OP.GG los lista en orden).
const CARRY_WEIGHT: [f32; 4] = [1.0, 0.7, 0.55, 0.4];

struct Want<'a> {
    id: &'a str,
    at: (usize, usize),
    weight: f32,
}

/// Mejor conjunto de objetos que se puede armar a la vez con los componentes dados.
fn best_craft<'a>(wants: &[Want<'a>], data: &GameData, have: &mut BTreeMap<String, u32>) -> (f32, Vec<usize>) {
    fn go(
        i: usize,
        wants: &[Want],
        data: &GameData,
        have: &mut BTreeMap<String, u32>,
        value: f32,
        picked: &mut Vec<usize>,
        best: &mut (f32, Vec<usize>),
    ) {
        if value > best.0 {
            *best = (value, picked.clone());
        }
        // Sin dos componentes ya no se puede armar nada más.
        if i == wants.len() || have.values().sum::<u32>() < 2 {
            return;
        }
        if let Some([a, b]) = data.recipes.get(wants[i].id) {
            let need = |id: &str| {
                if a == b { 2 } else { u32::from(id == a || id == b) }
            };
            let ok = |id: &String| have.get(id).copied().unwrap_or(0) >= need(id);
            if ok(a) && ok(b) {
                remove(have, a);
                remove(have, b);
                picked.push(i);
                go(i + 1, wants, data, have, value + wants[i].weight, picked, best);
                picked.pop();
                add(have, a);
                add(have, b);
            }
        }
        go(i + 1, wants, data, have, value, picked, best);
    }
    let mut best = (0.0, Vec::new());
    go(0, wants, data, have, 0.0, &mut Vec::new(), &mut best);
    best
}

fn score_comp(index: usize, comp: &Comp, sel: &Selection, data: &GameData) -> Match {
    // Base: rendimiento en el meta. Va de unos +5 (4.16) a -5 (5.80).
    let mut score = (5.0 - comp.avg_place) * 6.0;
    let mut states: Vec<Vec<ItemState>> =
        comp.carries.iter().map(|c| vec![ItemState::Missing; c.items.len()]).collect();

    // 1. Objetos ya armados.
    let mut owned = sel.items.clone();
    let mut wants = Vec::new();
    for (ci, carry) in comp.carries.iter().enumerate() {
        let weight = CARRY_WEIGHT.get(ci).copied().unwrap_or(0.3);
        for (ii, id) in carry.items.iter().enumerate() {
            if owned.contains_key(id) {
                remove(&mut owned, id);
                states[ci][ii] = ItemState::Owned;
                score += 10.0 * weight;
            } else {
                wants.push(Want { id, at: (ci, ii), weight });
            }
        }
    }

    // 2. Objetos que salen de los componentes, sin gastar un componente dos veces.
    let mut have = sel.components.clone();
    let (_, picked) = best_craft(&wants, data, &mut have);
    for &i in &picked {
        let w = &wants[i];
        states[w.at.0][w.at.1] = ItemState::Craftable;
        score += 10.0 * w.weight;
        for c in &data.recipes[w.id] {
            remove(&mut have, c);
        }
    }

    // 3. Componentes sueltos que van hacia un objeto de la compo.
    for (i, w) in wants.iter().enumerate() {
        if picked.contains(&i) {
            continue;
        }
        let Some(recipe) = data.recipes.get(w.id) else {
            continue;
        };
        if let Some(c) = recipe.iter().find(|c| have.contains_key(*c)) {
            remove(&mut have, c);
            states[w.at.0][w.at.1] = ItemState::Half;
            score += 3.5 * w.weight;
        }
    }

    // 4. Campeones. Uno de costo 7 pesa como un carry: define el final de la partida.
    let unit_points = |u: &str| match comp.carries.iter().position(|c| c.unit == u) {
        Some(0) => 8.0,
        Some(_) => 6.0,
        None if data.champions.get(u).is_some_and(|c| c.cost == late::COST) => 8.0,
        None => 3.5,
    };
    score += comp.units.iter().filter(|u| sel.units.contains(*u)).map(|u| unit_points(u)).sum::<f32>();
    score += comp.late.iter().filter(|l| sel.units.contains(&l.unit)).map(|l| unit_points(&l.unit)).sum::<f32>();

    // 5. Emblemas: ayudan a la compo de ese rasgo aunque OP.GG no los liste como objeto.
    if let Some(main) = &comp.main_trait {
        let emblem = format!("{main} Emblem").to_lowercase();
        score += 8.0
            * owned.keys().filter(|id| data.items.get(*id).is_some_and(|i| i.key.to_lowercase() == emblem)).count()
                as f32;
    }

    // 6. Aumentos que nombran el rasgo principal o campeones de la compo.
    let mut augments = Vec::new();
    for a in data.augments.iter().filter(|a| sel.augments.contains(&a.key)) {
        let by_trait = comp.main_trait.as_ref().is_some_and(|t| a.traits.contains(t));
        let by_unit = a.units.iter().filter(|u| comp.units.contains(u)).map(|u| unit_points(u)).fold(0.0, f32::max);
        let points = if by_trait { 10.0 } else { by_unit };
        if points > 0.0 {
            score += points;
            augments.push(a.key.clone());
        }
    }

    // 7. Artefactos: suman lo que mejora el campeón de la compo que más los aprovecha.
    let mut uses = Vec::new();
    for item in sel.items.keys() {
        let Some((holder, points)) = data.artifacts.get(item).and_then(|a| artifacts::best_holder(a, comp)) else {
            continue;
        };
        score += points;
        uses.push(ArtifactUse {
            item: item.clone(),
            unit: holder.key().to_string(),
            place: holder.place,
            gain: holder.gain,
        });
    }

    Match { comp: index, score, items: states, augments, artifacts: uses }
}

/// Todas las compos, de mejor a peor para esta selección.
pub fn rank(data: &GameData, sel: &Selection) -> Vec<Match> {
    let mut out: Vec<Match> = data.comps.iter().enumerate().map(|(i, c)| score_comp(i, c, sel, data)).collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Sources;

    fn data() -> GameData {
        GameData::parse(&Sources::embedded()).unwrap()
    }

    fn components(list: &[&str]) -> Selection {
        let mut s = Selection::default();
        for c in list {
            add(&mut s.components, &format!("DA_Component_{c}"));
        }
        s
    }

    fn state(d: &GameData, m: &Match, item: &str) -> Option<ItemState> {
        let comp = &d.comps[m.comp];
        comp.carries
            .iter()
            .zip(&m.items)
            .flat_map(|(c, s)| c.items.iter().zip(s))
            .find(|(i, _)| i.as_str() == item)
            .map(|(_, s)| *s)
    }

    #[test]
    fn nothing_selected_keeps_the_meta_order() {
        let d = data();
        let r = rank(&d, &Selection::default());
        assert!(r.windows(2).all(|w| d.comps[w[0].comp].avg_place <= d.comps[w[1].comp].avg_place));
    }

    #[test]
    fn a_component_is_never_used_twice() {
        let d = data();
        // Una espada y unos guantes dan un solo Filo del Infinito.
        for m in rank(&d, &components(&["BFSword", "SparringGloves"])) {
            let n = m.items.iter().flatten().filter(|s| **s == ItemState::Craftable).count();
            assert!(n <= 1, "{}", d.comps[m.comp].key);
        }
    }

    #[test]
    fn doubled_recipes_need_two_copies() {
        let d = data();
        let one = rank(&d, &components(&["BFSword"]));
        let two = rank(&d, &components(&["BFSword", "BFSword"]));
        let find = |r: &[Match]| r.iter().find(|m| d.comps[m.comp].key == "Juggernaut Ashe").cloned().unwrap();
        assert_ne!(state(&d, &find(&one), "DA_Deathblade"), Some(ItemState::Craftable));
        assert_eq!(state(&d, &find(&two), "DA_Deathblade"), Some(ItemState::Craftable));
    }

    #[test]
    fn items_and_champions_lift_their_comp() {
        let d = data();
        let mut s = components(&["BFSword", "SparringGloves", "RecurveBow", "SparringGloves"]);
        s.units.insert("Jhin".into());
        let r = rank(&d, &s);
        assert_eq!(d.comps[r[0].comp].key, "Classical Jhin");
    }

    #[test]
    fn trait_augment_lifts_its_comps() {
        let d = data();
        let mut s = Selection::default();
        s.augments.insert("Pentakill Crown".into());
        assert!(d.augments.iter().any(|a| a.key == "Pentakill Crown"));
        let r = rank(&d, &s);
        assert_eq!(d.comps[r[0].comp].main_trait.as_deref(), Some("Pentakill"));
    }

    #[test]
    fn an_artifact_lifts_the_comps_of_its_best_holders() {
        let d = data();
        let mut s = Selection::default();
        add(&mut s.items, "DA_Artifact_TitanicHydra");
        let r = rank(&d, &s);
        // Kai'Sa es, de lejos, quien más mejora con la Hidra Titánica.
        assert!(d.comps[r[0].comp].key.contains("Kai'Sa"));
        assert_eq!(r[0].artifacts[0].unit, "Kai'Sa");
        // Una compo sin buenos portadores no gana nada.
        let plain = rank(&d, &Selection::default());
        let score = |r: &[Match]| {
            r.iter().find(|m| d.comps[m.comp].key == "Prodigy Malzahar").map(|m| (m.score, m.artifacts.len()))
        };
        assert_eq!(score(&r), score(&plain));
    }

    #[test]
    fn a_seven_cost_lifts_comps_that_end_with_it() {
        let d = data();
        let mut s = Selection::default();
        s.units.insert("Baron Nashor".into());
        assert_eq!(d.comps[rank(&d, &s)[0].comp].key, "Prodigy Malzahar");
    }

    #[test]
    fn ranking_is_fast_with_many_components() {
        let d = data();
        let all: Vec<&str> = [
            "BFSword",
            "RecurveBow",
            "NeedlesslyLargeRod",
            "TearOfTheGoddess",
            "ChainVest",
            "NegatronCloak",
            "GiantsBelt",
            "SparringGloves",
        ]
        .into_iter()
        .cycle()
        .take(16)
        .collect();
        let s = components(&all);
        let t = std::time::Instant::now();
        rank(&d, &s);
        assert!(t.elapsed().as_millis() < 500, "{:?}", t.elapsed());
    }
}
