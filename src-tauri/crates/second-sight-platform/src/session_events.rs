//! Listener Win32 de eventos de sessão e energia (`WM_WTSSESSION_CHANGE` e `WM_POWERBROADCAST`).
//!
//! Cria uma janela oculta `HWND_MESSAGE` em thread dedicada e registra:
//! - `WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION)` para eventos de sessão;
//! - `RegisterSuspendResumeNotification(HANDLE(hwnd.0), DEVICE_NOTIFY_WINDOW_HANDLE)` para
//!   suspensão/retomada (janelas `HWND_MESSAGE` não recebem broadcast `WM_POWERBROADCAST` sem esse
//!   registro explícito).
//!
//! Qualquer falha de criação/registro desfaz registros anteriores e retorna `PlatformError`
//! (fail-closed). Não lê títulos de janelas, URLs, teclas, clipboard nem conteúdo de tela.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, OnceLock};
use std::thread::{self, JoinHandle};

use second_sight_core::OsLifecycleEvent;

use windows::core::w;
use windows::Win32::Foundation::{HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{
    RegisterSuspendResumeNotification, UnregisterSuspendResumeNotification, HPOWERNOTIFY,
};
use windows::Win32::System::RemoteDesktop::{
    WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetWindowLongPtrW, PostMessageW, PostQuitMessage, RegisterClassW, SetWindowLongPtrW,
    TranslateMessage, DEVICE_NOTIFY_WINDOW_HANDLE, GWLP_USERDATA, HWND_MESSAGE, MSG,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE, WM_DESTROY, WM_POWERBROADCAST, WM_WTSSESSION_CHANGE,
    WNDCLASSW, WTS_CONSOLE_CONNECT, WTS_CONSOLE_DISCONNECT, WTS_REMOTE_CONNECT,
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
    /// Sessão reconectada local ou remotamente (`WTS_CONSOLE_CONNECT` / `WTS_REMOTE_CONNECT`). Nunca retoma coleta sozinho.
    SessionReconnect,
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
                WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT => Some(OsSessionEvent::SessionReconnect),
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

/// Converte um [`OsSessionEvent`] no contrato [`OsLifecycleEvent`] do `second-sight-core`.
#[must_use]
pub fn to_lifecycle_event(event: OsSessionEvent) -> OsLifecycleEvent {
    match event {
        OsSessionEvent::SessionLock => OsLifecycleEvent::SessionLock,
        OsSessionEvent::SessionUnlock => OsLifecycleEvent::SessionUnlock,
        OsSessionEvent::SessionLogoff => OsLifecycleEvent::SessionLogoff,
        OsSessionEvent::SessionDisconnect => OsLifecycleEvent::SessionDisconnect,
        OsSessionEvent::SessionReconnect => OsLifecycleEvent::SessionReconnect,
        OsSessionEvent::SystemSuspend => OsLifecycleEvent::SystemSuspend,
        OsSessionEvent::SystemResume => OsLifecycleEvent::SystemResume,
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
        OsSessionEvent::SessionReconnect => {}
    }
}

type EventCallback = Box<dyn Fn(OsSessionEvent) + Send + 'static>;
type FatalCallback = Box<dyn Fn() + Send + Sync + 'static>;

/// Estado alocado na stack da própria thread `run_message_loop`.
///
/// A thread vive durante todo o ciclo do `HWND` e limpa `GWLP_USERDATA` em `WM_DESTROY`,
/// evitando `Box::from_raw` e qualquer acesso a `hwnd` após o término do loop de mensagens.
struct WindowState {
    callback: EventCallback,
    on_fatal: Option<FatalCallback>,
    power_notify: HPOWERNOTIFY,
}

/// Listener ativo sobre janela oculta `HWND_MESSAGE` em thread dedicada.
pub struct SessionEventListener {
    hwnd_raw: isize,
    shutdown_requested: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl SessionEventListener {
    /// Inicia a janela oculta de mensagens e registra notificações WTS e de energia.
    ///
    /// Retorna erro se qualquer etapa Win32 falhar (caller deve falhar fechado para `SAFE_OFF`).
    pub fn start<F>(callback: F) -> Result<Self, PlatformError>
    where
        F: Fn(OsSessionEvent) + Send + 'static,
    {
        Self::start_inner(Box::new(callback), None)
    }

    /// Inicia o listener com handler opcional acionado em pânico no callback ou saída inesperada
    /// do loop de mensagens (`SAFE_OFF` fail-closed).
    pub fn start_with_fatal<F, G>(callback: F, on_fatal: G) -> Result<Self, PlatformError>
    where
        F: Fn(OsSessionEvent) + Send + 'static,
        G: Fn() + Send + Sync + 'static,
    {
        Self::start_inner(Box::new(callback), Some(Box::new(on_fatal)))
    }

    fn start_inner(
        cb: EventCallback,
        on_fatal: Option<FatalCallback>,
    ) -> Result<Self, PlatformError> {
        let (tx, rx) = mpsc::channel::<Result<isize, PlatformError>>();
        let shutdown_requested = Arc::new(AtomicBool::new(false));
        let shutdown_worker = Arc::clone(&shutdown_requested);

        let handle = thread::Builder::new()
            .name("second-sight-session-events".to_owned())
            .spawn(move || run_message_loop(cb, on_fatal, shutdown_worker, tx))
            .map_err(|_| PlatformError::Api("thread::spawn"))?;

        match rx.recv() {
            Ok(Ok(hwnd_raw)) => Ok(Self {
                hwnd_raw,
                shutdown_requested,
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

    /// Encerra o listener, remove os registros WTS/energia e aguarda a thread terminar.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.shutdown_requested.store(true, Ordering::Release);
        if let Some(handle) = self.thread.take() {
            let same_thread = handle.thread().id() == thread::current().id();
            let hwnd = HWND(self.hwnd_raw as *mut core::ffi::c_void);
            if !hwnd.0.is_null() {
                // SAFETY: `hwnd` pertence à thread criada em `start`; `WM_CLOSE` acorda o loop e
                // cancela os registros/destrói a janela na própria thread.
                let posted = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
                if posted.is_err() && !handle.is_finished() {
                    return;
                }
            }
            if !same_thread {
                // Evita autodeadlock caso chamado a partir do próprio callback.
                let _ = handle.join();
            }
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

fn run_message_loop(
    callback: EventCallback,
    on_fatal: Option<FatalCallback>,
    shutdown_requested: Arc<AtomicBool>,
    ready_tx: mpsc::Sender<Result<isize, PlatformError>>,
) {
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

    // SAFETY: `hwnd` é válido e pertence à sessão interativa atual.
    if unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) }.is_err() {
        // SAFETY: janela recém-criada nesta thread.
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        let _ = ready_tx.send(Err(PlatformError::Api("WTSRegisterSessionNotification")));
        return;
    }

    // SAFETY: `HWND_MESSAGE` não recebe broadcasts `WM_POWERBROADCAST` sem registro explícito.
    let power_notify = match unsafe {
        RegisterSuspendResumeNotification(HANDLE(hwnd.0), DEVICE_NOTIFY_WINDOW_HANDLE)
    } {
        Ok(handle) => handle,
        Err(_) => {
            // SAFETY: desfaz registro WTS e destrói a janela antes de retornar erro fail-closed.
            unsafe {
                let _ = WTSUnRegisterSessionNotification(hwnd);
                let _ = DestroyWindow(hwnd);
            }
            let _ = ready_tx.send(Err(PlatformError::Api("RegisterSuspendResumeNotification")));
            return;
        }
    };

    let mut state = WindowState {
        callback,
        on_fatal,
        power_notify,
    };
    let state_ptr: *mut WindowState = &mut state;
    // SAFETY: `state` vive na stack desta função até o fim de `GetMessageW`; `GWLP_USERDATA` é zerado
    // em `WM_DESTROY` e jamais acessado após o retorno do loop.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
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

    // Caso o loop tenha terminado sem passar por `WM_CLOSE`, garante liberação local dos handles
    // somente se o registro de energia não tiver sido limpo em `WM_CLOSE`.
    if !state.power_notify.is_invalid() {
        // SAFETY: handle ainda ativo pertencente a esta thread.
        let _ = unsafe { UnregisterSuspendResumeNotification(state.power_notify) };
        state.power_notify = HPOWERNOTIFY::default();
    }

    // Saída inesperada fora de `shutdown()`: sinaliza fail-closed (`SAFE_OFF`).
    if !shutdown_requested.load(Ordering::Acquire) {
        if let Some(ref fatal) = state.on_fatal {
            let _ = catch_unwind(AssertUnwindSafe(fatal));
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
        // SAFETY: `GWLP_USERDATA` aponta para `WindowState` vivo na stack de `run_message_loop` até `WM_DESTROY`.
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const WindowState;
        if !ptr.is_null() {
            let state = unsafe { &*ptr };
            if catch_unwind(AssertUnwindSafe(|| (state.callback)(event))).is_err() {
                if let Some(ref fatal) = state.on_fatal {
                    let _ = catch_unwind(AssertUnwindSafe(fatal));
                }
            }
        }
    }

    match msg {
        WM_CLOSE => {
            // SAFETY: desfaz registros de energia e WTS na própria thread antes de destruir a janela.
            unsafe {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowState;
                if !ptr.is_null() {
                    let state = &mut *ptr;
                    if !state.power_notify.is_invalid() {
                        let _ = UnregisterSuspendResumeNotification(state.power_notify);
                        state.power_notify = HPOWERNOTIFY::default();
                    }
                }
                let _ = WTSUnRegisterSessionNotification(hwnd);
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: zera `GWLP_USERDATA` antes de sair do loop; `WindowState` é descartado pela stack.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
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
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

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
            .expect("WTS and suspend/resume listener must register without admin");
        listener.stop();
    }

    #[test]
    fn windows_session_listener_dispatches_wts_and_power_messages() {
        let received = Arc::new(Mutex::new(Vec::<OsSessionEvent>::new()));
        let received_cb = Arc::clone(&received);
        let listener = SessionEventListener::start(move |ev| {
            received_cb.lock().expect("lock received").push(ev);
        })
        .expect("listener must start");

        let hwnd = listener_hwnd(&listener);
        // SAFETY: `hwnd` pertence ao listener ativo; testa despacho direto via fila Win32
        // (não substitui teste físico de suspensão do SO).
        unsafe {
            PostMessageW(
                Some(hwnd),
                WM_WTSSESSION_CHANGE,
                WPARAM(WTS_SESSION_LOCK as usize),
                LPARAM(0),
            )
            .expect("post WTS_SESSION_LOCK");
            PostMessageW(
                Some(hwnd),
                WM_POWERBROADCAST,
                WPARAM(PBT_APMSUSPEND_CODE),
                LPARAM(0),
            )
            .expect("post PBT_APMSUSPEND");
        }

        // Aguarda até 1 s pelo processamento assíncrono na thread de mensagens.
        let mut ok = false;
        for _ in 0..100 {
            let count = received.lock().expect("lock received").len();
            if count >= 2 {
                ok = true;
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        listener.stop();

        let events = received.lock().expect("lock received").clone();
        assert!(ok, "esperava 2 eventos despachados, obteve: {events:?}");
        assert_eq!(
            events,
            vec![OsSessionEvent::SessionLock, OsSessionEvent::SystemSuspend]
        );
    }

    const FORBIDDEN_APIS: [&str; 11] = [
        "GetWindowText",
        "SetWindowsHookEx",
        "SetWinEventHook",
        "RegisterRawInputDevices",
        "GetAsyncKeyState",
        "GetKeyboardState",
        "OpenClipboard",
        "GetClipboardData",
        "SendInput",
        "keybd_event",
        "mouse_event",
    ];

    fn listener_hwnd(listener: &SessionEventListener) -> HWND {
        HWND(listener.hwnd_raw as *mut core::ffi::c_void)
    }

    fn extract_production_code(content: &str) -> &str {
        for marker in ["#[cfg(test)]\r\nmod tests", "#[cfg(test)]\nmod tests"] {
            if let Some((prefix, _)) = content.split_once(marker) {
                return prefix;
            }
        }
        panic!("marcador `#[cfg(test)] mod tests` nao encontrado em session_events.rs");
    }

    fn find_forbidden_apis(source: &str, strict_substring: bool) -> Vec<&'static str> {
        let mut found = Vec::new();
        for api in FORBIDDEN_APIS {
            let matched = if strict_substring {
                source.contains(api)
            } else {
                source.contains(&format!("{api}("))
                    || source.contains(&format!("{api}W("))
                    || source.contains(&format!("{api}A("))
            };
            if matched {
                found.push(api);
            }
        }
        found
    }

    #[test]
    fn forbidden_api_scanner_detects_mutated_window_proc() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("session_events.rs");
        let content = fs::read_to_string(&path).expect("read session_events.rs");
        let mutated = content.replacen(
            "unsafe extern \"system\" fn window_proc(",
            "let _ = (SetWindowsHookExW(0), GetWindowTextW(0), OpenClipboard(0));\nunsafe extern \"system\" fn window_proc(",
            1,
        );
        let code_part = extract_production_code(&mutated);
        assert!(code_part.contains("fn window_proc"));
        assert!(code_part.contains("fn run_message_loop"));
        let hits = find_forbidden_apis(code_part, true);
        assert_eq!(
            hits,
            vec!["GetWindowText", "SetWindowsHookEx", "OpenClipboard"]
        );
    }

    #[test]
    fn platform_crate_contains_no_forbidden_capture_apis() {
        let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut checked_files = 0usize;
        scan_dir_for_forbidden(&src_dir, &mut checked_files);
        assert!(
            checked_files >= 5,
            "expected platform source files to be scanned"
        );
    }

    fn scan_dir_for_forbidden(dir: &Path, checked: &mut usize) {
        for entry in fs::read_dir(dir).expect("read src dir") {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                scan_dir_for_forbidden(&path, checked);
            } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                *checked += 1;
                let content = fs::read_to_string(&path).expect("read rs file");
                if path.file_name().and_then(|n| n.to_str()) == Some("session_events.rs") {
                    let code_part = extract_production_code(&content);
                    assert!(
                        code_part.contains("fn window_proc"),
                        "scanner deve cobrir `fn window_proc`"
                    );
                    assert!(
                        code_part.contains("fn run_message_loop"),
                        "scanner deve cobrir `fn run_message_loop`"
                    );
                    let hits = find_forbidden_apis(code_part, true);
                    assert!(
                        hits.is_empty(),
                        "APIs proibidas encontradas em {}: {hits:?}",
                        path.display()
                    );
                    continue;
                }
                let hits = find_forbidden_apis(&content, false);
                assert!(
                    hits.is_empty(),
                    "APIs proibidas encontradas em {}: {hits:?}",
                    path.display()
                );
            }
        }
    }
}
