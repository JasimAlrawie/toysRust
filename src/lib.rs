//! ToysRust: PowerToys-compatible utilities hosted in one process.
pub mod color;
#[cfg(windows)]
pub mod locksmith;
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
pub mod rename;
#[cfg(windows)]
pub mod resize;
#[cfg(windows)]
pub mod sys;
