//! Íconos: en el escritorio se descargan en segundo plano y se guardan en disco; en la web vienen en un paquete.
//! Cada uno se sube a la GPU una sola vez.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use eframe::egui;

use crate::data::{cache_dir, get_bytes, icon_url};
use crate::theme::CARD;

const WORKERS: usize = 6;
const SIZE: u32 = 64;

pub struct Images {
    textures: HashMap<String, Option<egui::TextureHandle>>,
    jobs: Sender<(String, String)>,
    done: Receiver<(String, Option<egui::ColorImage>)>,
    /// Paquete de la web, con los íconos aún comprimidos. `None` en el escritorio.
    pack: Option<HashMap<String, Vec<u8>>>,
    /// Íconos del paquete que faltan por abrir en este cuadro.
    budget: usize,
    ctx: egui::Context,
}

/// Íconos del paquete que se abren por cuadro, para no trabar la primera vista.
const PER_FRAME: usize = 24;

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
        Self { textures: HashMap::new(), jobs, done, pack: None, budget: 0, ctx: ctx.clone() }
    }

    /// Íconos ya incluidos: no usa la red ni otros hilos.
    pub fn packed(ctx: &egui::Context, bytes: &[u8]) -> Result<Self, String> {
        let pack = unpack(bytes).ok_or("el paquete de íconos está dañado")?;
        let (jobs, _) = channel();
        let (_, done) = channel();
        Ok(Self { textures: HashMap::new(), jobs, done, pack: Some(pack), budget: PER_FRAME, ctx: ctx.clone() })
    }

    /// Recibe los íconos que terminaron de cargar. Se llama una vez por cuadro.
    pub fn poll(&mut self, ctx: &egui::Context) {
        self.budget = PER_FRAME;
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
        if let Some(pack) = &self.pack {
            if self.budget == 0 {
                self.ctx.request_repaint();
                return None;
            }
            let image = pack.get(icon).and_then(|bytes| decode(bytes));
            self.budget -= usize::from(image.is_some());
            let texture = image.map(|i| self.ctx.load_texture(icon, i, egui::TextureOptions::LINEAR));
            let id = texture.as_ref().map(|t| t.id());
            self.textures.insert(icon.to_string(), texture);
            return id;
        }
        self.textures.insert(icon.to_string(), None);
        let _ = self.jobs.send((version.to_string(), icon.to_string()));
        None
    }
}

/// Une los íconos en un archivo: largo del nombre (u16), nombre, largo de la imagen (u32) e imagen, uno tras otro.
pub fn pack(icons: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, bytes) in icons {
        out.extend((name.len() as u16).to_le_bytes());
        out.extend(name.as_bytes());
        out.extend((bytes.len() as u32).to_le_bytes());
        out.extend(bytes);
    }
    out
}

fn unpack(mut rest: &[u8]) -> Option<HashMap<String, Vec<u8>>> {
    let mut icons = HashMap::new();
    while !rest.is_empty() {
        let (n, tail) = rest.split_first_chunk::<2>()?;
        let (name, tail) = tail.split_at_checked(u16::from_le_bytes(*n) as usize)?;
        let (n, tail) = tail.split_first_chunk::<4>()?;
        let (bytes, tail) = tail.split_at_checked(u32::from_le_bytes(*n) as usize)?;
        icons.insert(String::from_utf8(name.to_vec()).ok()?, bytes.to_vec());
        rest = tail;
    }
    Some(icons)
}

/// Versión liviana de un ícono para la web. Los rasgos conservan su transparencia porque se tiñen; los demás van
/// sobre el fondo de las tarjetas, en JPEG, que pesa mucho menos.
pub fn shrink(version: &str, icon: &str) -> Option<Vec<u8>> {
    let image = load(version, icon)?;
    let [w, h] = image.resolution().map(|n| n as u32);
    let mut out = std::io::Cursor::new(Vec::new());
    if icon.starts_with("tft-trait/") {
        let rgba = image.pixels().iter().flat_map(|p| p.to_srgba_unmultiplied()).collect();
        image::RgbaImage::from_raw(w, h, rgba)?.write_to(&mut out, image::ImageFormat::Png).ok()?;
    } else {
        let over = |p: &egui::Color32| {
            let [r, g, b, _] = CARD.blend(*p).to_array();
            [r, g, b]
        };
        let rgb = image::RgbImage::from_raw(w, h, image.pixels().iter().flat_map(over).collect())?;
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 86).encode_image(&rgb).ok()?;
    }
    Some(out.into_inner())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_opens_as_it_was() {
        let icons = [("a/uno.png".to_string(), vec![1, 2, 3]), ("b/dos.png".to_string(), vec![])];
        let bytes = pack(&icons);
        assert_eq!(unpack(&bytes).unwrap(), HashMap::from(icons));
        assert!(unpack(&bytes[..bytes.len() - 5]).is_none());
        assert!(unpack(&[]).unwrap().is_empty());
    }
}
