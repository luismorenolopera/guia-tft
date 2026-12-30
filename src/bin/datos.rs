//! Prepara los archivos de la página web: `datos.json` (compos, objetos, tableros…) e `iconos.bin`.
//!
//!     cargo run --release --bin datos -- <carpeta> [--incluidos]
//!
//! Lee OP.GG y Data Dragon una vez, con pausas entre páginas. Si algo importante falla termina con error y no escribe
//! nada, para no publicar datos a medias. Con `--incluidos` usa la copia del repositorio y solo busca los íconos.

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = args.iter().find(|a| !a.starts_with("--")).ok_or("falta la carpeta de salida")?;
    let included = args.iter().any(|a| a == "--incluidos");
    escritorio::run(std::path::Path::new(dir), included)
}

#[cfg(not(target_arch = "wasm32"))]
mod escritorio {
    use std::collections::{BTreeMap, BTreeSet, HashMap};
    use std::path::Path;
    use std::time::Duration;

    use guia_tft::boards::{self, Board, Cell};
    use guia_tft::data::{GameData, Sources, get_text};
    use guia_tft::{artifacts, images, late};

    const OPGG: &str = "https://op.gg/tft/meta-trends";
    /// Pausa entre páginas de OP.GG.
    const PAUSE: Duration = Duration::from_millis(400);

    pub fn run(dir: &Path, included: bool) -> Result<(), String> {
        let mut sources = Sources::embedded();
        if !included {
            sources = Sources::download(&sources)?;
            let data = GameData::parse(&sources)?;
            update_pages(&mut sources, &data)?;
        }
        let sources = sources.trimmed()?;
        // La misma lectura que hará la página.
        let data = GameData::parse(&sources)?;
        let icons = icons(&data)?;
        let json = serde_json::to_string(&sources).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        for (name, bytes) in [("datos.json", json.as_bytes()), ("iconos.bin", &images::pack(&icons))] {
            std::fs::write(dir.join(name), bytes).map_err(|e| format!("{name}: {e}"))?;
            println!("{name}: {} KB", bytes.len() / 1024);
        }
        println!("Parche {}, {} compos, {}", data.patch, data.comps.len(), data.updated);
        Ok(())
    }

    fn page(url: &str) -> Result<String, String> {
        std::thread::sleep(PAUSE);
        get_text(url).or_else(|_| {
            std::thread::sleep(PAUSE * 10);
            get_text(url)
        })
    }

    /// Tableros, finales con costo 7 y portadores de artefactos del parche actual.
    fn update_pages(sources: &mut Sources, data: &GameData) -> Result<(), String> {
        let extras = &mut sources.extras;
        let mut old = boards::read(&extras.boards)?;
        if old.patch != data.patch {
            old.boards.clear();
        }
        let mut finals = late::read(&extras.late)?;
        let mut found: BTreeMap<String, Board> = BTreeMap::new();
        let mut entries = Vec::new();
        let mut tried = BTreeSet::new();
        let mut failed = 0;
        for comp in &data.comps {
            let slug = boards::slug(comp);
            if !tried.insert(slug.clone()) {
                continue;
            }
            match page(&format!("{OPGG}/comps/{slug}")).and_then(|html| boards::read_page(&html)) {
                Ok((order, seen)) => {
                    entries.extend(late::find(comp, &seen, &data.champions));
                    found.insert(slug, boards::place(&order, &seen));
                }
                Err(e) => {
                    eprintln!("tablero {slug}: {e}");
                    failed += 1;
                    if let Some(board) = old.boards.remove(&slug) {
                        found.insert(slug, board);
                    }
                }
            }
        }
        if failed * 4 > tried.len() {
            return Err(format!("fallaron {failed} de {} páginas de compos", tried.len()));
        }
        fill_gaps(&mut found, data);
        finals.patch = data.patch.clone();
        finals.boards = entries;

        let averages = page(&format!("{OPGG}/champion.md"))?;
        let mut holders = artifacts::read(&extras.artifacts)?;
        for (id, artifact) in &mut holders.artifacts {
            let text = page(&format!("{OPGG}/item/{id}.md"))?;
            artifact.holders = artifacts::parse(&averages, &text)?;
        }
        holders.patch = data.patch.clone();

        let boards = boards::Snapshot { patch: data.patch.clone(), boards: found };
        extras.boards = serde_json::to_string(&boards).map_err(|e| e.to_string())?;
        extras.late = serde_json::to_string(&finals).map_err(|e| e.to_string())?;
        extras.artifacts = serde_json::to_string(&holders).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Un campeón sin tableros en su compo va en su casilla habitual en las demás, y queda marcado como estimado.
    fn fill_gaps(found: &mut BTreeMap<String, Board>, data: &GameData) {
        let mut usual: HashMap<String, BTreeMap<Cell, u32>> = HashMap::new();
        for board in found.values() {
            for (id, cell) in &board.cells {
                *usual.entry(id.clone()).or_default().entry(*cell).or_default() += 1;
            }
        }
        for comp in &data.comps {
            let board = found.entry(boards::slug(comp)).or_default();
            for unit in &comp.units {
                let ids = &data.champions[unit].ids;
                if ids.iter().any(|id| board.cells.contains_key(id)) {
                    continue;
                }
                let Some((id, cells)) = ids.iter().find_map(|id| Some((id, usual.get(id)?))) else { continue };
                let free = cells.iter().filter(|(c, _)| !board.cells.values().any(|t| t == *c));
                if let Some((cell, _)) = free.max_by_key(|(_, n)| **n) {
                    board.cells.insert(id.clone(), *cell);
                    board.estimated.push(id.clone());
                }
            }
        }
    }

    fn icons(data: &GameData) -> Result<Vec<(String, Vec<u8>)>, String> {
        let mut names: BTreeSet<&str> = data.champions.values().map(|c| c.icon.as_str()).collect();
        names.extend(data.traits.values().map(|t| t.icon.as_str()));
        names.extend(data.augments.iter().filter_map(|a| a.icon.as_deref()));
        // Solo los objetos que se muestran.
        let shown = |id: &str, key: &str| {
            data.recipes.contains_key(id)
                || data.artifacts.contains_key(id)
                || data.components.iter().any(|c| c == id)
                || key.ends_with(" Emblem")
                || data.comps.iter().flat_map(|c| &c.carries).any(|k| k.items.iter().any(|i| i == id))
        };
        names.extend(data.items.iter().filter(|(id, i)| shown(id, &i.key)).map(|(_, i)| i.icon.as_str()));

        let names: Vec<&str> = names.into_iter().collect();
        let mut icons = Vec::new();
        std::thread::scope(|scope| {
            let jobs: Vec<_> = names
                .chunks(names.len().div_ceil(8))
                .map(|part| {
                    scope.spawn(|| {
                        let get = |n: &&str| Some((n.to_string(), images::shrink(&data.version, n)?));
                        part.iter().filter_map(get).collect::<Vec<_>>()
                    })
                })
                .collect();
            icons = jobs.into_iter().flat_map(|j| j.join().unwrap()).collect();
        });
        println!("{} de {} íconos", icons.len(), names.len());
        // Algún ícono suelto puede no existir en Data Dragon; la app muestra las primeras letras.
        if icons.len() * 10 < names.len() * 9 && std::env::var_os("SIN_ICONOS").is_none() {
            return Err("faltan demasiados íconos".into());
        }
        Ok(icons)
    }
}
