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
                let _ = tray::refresh_tray(&handle_for_listener);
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
