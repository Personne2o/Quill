//! Préférences de Quill.
//!
//! Format volontairement simple (`clé=valeur`) pour éviter toute dépendance.
//! Fichier : `~/Library/Application Support/Quill/settings.conf`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const MIN_FONT_SIZE: f64 = 12.0;
pub const MAX_FONT_SIZE: f64 = 34.0;
pub const DEFAULT_FONT_SIZE: f64 = 17.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Appearance {
    System,
    Light,
    Dark,
}

impl Appearance {
    pub fn as_str(self) -> &'static str {
        match self {
            Appearance::System => "system",
            Appearance::Light => "light",
            Appearance::Dark => "dark",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "system" | "système" | "auto" => Some(Appearance::System),
            "light" | "clair" => Some(Appearance::Light),
            "dark" | "sombre" => Some(Appearance::Dark),
            _ => None,
        }
    }

    /// Apparence suivante dans le cycle System → Light → Dark → System.
    #[allow(dead_code)]
    pub fn cycle(self) -> Self {
        match self {
            Appearance::System => Appearance::Light,
            Appearance::Light => Appearance::Dark,
            Appearance::Dark => Appearance::System,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Appearance::System => "Apparence du système",
            Appearance::Light => "Apparence claire",
            Appearance::Dark => "Apparence sombre",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Serif,
    Sans,
    Mono,
}

impl Family {
    pub fn as_str(self) -> &'static str {
        match self {
            Family::Serif => "serif",
            Family::Sans => "sans",
            Family::Mono => "mono",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "serif" => Some(Family::Serif),
            "sans" | "sans-serif" => Some(Family::Sans),
            "mono" | "monospace" => Some(Family::Mono),
            _ => None,
        }
    }

    #[allow(dead_code)]
    pub fn cycle(self) -> Self {
        match self {
            Family::Serif => Family::Sans,
            Family::Sans => Family::Mono,
            Family::Mono => Family::Serif,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Family::Serif => "Serif (écriture)",
            Family::Sans => "Sans-serif",
            Family::Mono => "Monospace",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub font_size: f64,
    /// Largeur maximale de la colonne de texte, en points.
    pub measure: f64,
    pub family: Family,
    pub appearance: Appearance,
    pub autosave: bool,
    pub smart_typography: bool,
    pub live_markdown: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            font_size: DEFAULT_FONT_SIZE,
            measure: 720.0,
            family: Family::Serif,
            appearance: Appearance::System,
            autosave: true,
            smart_typography: true,
            live_markdown: true,
        }
    }
}

impl Settings {
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim();
            match key.as_str() {
                "font_size" => {
                    if let Ok(v) = value.parse::<f64>() {
                        s.font_size = v.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
                    }
                }
                "measure" => {
                    if let Ok(v) = value.parse::<f64>() {
                        s.measure = v.clamp(480.0, 1100.0);
                    }
                }
                "family" => {
                    if let Some(v) = Family::parse(value) {
                        s.family = v;
                    }
                }
                "appearance" => {
                    if let Some(v) = Appearance::parse(value) {
                        s.appearance = v;
                    }
                }
                "autosave" => s.autosave = parse_bool(value, s.autosave),
                "smart_typography" => s.smart_typography = parse_bool(value, s.smart_typography),
                "live_markdown" => s.live_markdown = parse_bool(value, s.live_markdown),
                _ => {}
            }
        }
        s
    }

    pub fn serialize(&self) -> String {
        format!(
            "# Quill — préférences\n\
             font_size={}\n\
             measure={}\n\
             family={}\n\
             appearance={}\n\
             autosave={}\n\
             smart_typography={}\n\
             live_markdown={}\n",
            self.font_size,
            self.measure,
            self.family.as_str(),
            self.appearance.as_str(),
            self.autosave as u8,
            self.smart_typography as u8,
            self.live_markdown as u8,
        )
    }

    /// Charge les préférences ; en cas d'absence ou d'erreur, renvoie les valeurs par défaut.
    pub fn load(path: &Path) -> Settings {
        match fs::read_to_string(path) {
            Ok(text) => Settings::parse(&text),
            Err(_) => Settings::default(),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, self.serialize())
    }

    pub fn increase_font(&mut self) -> bool {
        let next = (self.font_size + 1.0).min(MAX_FONT_SIZE);
        let changed = (next - self.font_size).abs() > f64::EPSILON;
        self.font_size = next;
        changed
    }

    pub fn decrease_font(&mut self) -> bool {
        let next = (self.font_size - 1.0).max(MIN_FONT_SIZE);
        let changed = (next - self.font_size).abs() > f64::EPSILON;
        self.font_size = next;
        changed
    }

    pub fn reset_font(&mut self) {
        self.font_size = DEFAULT_FONT_SIZE;
    }
}

fn parse_bool(value: &str, fallback: bool) -> bool {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "oui" | "on" => true,
        "0" | "false" | "no" | "non" | "off" => false,
        _ => fallback,
    }
}

/// `~/Library/Application Support/Quill/settings.conf`
pub fn config_path() -> PathBuf {
    app_support_dir().join("settings.conf")
}

pub fn app_support_dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join("Library")
        .join("Application Support")
        .join("Quill")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let s = Settings {
            font_size: 21.0,
            measure: 640.0,
            family: Family::Mono,
            appearance: Appearance::Dark,
            autosave: false,
            smart_typography: false,
            live_markdown: true,
        };
        assert_eq!(Settings::parse(&s.serialize()), s);
    }

    #[test]
    fn defaults_on_garbage() {
        let s = Settings::parse("ceci n'est pas un fichier\nfont_size=abc\nfamily=???\n=");
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn clamps_font_size() {
        assert_eq!(Settings::parse("font_size=4").font_size, MIN_FONT_SIZE);
        assert_eq!(Settings::parse("font_size=400").font_size, MAX_FONT_SIZE);
    }

    #[test]
    fn french_values_accepted() {
        let s = Settings::parse("appearance=sombre\nfamily=monospace\nautosave=non");
        assert_eq!(s.appearance, Appearance::Dark);
        assert_eq!(s.family, Family::Mono);
        assert!(!s.autosave);
    }

    #[test]
    fn font_steps() {
        let mut s = Settings::default();
        assert!(s.decrease_font());
        assert_eq!(s.font_size, DEFAULT_FONT_SIZE - 1.0);
        s.font_size = MAX_FONT_SIZE;
        assert!(!s.increase_font());
        s.reset_font();
        assert_eq!(s.font_size, DEFAULT_FONT_SIZE);
    }

    #[test]
    fn appearance_cycles() {
        assert_eq!(Appearance::System.cycle(), Appearance::Light);
        assert_eq!(Appearance::Light.cycle(), Appearance::Dark);
        assert_eq!(Appearance::Dark.cycle(), Appearance::System);
    }

    #[test]
    fn load_missing_file_gives_defaults() {
        assert_eq!(
            Settings::load(Path::new("/nonexistent/definitely/not/here.conf")),
            Settings::default()
        );
    }
}
