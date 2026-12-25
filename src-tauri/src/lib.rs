//! Shell Tauri v2 do Second Sight (S01).
//!
//! Nesta fatia o shell não expõe nenhum `tauri::command`: a tela inicial é
//! estática e mostra o estado `OFF`. Toda leitura de plataforma passará pelo
//! `PolicyEngine` em Rust (S02); a UI nunca é autoridade de permissão.

/// Inicializa o aplicativo Tauri com a janela principal definida em `tauri.conf.json`.
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("falha ao executar o Second Sight");
}
