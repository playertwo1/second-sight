//! Leitura mínima de sinais do Windows 11.
//!
//! Regras de privacidade (AGENTS.md, mandato inviolável):
//! - nunca lê título de janela, URL, caminho completo nem linha de comando;
//! - o nome do processo em primeiro plano é reduzido ao nome-base em minúsculas
//!   e o caminho completo é descartado imediatamente;
//! - nenhum hook de teclado/mouse (`SetWindowsHookEx`, `GetAsyncKeyState`, `GetKeyboardState`).

use std::fmt;

use windows::core::PWSTR;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

/// Erro de leitura de plataforma. Não carrega conteúdo do usuário.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformError {
    /// Chamada Win32 falhou; a string identifica apenas a API.
    Api(&'static str),
}

impl fmt::Display for PlatformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Api(name) => write!(f, "falha na API Win32 `{name}`"),
        }
    }
}

impl std::error::Error for PlatformError {}

/// Fonte de sinais usada pelo `SpikeMonitor`. Permite testes sem Win32.
pub trait SensorReader {
    /// Milissegundos desde a última entrada do usuário (teclado/mouse).
    fn idle_ms(&self) -> Result<u32, PlatformError>;

    /// Nome-base em minúsculas do processo em primeiro plano, ou `None` se indisponível.
    fn foreground_app_key(&self) -> Result<Option<String>, PlatformError>;
}

/// Implementação real via Win32.
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsSensor;

impl SensorReader for WindowsSensor {
    fn idle_ms(&self) -> Result<u32, PlatformError> {
        read_idle_ms()
    }

    fn foreground_app_key(&self) -> Result<Option<String>, PlatformError> {
        read_foreground_app_key()
    }
}

/// Tempo ocioso em milissegundos via `GetLastInputInfo` + `GetTickCount`.
///
/// `GetTickCount` faz wrap a cada ~49,7 dias; a subtração usa `wrapping_sub`.
pub fn read_idle_ms() -> Result<u32, PlatformError> {
    let mut info = LASTINPUTINFO {
        cbSize: u32::try_from(std::mem::size_of::<LASTINPUTINFO>())
            .map_err(|_| PlatformError::Api("LASTINPUTINFO size"))?,
        dwTime: 0,
    };
    // SAFETY: `info` é uma struct válida com `cbSize` preenchido, como exige a API.
    let ok = unsafe { GetLastInputInfo(&mut info) };
    if !ok.as_bool() {
        return Err(PlatformError::Api("GetLastInputInfo"));
    }
    // SAFETY: chamada sem argumentos de memória; retorna o contador de ticks atual.
    let now = unsafe { GetTickCount() };
    Ok(idle_from_ticks(now, info.dwTime))
}

/// Cálculo puro do ocioso com aritmética modular (testável sem Win32).
#[must_use]
pub fn idle_from_ticks(now_ticks: u32, last_input_ticks: u32) -> u32 {
    now_ticks.wrapping_sub(last_input_ticks)
}

/// Nome-base em minúsculas do processo em primeiro plano.
///
/// Retorna `Ok(None)` quando não há janela em primeiro plano ou o processo não
/// pode ser consultado (p. ex. processo elevado). Nunca retorna título, URL ou caminho.
pub fn read_foreground_app_key() -> Result<Option<String>, PlatformError> {
    // SAFETY: sem argumentos; retorna o handle da janela ativa ou nulo.
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return Ok(None);
    }

    let mut pid: u32 = 0;
    // SAFETY: `pid` é um destino válido e `hwnd` foi obtido na chamada anterior.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == 0 {
        return Ok(None);
    }

    // SAFETY: acesso mínimo (`PROCESS_QUERY_LIMITED_INFORMATION`); o handle é fechado abaixo.
    let Ok(handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return Ok(None);
    };

    let mut buffer = vec![0u16; 1024];
    let mut len = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
    // SAFETY: `buffer` tem `len` posições válidas; `len` recebe o tamanho escrito.
    let query = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
    };
    // SAFETY: `handle` foi aberto acima e ainda é válido.
    let _ = unsafe { CloseHandle(handle) };

    if query.is_err() {
        return Ok(None);
    }
    let end = usize::try_from(len).unwrap_or(0).min(buffer.len());
    let full_path = String::from_utf16_lossy(&buffer[..end]);
    // O caminho completo é descartado logo após extrair o nome-base.
    Ok(Some(base_name_lower(&full_path)))
}

/// Extrai o nome-base em minúsculas de um caminho. Função pura para testes.
#[must_use]
pub fn base_name_lower(path: &str) -> String {
    path.rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::{base_name_lower, idle_from_ticks};

    #[test]
    fn idle_is_correct_across_tick_wraparound() {
        assert_eq!(idle_from_ticks(1_500, 1_000), 500);
        // Contador de ticks estourou entre a leitura do último input e agora.
        assert_eq!(idle_from_ticks(10, u32::MAX - 9), 20);
        assert_eq!(idle_from_ticks(7, 7), 0);
    }

    #[test]
    fn base_name_drops_directories_and_lowercases() {
        assert_eq!(
            base_name_lower(r"C:\Program Files\Editor\Editor.EXE"),
            "editor.exe"
        );
        assert_eq!(base_name_lower("explorer.exe"), "explorer.exe");
        assert_eq!(
            base_name_lower("/usr/bin/Terminal_Fixture.exe"),
            "terminal_fixture.exe"
        );
    }

    #[test]
    fn base_name_never_keeps_directory_components() {
        let path = r"C:\Secret\CANARY_PATH_C_SECRET_664\notes.txt";
        let key = base_name_lower(path);
        assert_eq!(key, "notes.txt");
        assert!(!key.contains("canary"));
        assert!(!key.contains('\\'));
    }
}
