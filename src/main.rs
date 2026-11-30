//! Quill — éditeur d'écriture Markdown natif pour macOS (Intel).
//!
//! Le binaire est organisé en deux étages :
//! * `doc`, `markdown`, `settings`, `stats` : logique pure, sans FFI, testable partout ;
//! * `macos` : la couche AppKit (Objective-C runtime), compilée uniquement sur macOS.

// Hors macOS, seule la logique est compilée : les modules « métier » ne sont
// alors utilisés que par les tests, d'où cette dérogation ciblée.
#![cfg_attr(not(any(target_os = "macos", feature = "ffi-check")), allow(dead_code))]

mod doc;
mod markdown;
mod settings;
mod stats;

#[cfg(any(target_os = "macos", feature = "ffi-check"))]
mod macos;

use std::path::PathBuf;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() {
    let mut initial: Option<PathBuf> = None;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help();
                return;
            }
            "-V" | "--version" => {
                println!("Quill {VERSION}");
                return;
            }
            // LaunchServices ajoute parfois « -psn_0_12345 » : sans intérêt ici.
            other if other.starts_with("-psn_") => {}
            other if other.starts_with('-') => {
                eprintln!("Option inconnue : {other}\n");
                print_help();
                std::process::exit(2);
            }
            path => initial = Some(PathBuf::from(path)),
        }
    }

    #[cfg(target_os = "macos")]
    {
        macos::run(initial);
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = initial;
        eprintln!(
            "Quill est une application macOS : cette compilation ({}) ne peut pas ouvrir de fenêtre.\n\
             Lancez `cargo test` pour vérifier la logique, ou compilez sur un Mac Intel.",
            std::env::consts::OS
        );
        std::process::exit(1);
    }
}

fn print_help() {
    println!(
        "Quill {VERSION} — éditeur d'écriture Markdown natif pour macOS\n\
         \n\
         Utilisation :\n\
         \x20 quill [FICHIER.md]\n\
         \n\
         Options :\n\
         \x20 -h, --help     affiche cette aide\n\
         \x20 -V, --version  affiche la version\n\
         \n\
         Raccourcis principaux :\n\
         \x20 ⌘N nouveau · ⌘O ouvrir · ⌘S enregistrer · ⇧⌘S enregistrer sous\n\
         \x20 ⇧⌘E exporter en HTML · ⌘= / ⌘- taille du texte · ⌃⌘F plein écran"
    );
}
