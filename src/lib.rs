//! Guía TFT: elige compo según lo que te salió. La app de escritorio y la página web comparten todo este código.

pub mod app;
pub mod artifacts;
pub mod boards;
pub mod data;
pub mod images;
pub mod late;
pub mod score;
pub mod theme;
pub mod traits;

#[cfg(target_arch = "wasm32")]
mod web;
