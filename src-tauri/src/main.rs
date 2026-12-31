// Niente finestra console nella build di rilascio su Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    lumeteca_lib::run()
}
