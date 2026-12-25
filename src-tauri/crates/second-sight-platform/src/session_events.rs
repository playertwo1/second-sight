//! Listener Win32 de eventos de sessão e energia (`WM_WTSSESSION_CHANGE` e `WM_POWERBROADCAST`).
//!
//! Cria uma janela oculta `HWND_MESSAGE` em thread dedicada e registra
//! `WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION)` sem elevar
//! privilégios. Qualquer falha de criação/registro retorna `PlatformError` (fail-closed).
//!
//! Não lê títulos de janelas, URLs, teclas, clipboard nem conteúdo de tela.

use std::sync::mpsc;
use std::sync::OnceLock;
use std::thread::{self, JoinHandle};

use windows::core::w;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{
    WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetWindowLongPtrW, PostMessageW, PostQuitMessage, RegisterClassW, SetWindowLongPtrW,
    TranslateMessage, GWLP_USERDATA, HWND_MESSAGE, MSG, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE,
    WM_DESTROY, WM_POWERBROADCAST, WM_WTSSESSION_CHANGE, WNDCLASSW, WTS_CONSOLE_DISCONNECT,
    WTS_REMOTE_DISCONNECT, WTS_SESSION_LOCK, WTS_SESSION_LOGOFF, WTS_SESSION_UNLOCK,
};

use crate::monitor::SpikeMonitor;
use crate::sensor::PlatformError;

const PBT_APMSUSPEND_CODE: usize = 0x0004;
const PBT_APMRESUMESUSPEND_CODE: usize = 0x0007;
const PBT_APMRESUMEAUTOMATIC_CODE: usize = 0x0012;

/// Evento normalizado de sessão ou energia do Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OsSessionEvent {
    /// Sessão bloqueada (`WTS_SESSION_LOCK`).
    SessionLock,
    /// Sessão desbloqueada (`WTS_SESSION_UNLOCK`). Nunca retoma coleta sozinho.
    SessionUnlock,
    /// Logoff iniciado (`WTS_SESSION_LOGOFF`).
    SessionLogoff,
    /// Sessão desconectada local ou remotamente (`WTS_CONSOLE_DISCONNECT` / `WTS_REMOTE_DISCONNECT`).
    SessionDisconnect,
    /// Sistema entrando em suspensão (`PBT_APMSUSPEND`).
    SystemSuspend,
    /// Sistema retornando de suspensão (`PBT_APMRESUMEAUTOMATIC` / `PBT_APMRESUMESUSPEND`). Nunca retoma coleta sozinho.
    SystemResume,
}

/// Decodifica mensagens Win32 relevantes para eventos de sessão/energia (função pura testável).
#[must_use]
pub fn decode_win32_message(msg: u32, wparam: usize) -> Option<OsSessionEvent> {
    match msg {
        WM_WTSSESSION_CHANGE => {
            let code = u32::try_from(wparam).ok()?;
            match code {
                WTS_SESSION_LOCK => Some(OsSessionEvent::SessionLock),
                WTS_SESSION_UNLOCK => Some(OsSessionEvent::SessionUnlock),
                WTS_SESSION_LOGOFF => Some(OsSessionEvent::SessionLogoff),
                WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT => {
                    Some(OsSessionEvent::SessionDisconnect)
                }
                _ => None,
            }
        }
        WM_POWERBROADCAST => match wparam {
            PBT_APMSUSPEND_CODE => Some(OsSessionEvent::SystemSuspend),
            PBT_APMRESUMEAUTOMATIC_CODE | PBT_APMRESUMESUSPEND_CODE => {
                Some(OsSessionEvent::SystemResume)
            }
            _ => None,
        },
        _ => None,
    }
}

/// Aplica um evento do SO ao `SpikeMonitor` de forma fail-closed (nunca retoma automaticamente).
pub fn apply_os_event_to_monitor(monitor: &mut SpikeMonitor, event: OsSessionEvent) {
    match event {
        OsSessionEvent::SessionLock => monitor.on_lock(),
        OsSessionEvent::SessionUnlock => monitor.on_unlock(),
        OsSessionEvent::SystemSuspend => monitor.on_suspend(),
        OsSessionEvent::SystemResume => monitor.on_resume(),
        OsSessionEvent::SessionLogoff | OsSessionEvent::SessionDisconnect => monitor.stop(),
    }
}

type EventCallback = Box<dyn Fn(OsSessionEvent) + Send + 'static>;

/// Listener ativo sobre janela oculta `HWND_MESSAGE` em thread dedicada.
pub struct SessionEventListener {
    hwnd_raw: isize,
    thread: Option<JoinHandle<()>>,
}

impl SessionEventListener {
    /// Inicia a janela oculta de mensagens e registra `WTSRegisterSessionNotification`.
    ///
    /// Retorna erro se qualquer etapa Win32 falhar (caller deve falhar fechado para `SAFE_OFF`).
    pub fn start<F>(callback: F) -> Result<Self, PlatformError>
    where
        F: Fn(OsSessionEvent) + Send + 'static,
    {
        let (tx, rx) = mpsc::channel::<Result<isize, PlatformError>>();
        let cb: EventCallback = Box::new(callback);

        let handle = thread::Builder::new()
            .name("second-sight-session-events".to_owned())
            .spawn(move || run_message_loop(cb, tx))
            .map_err(|_| PlatformError::Api("thread::spawn"))?;

        match rx.recv() {
            Ok(Ok(hwnd_raw)) => Ok(Self {
                hwnd_raw,
                thread: Some(handle),
            }),
            Ok(Err(err)) => {
                let _ = handle.join();
                Err(err)
            }
            Err(_) => {
                let _ = handle.join();
                Err(PlatformError::Api("session_event_channel"))
            }
        }
    }

    /// Encerra o listener, remove o registro WTS e aguarda a thread terminar.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        if let Some(handle) = self.thread.take() {
            let hwnd = HWND(self.hwnd_raw as *mut core::ffi::c_void);
            if !hwnd.0.is_null() {
                // SAFETY: `hwnd` pertence à thread criada em `start`; `WM_CLOSE` acorda o loop e destrói a janela na própria thread.
                let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            }
            let _ = handle.join();
        }
    }
}

impl Drop for SessionEventListener {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn ensure_window_class(hinstance: HINSTANCE) -> Result<(), PlatformError> {
    static CLASS_REG: OnceLock<Result<(), PlatformError>> = OnceLock::new();
    let result = CLASS_REG.get_or_init(|| {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: hinstance,
            lpszClassName: w!("SecondSightSessionEventsWindow"),
            ..Default::default()
        };
        // SAFETY: `wc` aponta para string estática válida (`w!`) e `window_proc` com ABI system.
        let atom = unsafe { RegisterClassW(&wc) };
        if atom == 0 {
            Err(PlatformError::Api("RegisterClassW"))
        } else {
            Ok(())
        }
    });
    *result
}

fn run_message_loop(callback: EventCallback, ready_tx: mpsc::Sender<Result<isize, PlatformError>>) {
    // SAFETY: `None` obtém o HINSTANCE do módulo executável atual.
    let Ok(module) = (unsafe { GetModuleHandleW(None) }) else {
        let _ = ready_tx.send(Err(PlatformError::Api("GetModuleHandleW")));
        return;
    };
    let hinstance = HINSTANCE(module.0);

    if let Err(err) = ensure_window_class(hinstance) {
        let _ = ready_tx.send(Err(err));
        return;
    }

    // SAFETY: classe já registrada; `HWND_MESSAGE` cria janela message-only oculta sem UI.
    let Ok(hwnd) = (unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("SecondSightSessionEventsWindow"),
            w!("SecondSightSessionEvents"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(hinstance),
            None,
        )
    }) else {
        let _ = ready_tx.send(Err(PlatformError::Api("CreateWindowExW")));
        return;
    };

    let cb_ptr = Box::into_raw(Box::new(callback));
    // SAFETY: `hwnd` acabou de ser criado nesta thread; armazenamos o ponteiro do Box até `WM_DESTROY`/encerramento.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cb_ptr as isize);
    }

    // SAFETY: `hwnd` é válido e pertence à sessão interativa atual.
    if unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) }.is_err() {
        // SAFETY: limpa user data e destrói janela e callback em caso de falha de registro.
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            let _ = DestroyWindow(hwnd);
            drop(Box::from_raw(cb_ptr));
        }
        let _ = ready_tx.send(Err(PlatformError::Api("WTSRegisterSessionNotification")));
        return;
    }

    let _ = ready_tx.send(Ok(hwnd.0 as isize));

    let mut msg = MSG::default();
    loop {
        // SAFETY: loop padrão de mensagens Win32 para a janela criada nesta thread.
        let status = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if status.0 <= 0 {
            break;
        }
        // SAFETY: `msg` foi preenchido por `GetMessageW`.
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    // SAFETY: garante liberação do callback caso a thread saia sem `WM_DESTROY`.
    unsafe {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EventCallback;
        if !ptr.is_null() {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let Some(event) = decode_win32_message(msg, wparam.0) {
        // SAFETY: `GWLP_USERDATA` foi definido na própria thread em `run_message_loop` e permanece válido até `WM_DESTROY`.
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const EventCallback;
        if !ptr.is_null() {
            let cb = unsafe { &*ptr };
            cb(event);
        }
    }

    match msg {
        WM_CLOSE => {
            // SAFETY: desfaz o registro WTS antes de destruir a janela na própria thread.
            unsafe {
                let _ = WTSUnRegisterSessionNotification(hwnd);
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: recupera e libera o callback uma única vez antes de sair do loop.
            unsafe {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EventCallback;
                if !ptr.is_null() {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    drop(Box::from_raw(ptr));
                }
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => {
            // SAFETY: encaminha mensagens não tratadas ao procedimento padrão Win32.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::SpikeState;
    use std::fs;
    use std::path::Path;

    #[test]
    fn decodes_session_and_power_messages() {
        assert_eq!(
            decode_win32_message(WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK as usize),
            Some(OsSessionEvent::SessionLock)
        );
        assert_eq!(
            decode_win32_message(WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK as usize),
            Some(OsSessionEvent::SessionUnlock)
        );
        assert_eq!(
            decode_win32_message(WM_WTSSESSION_CHANGE, WTS_SESSION_LOGOFF as usize),
            Some(OsSessionEvent::SessionLogoff)
        );
        assert_eq!(
            decode_win32_message(WM_WTSSESSION_CHANGE, WTS_CONSOLE_DISCONNECT as usize),
            Some(OsSessionEvent::SessionDisconnect)
        );
        assert_eq!(
            decode_win32_message(WM_WTSSESSION_CHANGE, WTS_REMOTE_DISCONNECT as usize),
            Some(OsSessionEvent::SessionDisconnect)
        );
        assert_eq!(
            decode_win32_message(WM_POWERBROADCAST, PBT_APMSUSPEND_CODE),
            Some(OsSessionEvent::SystemSuspend)
        );
        assert_eq!(
            decode_win32_message(WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC_CODE),
            Some(OsSessionEvent::SystemResume)
        );
        assert_eq!(
            decode_win32_message(WM_POWERBROADCAST, PBT_APMRESUMESUSPEND_CODE),
            Some(OsSessionEvent::SystemResume)
        );
        assert_eq!(decode_win32_message(0x0001, 0), None);
        assert_eq!(decode_win32_message(WM_WTSSESSION_CHANGE, 999), None);
        assert_eq!(decode_win32_message(WM_POWERBROADCAST, 0xFFFF), None);
    }

    #[test]
    fn applies_os_events_fail_closed_without_auto_resume() {
        let mut monitor = SpikeMonitor::new();
        monitor.start().expect("start from off");
        assert_eq!(monitor.state(), SpikeState::Running);

        apply_os_event_to_monitor(&mut monitor, OsSessionEvent::SessionLock);
        assert_eq!(monitor.state(), SpikeState::Locked);
        apply_os_event_to_monitor(&mut monitor, OsSessionEvent::SessionUnlock);
        assert_eq!(monitor.state(), SpikeState::Off);

        monitor.start().expect("manual restart");
        apply_os_event_to_monitor(&mut monitor, OsSessionEvent::SystemSuspend);
        assert_eq!(monitor.state(), SpikeState::Suspended);
        apply_os_event_to_monitor(&mut monitor, OsSessionEvent::SystemResume);
        assert_eq!(monitor.state(), SpikeState::Off);

        monitor.start().expect("manual restart");
        apply_os_event_to_monitor(&mut monitor, OsSessionEvent::SessionLogoff);
        assert_eq!(monitor.state(), SpikeState::Off);

        monitor.start().expect("manual restart");
        apply_os_event_to_monitor(&mut monitor, OsSessionEvent::SessionDisconnect);
        assert_eq!(monitor.state(), SpikeState::Off);
    }

    #[test]
    fn windows_session_listener_registers_and_stops_cleanly() {
        let listener = SessionEventListener::start(|_ev| {})
            .expect("WTS listener must register without admin");
        listener.stop();
    }

    #[test]
    fn platform_crate_contains_no_forbidden_capture_apis() {
        let forbidden = [
            "GetWindowText",
            "SetWindowsHookEx",
            "GetAsyncKeyState",
            "GetKeyboardState",
            "GetClipboardData",
            "SendInput",
        ];
        let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut checked_files = 0usize;
        scan_dir_for_forbidden(&src_dir, &forbidden, &mut checked_files);
        assert!(
            checked_files >= 4,
            "expected platform source files to be scanned"
        );
    }

    fn scan_dir_for_forbidden(dir: &Path, forbidden: &[&str], checked: &mut usize) {
        for entry in fs::read_dir(dir).expect("read src dir") {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                scan_dir_for_forbidden(&path, forbidden, checked);
            } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                *checked += 1;
                let content = fs::read_to_string(&path).expect("read rs file");
                // Ignora este próprio arquivo de teste ao procurar os literais na lista `forbidden`.
                if path.file_name().and_then(|n| n.to_str()) == Some("session_events.rs") {
                    let code_part = content.split("#[cfg(test)]").next().unwrap_or("");
                    for api in forbidden {
                        assert!(
                            !code_part.contains(api),
                            "API proibida `{api}` encontrada em {}",
                            path.display()
                        );
                    }
                    continue;
                }
                for api in forbidden {
                    let needle = format!("{api}(");
                    let needle_w = format!("{api}W(");
                    let needle_a = format!("{api}A(");
                    assert!(
                        !content.contains(&needle)
                            && !content.contains(&needle_w)
                            && !content.contains(&needle_a),
                        "API proibida `{api}` encontrada em {}",
                        path.display()
                    );
                }
            }
        }
    }
}
