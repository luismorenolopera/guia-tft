//! Íconos: se descargan en segundo plano, se guardan en disco y se suben a la GPU una vez.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use eframe::egui;

use crate::data::{cache_dir, get_bytes, icon_url};

const WORKERS: usize = 6;
const SIZE: u32 = 64;

pub struct Images {
    textures: HashMap<String, Option<egui::TextureHandle>>,
    jobs: Sender<(String, String)>,
    done: Receiver<(String, Option<egui::ColorImage>)>,
}

impl Images {
    pub fn new(ctx: &egui::Context) -> Self {
        let (jobs, job_rx) = channel::<(String, String)>();
        let (done_tx, done) = channel();
        let job_rx = Arc::new(Mutex::new(job_rx));
        for _ in 0..WORKERS {
            let (rx, tx, ctx) = (job_rx.clone(), done_tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                loop {
                    let job = rx.lock().unwrap().recv();
                    let Ok((version, icon)) = job else { return };
                    let image = load(&version, &icon);
                    if tx.send((icon, image)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
        }
        Self { textures: HashMap::new(), jobs, done }
    }

    /// Recibe los íconos que terminaron de cargar. Se llama una vez por cuadro.
    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok((icon, image)) = self.done.try_recv() {
            let texture = image.map(|i| ctx.load_texture(&icon, i, egui::TextureOptions::LINEAR));
            self.textures.insert(icon, texture);
        }
    }

    /// Olvida los íconos que fallaron, para volver a intentarlos.
    pub fn retry_failed(&mut self) {
        self.textures.retain(|_, t| t.is_some());
    }

    pub fn get(&mut self, version: &str, icon: &str) -> Option<egui::TextureId> {
        if let Some(t) = self.textures.get(icon) {
            return t.as_ref().map(|t| t.id());
        }
        self.textures.insert(icon.to_string(), None);
        let _ = self.jobs.send((version.to_string(), icon.to_string()));
        None
    }
}

fn load(version: &str, icon: &str) -> Option<egui::ColorImage> {
    let path = cache_dir().map(|d| d.join("img").join(icon));
    if let Some(p) = &path
        && let Ok(bytes) = std::fs::read(p)
        && let Some(image) = decode(&bytes)
    {
        return Some(image);
    }
    let bytes = get_bytes(&icon_url(version, icon)).ok()?;
    let image = decode(&bytes)?;
    if let Some(p) = path {
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(p, &bytes);
    }
    Some(image)
}

fn decode(bytes: &[u8]) -> Option<egui::ColorImage> {
    let image = image::load_from_memory(bytes).ok()?;
    let image = image.resize_exact(SIZE, SIZE, image::imageops::FilterType::Triangle).into_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([SIZE as usize; 2], &image))
}
