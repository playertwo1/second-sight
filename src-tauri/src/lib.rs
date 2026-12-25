//! Shell Tauri v2 do Second Sight (`S03` / `PR-02b`).
//!
//! Integra:
//! - `tauri-plugin-single-instance` (foca ou recria a janela `main`);
//! - `System Tray` nativo com corte fail-closed para `SAFE_OFF` em falha de indicador (`AC06`);
//! - Mitigação obrigatória WebView2 (`baseline-f0.md` §3): fechar a janela destrói o WebView2
//!   mantendo apenas o host Rust na bandeja;
//! - Comandos IPC finos roteados exclusivamente pelo `ConsentManager`.

pub mod app_state;
pub mod ipc;
pub mod tray;

use tauri::{Manager, RunEvent, WindowEvent};

use crate::app_state::AppState;

/// Inicializa o aplicativo Tauri com single-instance, bandeja nativa e IPC de sessão.
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::open_or_recreate_main_window(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::new())
        .setup(|app| {
            let handle = app.handle().clone();
            let state = app.state::<AppState>();

            if tray::build_tray(&handle).is_err() {
                let _ = state.mark_indicator_failed();
            } else {
                state.mark_indicator_healthy();
            }

            let handle_for_listener = handle.clone();
            state.start_session_listener(move |_snapshot| {
                if handle_for_listener.state::<AppState>().is_quitting() {
                    return;
                }
                let _ = tray::refresh_tray(&handle_for_listener);
            });

            let handle_for_watchdog = handle.clone();
            state.start_watchdog(move |_snapshot| {
                if handle_for_watchdog.state::<AppState>().is_quitting() {
                    return;
                }
                let _ = tray::refresh_tray(&handle_for_watchdog);
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    let state = window.state::<AppState>();
                    if !state.is_quitting() {
                        // Mitigação WebView2 (baseline-f0.md §3): destrói a janela para liberar RAM,
                        // mantendo o host Rust ativo no System Tray.
                        api.prevent_close();
                        let _ = window.destroy();
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            ipc::session::session_get_state,
            ipc::session::session_request,
            ipc::session::session_confirm,
            ipc::session::session_pause,
            ipc::session::session_resume,
            ipc::session::session_stop,
            ipc::session::session_reset_safe_off,
            ipc::session::session_list_known_safe_apps,
            ipc::session::tray_get_status,
            ipc::activity::activity_get_dashboard_summary,
            ipc::activity::activity_list_intervals,
            ipc::activity::activity_load_fixture_demo,
            ipc::privacy_health::privacy_get_overview,
            ipc::privacy_health::privacy_set_retention,
            ipc::privacy_health::privacy_delete_data,
            ipc::privacy_health::privacy_backup_local,
            ipc::privacy_health::privacy_restore_local,
            ipc::privacy_health::health_doctor,
            ipc::privacy_health::settings_get,
            ipc::privacy_health::settings_update,
            ipc::insights::opportunities_list,
            ipc::insights::opportunity_review,
            ipc::insights::trials_record,
            ipc::insights::trials_summary,
            ipc::insights::shortcuts_search,
            ipc::insights::shortcuts_mark_learned,
            ipc::insights::plans_list,
            ipc::insights::plans_draft,
            ipc::insights::plans_discard,
            ipc::insights::reports_get_weekly_kpis,
            ipc::insights::export_preview,
            ipc::insights::export_confirm,
        ])
        .build(tauri::generate_context!())
        .expect("falha ao construir o Second Sight");

    app.run(|app_handle, event| {
        if let RunEvent::ExitRequested { api, .. } = event {
            let state = app_handle.state::<AppState>();
            if !state.is_quitting() {
                api.prevent_exit();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    const FORBIDDEN_SHELL_PATTERNS: [&str; 7] = [
        "SetWindowsHookEx",
        "GetAsyncKeyState",
        "GetWindowText",
        "OpenClipboard",
        "GetClipboardData",
        "SendInput",
        "Command::new",
    ];

    fn strip_test_module(content: &str) -> &str {
        for marker in ["#[cfg(test)]\r\nmod tests", "#[cfg(test)]\nmod tests"] {
            if let Some((prefix, _)) = content.split_once(marker) {
                return prefix;
            }
        }
        content
    }

    fn scan_dir(dir: &Path, checked: &mut usize) {
        for entry in fs::read_dir(dir).expect("read src dir") {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                scan_dir(&path, checked);
            } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                *checked += 1;
                let content = fs::read_to_string(&path).expect("read rs file");
                let code_part = strip_test_module(&content);
                for pattern in FORBIDDEN_SHELL_PATTERNS {
                    assert!(
                        !code_part.contains(pattern),
                        "API ou comando proibido `{pattern}` encontrado em {}",
                        path.display()
                    );
                }
            }
        }
    }

    #[test]
    fn shell_crate_contains_no_forbidden_apis_or_commands() {
        let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut checked = 0usize;
        scan_dir(&src_dir, &mut checked);
        assert!(
            checked >= 5,
            "esperava escanear pelo menos 5 arquivos .rs em src-tauri/src, achou {checked}"
        );
    }
}
