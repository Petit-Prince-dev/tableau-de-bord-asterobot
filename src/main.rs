//! L'exe Windows : le tableau de bord dans sa fenêtre de taille fixe.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> eframe::Result {
    tableau_de_bord::lancer_bureau()
}
