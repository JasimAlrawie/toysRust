//! ToysRust: PowerToys-compatible utilities hosted in one process.
pub mod color;
pub mod input;
pub mod glide;
pub mod logic;
pub mod settings;
pub mod win;
pub mod zone_store;
pub mod zones;

#[cfg(windows)]
pub mod app;
#[cfg(windows)]
pub mod comp;
#[cfg(windows)]
pub mod modules;
#[cfg(windows)]
pub mod paint;
#[cfg(windows)]
pub mod sys;
