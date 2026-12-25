//! Diretório padrão e aplicação de ACL restrita ao usuário corrente (Win32).
//!
//! Usa exclusivamente APIs Win32 via crate `windows` — sem subprocessos externos,
//! sem `icacls` e sem elevação de privilégio (`ADR-002`, `AC21`).

use std::path::{Path, PathBuf};

use second_sight_core::DomainError;

/// Retorna o diretório padrão `%LOCALAPPDATA%\SecondSight\data`.
pub fn default_data_dir() -> Result<PathBuf, DomainError> {
    let base = std::env::var_os("LOCALAPPDATA")
        .ok_or_else(|| DomainError::storage_full("variável de ambiente de dados indisponível"))?;
    Ok(PathBuf::from(base).join("SecondSight").join("data"))
}

/// Retorna o caminho padrão `%LOCALAPPDATA%\SecondSight\data\second_sight.db`.
pub fn default_db_path() -> Result<PathBuf, DomainError> {
    Ok(default_data_dir()?.join("second_sight.db"))
}

/// Aplica ACL DACL protegida (`D:P`) concedendo acesso total apenas a
/// `SYSTEM` (`SY`) e ao SID do usuário corrente.
#[cfg(windows)]
pub fn apply_user_only_acl(dir: &Path) -> Result<(), DomainError> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
    use windows::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT,
    };
    use windows::Win32::Security::{
        GetSecurityDescriptorDacl, GetTokenInformation, TokenUser, ACL, DACL_SECURITY_INFORMATION,
        PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, TOKEN_QUERY, TOKEN_USER,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    struct HandleGuard(HANDLE);
    impl Drop for HandleGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    struct LocalFreeGuard(*mut c_void);
    impl Drop for LocalFreeGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let _ = LocalFree(Some(HLOCAL(self.0)));
                }
            }
        }
    }

    let mut token = HANDLE::default();
    let opened = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
    if opened.is_err() {
        return Err(DomainError::policy_unavailable(
            "falha ao obter token do usuário corrente",
        ));
    }
    let _token_guard = HandleGuard(token);

    let mut needed: u32 = 0;
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut needed) };
    if needed == 0 {
        return Err(DomainError::policy_unavailable(
            "falha ao consultar tamanho do SID do usuário",
        ));
    }

    let mut buffer = vec![0u8; needed as usize];
    let got_info = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast::<c_void>()),
            needed,
            &mut needed,
        )
    };
    if got_info.is_err() {
        return Err(DomainError::policy_unavailable(
            "falha ao ler SID do usuário corrente",
        ));
    }

    let token_user = unsafe { &*(buffer.as_ptr().cast::<TOKEN_USER>()) };
    let mut sid_pwstr = PWSTR::null();
    let converted_sid = unsafe { ConvertSidToStringSidW(token_user.User.Sid, &mut sid_pwstr) };
    if converted_sid.is_err() || sid_pwstr.is_null() {
        return Err(DomainError::policy_unavailable(
            "falha ao converter SID do usuário corrente",
        ));
    }
    let _sid_guard = LocalFreeGuard(sid_pwstr.0.cast::<c_void>());

    let sid_string = unsafe { sid_pwstr.to_string() }.map_err(|_| {
        DomainError::policy_unavailable("SID do usuário corrente em formato inválido")
    })?;

    let sddl = format!("D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;{sid_string})");
    let sddl_wide: Vec<u16> = sddl.encode_utf16().chain(std::iter::once(0)).collect();

    let mut sd = PSECURITY_DESCRIPTOR::default();
    let sd_ok = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl_wide.as_ptr()),
            SDDL_REVISION_1,
            &mut sd,
            None,
        )
    };
    if sd_ok.is_err() || sd.0.is_null() {
        return Err(DomainError::policy_unavailable(
            "falha ao construir descritor de segurança local",
        ));
    }
    let _sd_guard = LocalFreeGuard(sd.0);

    let mut dacl_present = false.into();
    let mut dacl_defaulted = false.into();
    let mut dacl: *mut ACL = std::ptr::null_mut();
    let dacl_ok =
        unsafe { GetSecurityDescriptorDacl(sd, &mut dacl_present, &mut dacl, &mut dacl_defaulted) };
    if dacl_ok.is_err() || !dacl_present.as_bool() || dacl.is_null() {
        return Err(DomainError::policy_unavailable(
            "falha ao extrair DACL protegida",
        ));
    }

    let path_wide: Vec<u16> = dir
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let status = unsafe {
        SetNamedSecurityInfoW(
            PCWSTR(path_wide.as_ptr()),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(dacl),
            None,
        )
    };
    if status.0 != 0 {
        return Err(DomainError::policy_unavailable(
            "falha ao aplicar ACL restrita ao diretório de dados",
        ));
    }

    Ok(())
}

/// Implementação stub fora do Windows.
#[cfg(not(windows))]
pub fn apply_user_only_acl(_dir: &Path) -> Result<(), DomainError> {
    Ok(())
}
