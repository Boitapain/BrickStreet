//! Rust side of the BrickStreet desktop app.
//!
//! The web front-end (in `app/ui`) calls the functions marked `#[tauri::command]`
//! through `invoke("command_name")`. Business logic will live in the workspace
//! crates (`crates/*`); this crate only wires them to the window.

use serde::Serialize;

/// Facts shown in the "Santé de l'app" panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
    pub tauri_version: &'static str,
    pub os: &'static str,
    pub arch: &'static str,
    /// BrickStreet never sends telemetry (docs/PRD.md §1). Fixed to `false`.
    pub telemetry: bool,
}

impl AppInfo {
    pub fn current() -> Self {
        Self {
            name: "BrickStreet",
            version: env!("CARGO_PKG_VERSION"),
            tauri_version: tauri::VERSION,
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            telemetry: false,
        }
    }
}

/// Returns version, OS and architecture. Called from the front-end with `invoke("app_info")`.
#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo::current()
}

pub fn run() {
    tauri::Builder::default()
        // Plugins are registered now so the permissions and build are proven on every OS,
        // but nothing uses them yet. The webview gets no permission for them
        // (see capabilities/default.json): they will be driven from Rust.
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_shell::init())
        .invoke_handler(tauri::generate_handler![app_info])
        .run(tauri::generate_context!())
        .expect("error while running the BrickStreet app");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_info_reports_no_telemetry() {
        let info = AppInfo::current();
        assert!(!info.telemetry);
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
        assert!(!info.os.is_empty());
        assert!(!info.arch.is_empty());
    }

    #[test]
    fn app_info_serialises_in_camel_case() {
        let json = serde_json::to_value(AppInfo::current()).unwrap();
        assert_eq!(json["telemetry"], serde_json::Value::Bool(false));
        assert!(json.get("tauriVersion").is_some());
    }
}
