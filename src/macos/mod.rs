//! Couche macOS : AppKit et Foundation, appelés directement via le runtime
//! Objective-C. Tout est compilé uniquement pour macOS (ou via la feature
//! `ffi-check`, qui permet de vérifier les types depuis une autre plateforme).

#![allow(dead_code)]

pub mod app;
pub mod ns;
pub mod objc;
pub mod text;
pub mod window;

use std::path::PathBuf;

/// Point d'entrée de l'application graphique.
pub fn run(initial: Option<PathBuf>) {
    app::run(initial);
}
