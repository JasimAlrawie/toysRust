//! The PowerToys plugin: opens the utilities that are on, and their settings.
use super::{Action, Item, matcher, plugins::extra};
use crate::app::tr;
use serde_json::Value;

struct Utility {
    /// Module key, as in the general settings.
    key: &'static str,
    name: (&'static str, &'static str),
    /// PowerToys' icon of the utility.
    icon: &'static str,
    default_on: bool,
    event: &'static str,
    /// Waits for the launcher to leave: the window in front is what gets cropped.
    delay: u64,
    admin: Option<&'static str>,
}

const fn utility(key: &'static str, en: &'static str, es: &'static str, icon: &'static str, default_on: bool, event: &'static str) -> Utility {
    Utility { key, name: (en, es), icon, default_on, event, delay: 0, admin: None }
}

const UTILITIES: &[Utility] = &[
    utility("ColorPicker", "Color Picker", "Selector de colores", "ColorPicker", true, "ShowColorPickerEvent-8c46be2a-3e05-4186-b56b-4ae986ef2525"),
    utility("FancyZones", "FancyZones Editor", "Editor de FancyZones", "FancyZones", true, "FancyZones-ToggleEditorEvent-1e174338-06a3-472b-874d-073b21c62f14"),
    Utility { admin: Some("Hosts-ShowHostsAdminEvent-60ff44e2-efd3-43bf-928a-f4d269f98bec"), ..utility("Hosts", "Hosts File Editor", "Editor del archivo hosts", "Hosts", false, "Hosts-ShowHostsEvent-5a0c0aae-5ff5-40f5-95c2-20e37ed671f0") },
    utility("Measure Tool", "Screen Ruler", "Regla de pantalla", "ScreenRuler", true, "MeasureToolEvent-3d46745f-09b3-4671-a577-236be7abd199"),
    utility("TextExtractor", "Text Extractor", "Extractor de texto", "TextExtractor", false, "PowerOCREvent-dc864e06-e1af-4ecc-9078-f98bee745e3a"),
    utility("Shortcut Guide", "Shortcut Guide", "Guía de métodos abreviados", "ShortcutGuide", true, "ShortcutGuide-TriggerEvent-d4275ad3-2531-4d19-9252-c0becbd9b496"),
    utility("RegistryPreview", "Registry Preview", "Vista previa del Registro", "RegistryPreview", false, "RegistryPreviewEvent-4C559468-F75A-4E7F-BC4F-9C9688316687"),
    Utility { delay: 500, ..utility("CropAndLock", "Crop And Lock (Thumbnail)", "Recortar y bloquear (miniatura)", "CropAndLock", false, "PowerToysCropAndLockThumbnailEvent-1637be50-da72-46b2-9220-b32b206b2434") },
    Utility { delay: 500, ..utility("CropAndLock", "Crop And Lock (Reparent)", "Recortar y bloquear (cambiar de ventana)", "CropAndLock", false, "PowerToysCropAndLockReparentEvent-6060860a-76a1-44e8-8d0e-6355785e9c36") },
    Utility { admin: Some("PowerToysEnvironmentVariables-EnvironmentVariablesAdminEvent-8c95d2ad-047c-49a2-9e8b-b4656326cfb2"), ..utility("EnvironmentVariables", "Environment Variables", "Variables de entorno", "EnvironmentVariables", false, "PowerToysEnvironmentVariables-ShowEnvironmentVariablesEvent-1021f616-e951-4d64-b231-a8f972159978") },
    utility("Workspaces", "Workspaces Editor", "Editor de Workspaces", "Workspaces", false, "Workspaces-LaunchEditorEvent-a55ff427-cf62-4994-a2cd-9f72139296bf"),
];

/// `general` is PowerToys' general `settings.json`, which says what is on.
pub fn query(search: &str, general: &Value) -> Vec<Item> {
    let mut out: Vec<Item> = UTILITIES
        .iter()
        .filter(|u| general["enabled"][u.key].as_bool().unwrap_or(u.default_on))
        .filter_map(|u| {
            let name = tr(u.name.0, u.name.1);
            let score = matcher::score(search, name);
            if score == 0 && !search.is_empty() {
                return None;
            }
            let mut item = Item::new(name, tr("PowerToys Utility", "Utilidad de PowerToys"), u.icon, score, Action::Signal(u.event, u.delay));
            if let Some(event) = u.admin {
                item.menu.push(extra('\u{E7EF}', tr("Run as administrator (Ctrl+Shift+Enter)", "Ejecutar como administrador (Ctrl+Mayús+Intro)"), (13, true, true), Action::Signal(event, 0)));
            }
            item.menu.push(extra('\u{E713}', tr("Open settings (Ctrl+Shift+S)", "Abrir la configuración (Ctrl+Mayús+S)"), (b'S' as u16, true, true), Action::Settings(u.key)));
            Some(item)
        })
        .collect::<Vec<Item>>();
    out.sort_by(|a, b| a.title.cmp(&b.title));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_what_is_on() {
        let on = query("", &serde_json::json!({"enabled": {"ColorPicker": false, "Hosts": true}}));
        assert!(!on.iter().any(|i| i.title == "Color Picker"));
        let hosts = on.iter().find(|i| i.title == "Hosts File Editor").unwrap();
        assert_eq!((hosts.menu.len(), &hosts.menu[1].action), (2, &Action::Settings("Hosts")));
        assert_eq!(query("fancy", &Value::Null)[0].title, "FancyZones Editor");
    }
}
