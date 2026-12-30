//! Datos del juego (Data Dragon) y de compos (OP.GG): lectura, filtrado por set y caché local.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::artifacts::{self, Artifact};
use crate::boards;
use crate::late::{self, Late};
use crate::traits;

/// Set que muestra la app. Todo lo que no sea de este set se descarta.
pub const SET: u32 = 19;

#[cfg(not(target_arch = "wasm32"))]
const FILES: [&str; 4] = ["tft-champion", "tft-trait", "tft-item", "tft-augments"];
#[cfg(not(target_arch = "wasm32"))]
const LANGS: [&str; 2] = ["en_US", "es_MX"];
const DDRAGON: &str = "https://ddragon.leagueoflegends.com";
#[cfg(not(target_arch = "wasm32"))]
const OPGG: &str = "https://op.gg/tft/meta-trends";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RawImage {
    full: String,
    icon: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RawEntry {
    id: String,
    name: String,
    image: RawImage,
    #[serde(default)]
    cost: u32,
    #[serde(default)]
    description: String,
}

#[derive(Serialize, Deserialize)]
struct RawFile {
    data: BTreeMap<String, RawEntry>,
}

#[derive(Debug, Clone)]
pub struct Champion {
    /// Nombre en inglés: es la clave que usa OP.GG.
    pub key: String,
    /// Ids de Data Dragon. Akali tiene dos.
    pub ids: Vec<String>,
    pub name: String,
    pub cost: u32,
    pub icon: String,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub key: String,
    pub name: String,
    pub icon: String,
}

#[derive(Debug, Clone)]
pub struct Augment {
    pub key: String,
    pub name: String,
    pub description: String,
    pub tier: String,
    pub rarity: String,
    pub icon: Option<String>,
    /// Rasgos (en inglés) que nombra el aumento.
    pub traits: Vec<String>,
    /// Campeones (en inglés) que nombra el aumento.
    pub units: Vec<String>,
}

/// Cómo se juega la compo, según el costo de su carry principal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Style {
    RerollLow,
    Reroll3,
    Fast8,
    Fast9,
}

impl Style {
    pub const ALL: [Style; 4] = [Style::RerollLow, Style::Reroll3, Style::Fast8, Style::Fast9];

    fn from_cost(cost: u32) -> Self {
        match cost {
            0..=2 => Style::RerollLow,
            3 => Style::Reroll3,
            4 => Style::Fast8,
            _ => Style::Fast9,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Style::RerollLow => "Reroll 1/2",
            Style::Reroll3 => "Reroll 3",
            Style::Fast8 => "Fast 8",
            Style::Fast9 => "Fast 9",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Style::RerollLow => "Carry de costo 1 o 2: te quedas en nivel bajo y buscas las 3 estrellas",
            Style::Reroll3 => "Carry de costo 3: buscas las 3 estrellas en nivel 7",
            Style::Fast8 => "Carry de costo 4: subes rápido a nivel 8",
            Style::Fast9 => "Carry de costo 5: subes rápido a nivel 9",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Carry {
    pub unit: String,
    pub items: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Comp {
    pub key: String,
    pub name: String,
    pub main_trait: Option<String>,
    pub tier: String,
    pub avg_place: f32,
    pub top4: String,
    pub win: String,
    pub games: String,
    pub units: Vec<String>,
    pub carries: Vec<Carry>,
    pub style: Style,
    pub traits: Vec<traits::Active>,
    /// Código para pegar en el planificador de equipos del juego.
    pub team_code: String,
    /// Versiones finales con campeones de costo 7.
    pub late: Vec<Late>,
}

pub struct GameData {
    pub version: String,
    pub patch: String,
    pub updated: String,
    pub champions: BTreeMap<String, Champion>,
    /// Rasgos del set, por id de Data Dragon.
    pub traits: BTreeMap<String, traits::Trait>,
    pub items: BTreeMap<String, Item>,
    /// Por id de objeto. `artifacts_patch` es el parche de estos datos.
    pub artifacts: BTreeMap<String, Artifact>,
    pub artifacts_patch: String,
    /// Parche y condiciones de desbloqueo de los campeones de costo 7.
    pub late_patch: String,
    pub unlock: BTreeMap<String, Vec<String>>,
    pub recipes: HashMap<String, [String; 2]>,
    pub components: Vec<String>,
    pub augments: Vec<Augment>,
    pub comps: Vec<Comp>,
}

/// Texto de los archivos de origen, antes de interpretarlos.
#[derive(Clone, Serialize, Deserialize)]
pub struct Sources {
    pub version: String,
    /// Clave: "en_US/tft-champion", etc.
    pub ddragon: HashMap<String, String>,
    pub comps: String,
    pub augments: String,
    pub extras: Extras,
}

/// Datos que se sacan de las páginas de OP.GG con `src/bin/datos.rs`, en JSON.
#[derive(Clone, Serialize, Deserialize)]
pub struct Extras {
    pub artifacts: String,
    pub boards: String,
    pub late: String,
}

#[cfg(not(target_arch = "wasm32"))]
impl Extras {
    pub fn embedded() -> Self {
        Self {
            artifacts: include_str!("../assets/artifacts.json").into(),
            boards: include_str!("../assets/boards.json").into(),
            late: include_str!("../assets/late.json").into(),
        }
    }
}

impl Sources {
    /// Copia de los datos del juego solo con lo que usa la app, para que la web pese menos.
    pub fn trimmed(&self) -> Result<Self, String> {
        let old_tag = (SET - 1).to_string();
        let mut out = self.clone();
        for (key, text) in &mut out.ddragon {
            let mut file: RawFile = serde_json::from_str(text).map_err(|e| format!("{key}: {e}"))?;
            file.data.retain(|_, e| !e.id.contains(&old_tag));
            if key.ends_with("tft-champion") || key.ends_with("tft-trait") {
                file.data.retain(|_, e| e.id.contains(&SET.to_string()));
            }
            *text = serde_json::to_string(&file).map_err(|e| format!("{key}: {e}"))?;
        }
        Ok(out)
    }
}

#[cfg(not(target_arch = "wasm32"))]
macro_rules! embedded {
    ($($lang:literal / $file:literal),* $(,)?) => {
        HashMap::from([$((
            concat!($lang, "/", $file).to_string(),
            include_str!(concat!("../assets/ddragon/", $lang, "/", $file, ".json")).to_string(),
        )),*])
    };
}

/// La web recibe los datos ya preparados: ni los incluye ni los descarga.
#[cfg(not(target_arch = "wasm32"))]
impl Sources {
    /// Copia incluida en el ejecutable, para que abra al instante y sin conexión.
    pub fn embedded() -> Self {
        Self {
            version: "16.24.1".into(),
            ddragon: embedded!(
                "en_US" / "tft-champion",
                "en_US" / "tft-trait",
                "en_US" / "tft-item",
                "en_US" / "tft-augments",
                "es_MX" / "tft-champion",
                "es_MX" / "tft-trait",
                "es_MX" / "tft-item",
                "es_MX" / "tft-augments",
            ),
            comps: include_str!("../assets/opgg/comps.md").into(),
            augments: include_str!("../assets/opgg/augments.md").into(),
            extras: Extras::embedded(),
        }
    }

    fn read_cache() -> Option<Self> {
        let dir = cache_dir()?;
        let read = |p: &str| std::fs::read_to_string(dir.join(p)).ok();
        let version = read("version.txt")?;
        let mut ddragon = HashMap::new();
        for lang in LANGS {
            for file in FILES {
                ddragon.insert(format!("{lang}/{file}"), read(&format!("{version}/{lang}/{file}.json"))?);
            }
        }
        Some(Self {
            version,
            ddragon,
            comps: read("comps.md")?,
            augments: read("augments.md")?,
            extras: Extras::embedded(),
        })
    }

    fn write_cache(&self) -> std::io::Result<()> {
        let Some(dir) = cache_dir() else {
            return Ok(());
        };
        for (key, text) in &self.ddragon {
            let path = dir.join(&self.version).join(format!("{key}.json"));
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(path, text)?;
        }
        std::fs::write(dir.join("comps.md"), &self.comps)?;
        std::fs::write(dir.join("augments.md"), &self.augments)?;
        // Al final: así una escritura a medias no deja una versión incompleta como válida.
        std::fs::write(dir.join("version.txt"), &self.version)
    }

    /// Descarga lo último. Solo vuelve a bajar los datos del juego si cambió la versión.
    pub fn download(current: &Sources) -> Result<Self, String> {
        let versions: Vec<String> = serde_json::from_str(&get_text(&format!("{DDRAGON}/api/versions.json"))?)
            .map_err(|e| format!("lista de versiones ilegible: {e}"))?;
        let version = versions.first().ok_or("lista de versiones vacía")?.clone();
        let ddragon = if version == current.version {
            current.ddragon.clone()
        } else {
            let mut files = HashMap::new();
            for lang in LANGS {
                for file in FILES {
                    let url = format!("{DDRAGON}/cdn/{version}/data/{lang}/{file}.json");
                    files.insert(format!("{lang}/{file}"), get_text(&url)?);
                }
            }
            files
        };
        Ok(Self {
            version,
            ddragon,
            comps: get_text(&format!("{OPGG}/comps.md"))?,
            augments: get_text(&format!("{OPGG}/augments.md"))?,
            extras: current.extras.clone(),
        })
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn cache_dir() -> Option<PathBuf> {
    dirs::cache_dir().map(|d| d.join("guia-tft"))
}

pub fn icon_url(version: &str, icon: &str) -> String {
    format!("{DDRAGON}/cdn/{version}/img/{icon}")
}

#[cfg(not(target_arch = "wasm32"))]
fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(20)))
        .user_agent(concat!("guia-tft/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn get_text(url: &str) -> Result<String, String> {
    agent().get(url).call().and_then(|mut r| r.body_mut().read_to_string()).map_err(|e| format!("{url}: {e}"))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn get_bytes(url: &str) -> Result<Vec<u8>, String> {
    agent().get(url).call().and_then(|mut r| r.body_mut().read_to_vec()).map_err(|e| format!("{url}: {e}"))
}

#[cfg(target_arch = "wasm32")]
pub fn cache_dir() -> Option<PathBuf> {
    None
}

#[cfg(target_arch = "wasm32")]
pub fn get_text(_: &str) -> Result<String, String> {
    Err("la web no usa la red".into())
}

#[cfg(target_arch = "wasm32")]
pub fn get_bytes(_: &str) -> Result<Vec<u8>, String> {
    Err("la web no usa la red".into())
}

/// Datos con los que arranca la app: la caché si sirve; si no, la copia incluida.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_initial() -> (Sources, GameData) {
    if let Some(src) = Sources::read_cache()
        && let Ok(data) = GameData::parse(&src)
    {
        return (src, data);
    }
    let src = Sources::embedded();
    let data = GameData::parse(&src).expect("los datos incluidos deben ser válidos");
    (src, data)
}

#[cfg(target_arch = "wasm32")]
pub fn refresh(_: &Sources) -> Result<(Sources, GameData), String> {
    Err("la web no usa la red".into())
}

/// Descarga, valida y guarda. Si algo falla, se conservan los datos anteriores.
#[cfg(not(target_arch = "wasm32"))]
pub fn refresh(current: &Sources) -> Result<(Sources, GameData), String> {
    let src = Sources::download(current)?;
    let data = GameData::parse(&src)?;
    if let Err(e) = src.write_cache() {
        eprintln!("no se pudo guardar la caché: {e}");
    }
    Ok((src, data))
}

/// Minúsculas, sin tildes ni signos. Sirve para buscar y para cruzar nombres.
pub fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter_map(|c| match c {
            'á' | 'à' | 'ä' => Some('a'),
            'é' | 'è' | 'ë' => Some('e'),
            'í' | 'ï' => Some('i'),
            'ó' | 'ö' => Some('o'),
            'ú' | 'ü' => Some('u'),
            'ñ' => Some('n'),
            c if c.is_alphanumeric() || c == ' ' || c == '+' => Some(c),
            _ => None,
        })
        .collect()
}

/// Quita etiquetas como `<rules>` o `<img ...>` y une las líneas.
fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' if in_tag => in_tag = false,
            _ if in_tag => {}
            c => out.push(c),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// ¿Aparece `name` como palabra completa? Acepta el plural inglés ("Qiyanas").
fn mentions(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(i, _)| {
        let before = text[..i].chars().next_back();
        let rest = &text[i + name.len()..];
        let rest = rest.strip_prefix('s').unwrap_or(rest);
        !before.is_some_and(char::is_alphanumeric) && !rest.chars().next().is_some_and(char::is_alphanumeric)
    })
}

/// Celdas de las filas de datos de las tablas Markdown (sin encabezados ni separadores).
pub fn table_rows(md: &str) -> impl Iterator<Item = Vec<&str>> {
    md.lines()
        .filter_map(|l| l.trim().strip_prefix('|')?.strip_suffix('|'))
        .map(|l| l.split('|').map(str::trim).collect::<Vec<_>>())
        .filter(|c| !c[0].starts_with("---"))
}

fn header_value<'a>(md: &'a str, label: &str) -> Option<&'a str> {
    md.lines().find_map(|l| l.strip_prefix("- ")?.strip_prefix(label)?.strip_prefix(": "))
}

/// Código del planificador del juego: "02", diez casillas de 3 dígitos hexadecimales y el set.
fn team_code(units: &[String], main_trait: Option<&str>, codes: &HashMap<String, u32>) -> String {
    const SLOTS: usize = 10;
    let mut slots: Vec<u32> = units
        .iter()
        .filter_map(|u| {
            // Hay dos Akali con el mismo nombre; la de K/DA solo va en compos K/DA.
            let key = if u == "Akali" && main_trait == Some("K/DA") { "Akali (K/DA)" } else { u };
            codes.get(key).copied()
        })
        .take(SLOTS)
        .collect();
    slots.resize(SLOTS, 0);
    let body: String = slots.iter().map(|c| format!("{c:03x}")).collect();
    format!("02{body}TFTSet{SET}")
}

fn split_list(s: &str) -> impl Iterator<Item = &str> {
    s.split(", ")
        .flat_map(|p| p.split(" and "))
        .map(|p| p.strip_prefix("and ").unwrap_or(p).trim())
        .filter(|p| !p.is_empty())
}

impl Comp {
    /// ¿La compo, o su versión final, usa un campeón de costo 7?
    pub fn has_seven(&self, champions: &BTreeMap<String, Champion>) -> bool {
        !self.late.is_empty() || self.units.iter().any(|u| champions.get(u).is_some_and(|c| c.cost == late::COST))
    }
}

impl GameData {
    pub fn parse(src: &Sources) -> Result<Self, String> {
        let load = |lang: &str, file: &str| -> Result<BTreeMap<String, RawEntry>, String> {
            let key = format!("{lang}/{file}");
            let text = src.ddragon.get(&key).ok_or_else(|| format!("falta {key}"))?;
            serde_json::from_str::<RawFile>(text).map(|f| f.data).map_err(|e| format!("{key}: {e}"))
        };
        let set_tag = SET.to_string();
        let old_tag = (SET - 1).to_string();
        let translate = |es: &BTreeMap<String, RawEntry>, e: &RawEntry| {
            es.get(&e.id).map_or_else(|| e.name.clone(), |x| x.name.clone())
        };

        // Campeones: solo los del set.
        let es = load("es_MX", "tft-champion")?;
        let mut champions: BTreeMap<String, Champion> = BTreeMap::new();
        for c in load("en_US", "tft-champion")?.into_values().filter(|c| c.id.contains(&set_tag)) {
            let icon = format!("tft-champion/{}", c.image.icon.as_ref().unwrap_or(&c.image.full));
            let entry = champions.entry(c.name.clone()).or_insert_with(|| Champion {
                key: c.name.clone(),
                ids: Vec::new(),
                name: translate(&es, &c),
                cost: c.cost,
                icon,
            });
            entry.ids.push(c.id);
        }
        if champions.len() < 40 {
            return Err(format!("Data Dragon no trae el set {SET}"));
        }

        // Rasgos: nombre en inglés -> nombre en español, y su ficha por id.
        let es = load("es_MX", "tft-trait")?;
        let raw_traits: Vec<RawEntry> =
            load("en_US", "tft-trait")?.into_values().filter(|t| t.id.contains(&set_tag)).collect();
        let traits: BTreeMap<String, String> = raw_traits.iter().map(|t| (t.name.clone(), translate(&es, t))).collect();
        let trait_keys: BTreeMap<String, String> = raw_traits.iter().map(|t| (t.id.clone(), t.name.clone())).collect();
        let trait_info: BTreeMap<String, traits::Trait> = raw_traits
            .iter()
            .map(|t| {
                (t.id.clone(), traits::Trait { name: translate(&es, t), icon: format!("tft-trait/{}", t.image.full) })
            })
            .collect();
        let trait_table = traits::table()?;

        // Objetos.
        let es = load("es_MX", "tft-item")?;
        let raw_items = load("en_US", "tft-item")?;
        let by_name: HashMap<String, String> = raw_items.values().map(|i| (normalize(&i.name), i.id.clone())).collect();
        let recipes: HashMap<String, [String; 2]> =
            serde_json::from_str(include_str!("../assets/recipes.json")).map_err(|e| format!("recetas: {e}"))?;
        let items: BTreeMap<String, Item> = raw_items
            .into_values()
            .filter(|i| !i.id.contains(&old_tag))
            .map(|i| {
                let item =
                    Item { key: i.name.clone(), name: translate(&es, &i), icon: format!("tft-item/{}", i.image.full) };
                (i.id, item)
            })
            .collect();
        let components: Vec<String> = [
            "BFSword",
            "RecurveBow",
            "NeedlesslyLargeRod",
            "TearOfTheGoddess",
            "ChainVest",
            "NegatronCloak",
            "GiantsBelt",
            "SparringGloves",
            "Spatula",
            "FryingPan",
        ]
        .iter()
        .map(|c| format!("DA_Component_{c}"))
        .filter(|c| items.contains_key(c))
        .collect();

        let snapshot = artifacts::read(&src.extras.artifacts)?;
        let artifacts = snapshot.artifacts.into_iter().filter(|(id, _)| items.contains_key(id)).collect();

        let late = late::read(&src.extras.late)?;

        // Compos.
        let codes: HashMap<String, u32> = serde_json::from_str(include_str!("../assets/planner_codes.json"))
            .map_err(|e| format!("códigos del planificador: {e}"))?;
        let title = src.comps.lines().next().unwrap_or_default();
        if !title.contains(&format!("Set {SET}")) {
            return Err(format!("OP.GG ya no publica el set {SET}: «{title}»"));
        }
        let mut comps = Vec::new();
        for c in table_rows(&src.comps) {
            if c.len() < 10 || c[0].parse::<u32>().is_err() {
                continue;
            }
            let Ok(avg_place) = c[3].parse::<f32>() else {
                continue;
            };
            // El rasgo más largo que encaje: "True Damage" antes que otro más corto.
            let main = traits.iter().filter(|(en, _)| c[1].starts_with(en.as_str())).max_by_key(|(en, _)| en.len());
            let mut name = match main {
                Some((en, es)) => c[1].replacen(en.as_str(), es, 1),
                None => c[1].to_string(),
            };
            for ch in champions.values().filter(|ch| ch.key != ch.name) {
                name = name.replace(&ch.key, &ch.name);
            }
            let mut units: Vec<String> = Vec::new();
            for u in c[8].split(", ") {
                if champions.contains_key(u) && !units.iter().any(|x| x == u) {
                    units.push(u.to_string());
                }
            }
            let carries: Vec<Carry> = c[9]
                .split("; ")
                .filter_map(|p| {
                    let (unit, list) = p.split_once(": ")?;
                    let items = split_list(list).filter_map(|n| by_name.get(&normalize(n)).cloned()).collect();
                    Some(Carry { unit: unit.to_string(), items })
                })
                .collect();
            let main_trait = main.map(|(en, _)| en.clone());
            let carry_cost = carries.first().and_then(|k| champions.get(&k.unit)).map_or(4, |ch| ch.cost);
            let style = Style::from_cost(carry_cost);
            let mut comp = Comp {
                style,
                traits: Vec::new(),
                team_code: team_code(&units, main_trait.as_deref(), &codes),
                late: Vec::new(),
                key: c[1].to_string(),
                name,
                main_trait,
                tier: c[2].to_string(),
                avg_place,
                top4: c[4].to_string(),
                win: c[5].to_string(),
                games: c[7].to_string(),
                units,
                carries,
            };
            comp.traits = traits::active(&trait_table, &trait_keys, &champions, &items, &comp);
            let slug = boards::slug(&comp);
            let entries = late.boards.iter().filter(|e| e.comp == slug);
            comp.late = entries
                .filter_map(|e| e.apply(&comp.units, |units| team_code(units, comp.main_trait.as_deref(), &codes)))
                .collect();
            comps.push(comp);
        }
        if comps.len() < 5 {
            return Err("OP.GG cambió el formato de las compos".into());
        }

        // Aumentos: los que OP.GG clasifica, y luego los propios del set que no clasifica
        // (por ejemplo las coronas y diademas de rasgo).
        let es = load("es_MX", "tft-augments")?;
        let raw: HashMap<String, RawEntry> = load("en_US", "tft-augments")?
            .into_values()
            .filter(|a| !a.id.contains(&old_tag))
            .map(|a| (normalize(&a.name), a))
            .collect();
        let build = |key: &str, tier: &str, rarity: &str, info: Option<&RawEntry>| {
            let text = format!("{key} . {}", info.map(|a| strip_tags(&a.description)).unwrap_or_default());
            Augment {
                key: key.to_string(),
                name: info.map_or_else(|| key.to_string(), |a| translate(&es, a)),
                description: info.and_then(|a| es.get(&a.id)).map(|a| strip_tags(&a.description)).unwrap_or_default(),
                tier: tier.to_string(),
                rarity: rarity.to_string(),
                icon: info.map(|a| format!("tft-augment/{}", a.image.full)),
                traits: traits.keys().filter(|t| mentions(&text, t)).cloned().collect(),
                units: champions.keys().filter(|u| mentions(&text, u)).cloned().collect(),
            }
        };
        let mut augments = Vec::new();
        let mut rated = std::collections::HashSet::new();
        let mut tier = "";
        for line in src.augments.lines() {
            if let Some(t) = line.strip_prefix("## ").and_then(|l| l.strip_suffix(" tier")) {
                tier = t;
            }
            for c in table_rows(line) {
                if c.len() < 2 || c[0] == "Augment" || tier.is_empty() {
                    continue;
                }
                let key = normalize(c[0]);
                augments.push(build(c[0], tier, c[1], raw.get(&key)));
                rated.insert(key);
            }
        }
        let mut unrated: Vec<_> =
            raw.iter().filter(|(k, a)| a.id.contains(&set_tag) && !rated.contains(*k)).map(|(_, a)| a).collect();
        unrated.sort_by(|a, b| a.name.cmp(&b.name));
        augments.extend(unrated.into_iter().map(|a| build(&a.name, "–", "", Some(a))));

        Ok(Self {
            version: src.version.clone(),
            patch: header_value(&src.comps, "Patch").unwrap_or("?").to_string(),
            updated: header_value(&src.comps, "Updated").unwrap_or("?").to_string(),
            champions,
            traits: trait_info,
            items,
            artifacts,
            artifacts_patch: snapshot.patch,
            late_patch: late.patch,
            unlock: late.unlock,
            recipes,
            components,
            augments,
            comps,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_embedded_set() {
        let d = GameData::parse(&Sources::embedded()).unwrap();
        assert_eq!(d.patch, "19.2b");
        assert_eq!(d.comps.len(), 41);
        assert_eq!(d.components.len(), 10);
        assert_eq!(d.recipes.len(), 39);
        assert!(d.augments.len() > 200);
        assert!(d.champions.contains_key("Ahri"));
    }

    #[test]
    fn every_comp_resolves_units_and_items() {
        let d = GameData::parse(&Sources::embedded()).unwrap();
        for c in &d.comps {
            assert!(c.units.len() >= 6, "{}: {:?}", c.key, c.units);
            assert!(!c.carries.is_empty(), "{}", c.key);
            for k in &c.carries {
                assert!(d.champions.contains_key(&k.unit), "{}: {}", c.key, k.unit);
                assert_eq!(k.items.len(), 3, "{}: {:?}", c.key, k);
                assert!(k.items.iter().all(|i| d.items.contains_key(i)), "{}: {:?}", c.key, k);
            }
        }
    }

    #[test]
    fn nothing_from_the_previous_set() {
        let d = GameData::parse(&Sources::embedded()).unwrap();
        assert!(d.items.keys().all(|k| !k.contains("18")));
        assert!(d.augments.iter().all(|a| !a.icon.as_deref().unwrap_or("").contains("18")));
    }

    #[test]
    fn another_set_is_rejected() {
        let mut s = Sources::embedded();
        s.comps = s.comps.replace("Set 19", "Set 20");
        assert!(GameData::parse(&s).is_err());
    }

    fn comp<'a>(d: &'a GameData, key: &str) -> &'a Comp {
        d.comps.iter().find(|c| c.key == key).unwrap()
    }

    /// Casillas ocupadas, ordenadas: el orden no cambia el equipo.
    fn slots(code: &str) -> Vec<&str> {
        let mut v: Vec<&str> = (0..10).map(|i| &code[2 + i * 3..5 + i * 3]).filter(|s| *s != "000").collect();
        v.sort_unstable();
        v
    }

    #[test]
    fn team_codes_match_the_published_ones() {
        // Códigos que publica OP.GG para estas compos.
        let d = GameData::parse(&Sources::embedded()).unwrap();
        for (key, code) in [
            ("Pentakill Mordekaiser", "0244740b43943f41940144b41d422000TFTSet19"),
            ("Juggernaut Ashe", "024304443f23f041642e44243f000000TFTSet19"),
            ("Illbeats Draven/Kai'Sa", "024474053fa40a3f642d437000000000TFTSet19"),
            ("Classical Jhin", "0244a41540041140843241943a42a000TFTSet19"),
        ] {
            let ours = &comp(&d, key).team_code;
            assert_eq!(ours.len(), code.len());
            assert_eq!(slots(ours), slots(code), "{key}");
        }
    }

    #[test]
    fn every_unit_is_in_the_team_code() {
        let d = GameData::parse(&Sources::embedded()).unwrap();
        for c in &d.comps {
            assert_eq!(slots(&c.team_code).len(), c.units.len().min(10), "{}", c.key);
        }
        assert!(comp(&d, "K/DA Ahri").team_code.contains("3ec"));
        assert!(comp(&d, "True Damage Yasuo").team_code.contains("3ea"));
    }

    #[test]
    fn styles_follow_the_main_carry() {
        let d = GameData::parse(&Sources::embedded()).unwrap();
        assert_eq!(comp(&d, "Juggernaut Ashe").style, Style::RerollLow);
        assert_eq!(comp(&d, "Illbeats Draven/Kai'Sa").style, Style::Reroll3);
        assert_eq!(comp(&d, "Classical Jhin").style, Style::Fast8);
        assert_eq!(comp(&d, "Pentakill Mordekaiser").style, Style::Fast9);
    }

    #[test]
    fn whole_words_only() {
        assert!(mentions("and 2 Qiyanas.", "Qiyana"));
        assert!(mentions("Gain a Vi.", "Vi"));
        assert!(!mentions("Gain a Viego.", "Vi"));
    }
}
