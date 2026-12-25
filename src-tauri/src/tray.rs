//! System Tray nativo com fail-closed (`AC06`) e mitigação WebView2 (`baseline-f0.md` §3).
//!
//! Ao fechar a janela principal, ela é destruída mantendo o processo Rust leve na bandeja.
//! Ao clicar em `Abrir Second Sight` ou abrir uma segunda instância, a janela é recriada
//! carregando o estado diretamente do backend.

use second_sight_core::{SessionState, StopReason};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use uuid::Uuid;

use crate::app_state::AppState;

pub const TRAY_ID: &str = "second-sight-tray";
const MENU_OPEN: &str = "open";
const MENU_PAUSE: &str = "pause";
const MENU_STOP: &str = "stop";
const MENU_QUIT: &str = "quit";

/// Constrói o ícone da bandeja e seu menu nativo.
///
/// Se a criação falhar, o chamador deve invocar `state.mark_indicator_failed()` (`SAFE_OFF`).
pub fn build_tray(app: &AppHandle) -> Result<(), tauri::Error> {
    let open = MenuItem::with_id(app, MENU_OPEN, "Abrir Second Sight", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, MENU_PAUSE, "Pausar agora", true, None::<&str>)?;
    let stop = MenuItem::with_id(app, MENU_STOP, "Encerrar sessão", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, "Sair", true, None::<&str>)?;

    let menu = Menu::with_items(app, &[&open, &pause, &stop, &sep, &quit])?;
    let initial_status = app.state::<AppState>().compute_tray_status();

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(&initial_status.label)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            MENU_OPEN => open_or_recreate_main_window(app),
            MENU_PAUSE => pause_from_tray(app),
            MENU_STOP => stop_from_tray(app),
            MENU_QUIT => {
                let state = app.state::<AppState>();
                state.shutdown_for_quit();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                open_or_recreate_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    let _ = builder.build(app)?;
    Ok(())
}

/// Atualiza o tooltip da bandeja para refletir o estado real do `ConsentManager`.
///
/// Retorna `true` se o indicador foi atualizado com sucesso; em caso de falha ou
/// bandeja ausente, força `SAFE_OFF` (`AC06`) e retorna `false`.
pub fn refresh_tray(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    if state.is_quitting() {
        return false;
    }
    let status = state.compute_tray_status();

    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        let _ = state.mark_indicator_failed();
        return false;
    };

    if tray.set_tooltip(Some(&status.label)).is_err() {
        let _ = state.mark_indicator_failed();
        return false;
    }
    true
}

/// Foca a janela `main` existente ou a recria após ter sido destruída para a bandeja.
pub fn open_or_recreate_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }

    let _ = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .title("Second Sight")
        .inner_size(960.0, 640.0)
        .min_inner_size(640.0, 420.0)
        .resizable(true)
        .focused(true)
        .build();
}

fn pause_from_tray(app: &AppHandle) {
    let state = app.state::<AppState>();
    let snapshot = state.consent.snapshot();
    if snapshot.state == SessionState::ActiveMetadata {
        if let Some(session_id) = snapshot.session_id {
            let _ = state.consent.pause(Uuid::new_v4(), session_id);
        }
    }
    let _ = refresh_tray(app);
}

fn stop_from_tray(app: &AppHandle) {
    let state = app.state::<AppState>();
    let snapshot = state.consent.snapshot();
    match snapshot.state {
        SessionState::ActiveMetadata | SessionState::Paused => {
            if let Some(session_id) = snapshot.session_id {
                let _ = state
                    .consent
                    .stop(Uuid::new_v4(), session_id, StopReason::UserStopped);
            }
        }
        SessionState::ConsentPending => {
            let _ = state
                .consent
                .stop(Uuid::new_v4(), Uuid::nil(), StopReason::UserStopped);
        }
        _ => {}
    }
    let _ = refresh_tray(app);
}
