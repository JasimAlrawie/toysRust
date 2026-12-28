//! Mouse Without Borders: one mouse and keyboard for several PCs, talking to PowerToys' own.
pub mod wire;
pub mod machines;
pub mod clip;
pub mod net;
pub mod options;
pub mod engine;
pub mod service;

/// Where the resident process says how each machine is doing, for the settings window.
pub fn status_path(private: bool) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("toysrust-mwb-status{}.json", if private { "-private" } else { "" }))
}
