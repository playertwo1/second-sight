// Evita a janela de console extra em builds de release no Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    second_sight_lib::run();
}
