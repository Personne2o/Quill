//! Modèle de document : chemin, état modifié, lecture et écriture disque.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const UNTITLED: &str = "Sans titre";
pub const EXTENSION: &str = "md";

#[derive(Debug, Clone, Default)]
pub struct Document {
    /// `None` tant que le document n'a jamais été enregistré.
    pub path: Option<PathBuf>,
    /// Dernier contenu écrit sur le disque (sert à calculer l'état « modifié »).
    pub saved: String,
}

impl Document {
    #[allow(dead_code)] // utilisé par les tests et l'API publique du module
    pub fn new() -> Self {
        Document::default()
    }

    /// Crée un document déjà enregistré (ou considéré comme tel) avec `content`.
    pub fn with_saved_text(content: &str) -> Self {
        Document {
            path: None,
            saved: content.to_string(),
        }
    }

    pub fn is_dirty(&self, current: &str) -> bool {
        current != self.saved
    }

    pub fn display_name(&self) -> String {
        match &self.path {
            Some(p) => p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| UNTITLED.to_string()),
            None => UNTITLED.to_string(),
        }
    }

    /// Nom proposé dans la boîte « Enregistrer sous… ».
    pub fn suggested_filename(&self) -> String {
        match &self.path {
            Some(p) => p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| format!("{UNTITLED}.{EXTENSION}")),
            None => format!("Sans titre.{EXTENSION}"),
        }
    }

    /// Dossier proposé par défaut (dossier du document, sinon ~/Documents).
    pub fn suggested_directory(&self) -> PathBuf {
        if let Some(p) = &self.path {
            if let Some(parent) = p.parent() {
                return parent.to_path_buf();
            }
        }
        documents_dir()
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        let bytes = fs::read(path)?;
        let content = decode(&bytes);
        Ok(Document {
            path: Some(path.to_path_buf()),
            saved: content,
        })
    }

    pub fn save_as(&mut self, path: &Path, text: &str) -> io::Result<()> {
        let normalized = normalize_for_save(text);
        atomic_write(path, &normalized)?;
        self.path = Some(with_extension(path));
        self.saved = text.to_string();
        Ok(())
    }
}

/// Décode un fichier en UTF-8, avec repli tolérant pour les encodages anciens.
pub fn decode(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.trim_start_matches('\u{feff}').to_string(),
        Err(_) => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// Quill travaille en texte brut : on garantit un unique retour à la ligne final.
pub fn normalize_for_save(text: &str) -> String {
    let trimmed = text.trim_end_matches(['\n', '\r']);
    format!("{trimmed}\n")
}

/// Ajoute l'extension `.md` si l'utilisateur n'en a pas fourni.
pub fn with_extension(path: &Path) -> PathBuf {
    match path.extension() {
        Some(_) => path.to_path_buf(),
        None => {
            let mut p = path.to_path_buf();
            p.set_extension(EXTENSION);
            p
        }
    }
}

/// Écriture atomique : fichier temporaire puis `rename`, pour ne jamais
/// laisser un document à moitié écrit sur le disque.
pub fn atomic_write(path: &Path, contents: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            fs::create_dir_all(parent)?;
        }
    }
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "document".to_string());
    let tmp = path.with_file_name(format!(".{file_name}.quill-{}.tmp", std::process::id()));

    match fs::write(&tmp, contents).and_then(|()| fs::rename(&tmp, path)) {
        Ok(()) => Ok(()),
        Err(err) => {
            let _ = fs::remove_file(&tmp);
            // Dernier recours : écriture directe (systèmes de fichiers exotiques).
            fs::write(path, contents).map_err(|_| err)
        }
    }
}

pub fn documents_dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let docs = home.join("Documents");
    if docs.is_dir() {
        docs
    } else {
        home
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "quill-test-{tag}-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn untitled_document_is_not_dirty() {
        let doc = Document::with_saved_text("");
        assert!(!doc.is_dirty(""));
        assert!(doc.is_dirty("quelque chose"));
        assert_eq!(doc.display_name(), UNTITLED);
    }

    #[test]
    fn save_and_reload() {
        let dir = temp_dir("save");
        let path = dir.join("lettre.md");
        let mut doc = Document::new();
        doc.save_as(&path, "# Bonjour\n\nUn texte.").unwrap();

        assert_eq!(doc.path.as_deref(), Some(path.as_path()));
        assert!(!doc.is_dirty("# Bonjour\n\nUn texte."));

        let reloaded = Document::load(&path).unwrap();
        assert_eq!(reloaded.saved, normalize_for_save("# Bonjour\n\nUn texte."));
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn save_adds_extension() {
        let dir = temp_dir("ext");
        let mut doc = Document::new();
        doc.save_as(&dir.join("note"), "x").unwrap();
        assert_eq!(doc.path.unwrap().extension().unwrap(), "md");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn normalize_adds_single_newline() {
        assert_eq!(normalize_for_save("abc"), "abc\n");
        assert_eq!(normalize_for_save("abc\n\n\n"), "abc\n");
        assert_eq!(normalize_for_save(""), "\n");
    }

    #[test]
    fn decode_strips_bom_and_survives_invalid_utf8() {
        assert_eq!(decode(b"\xef\xbb\xbfBonjour"), "Bonjour");
        assert!(decode(b"caf\xe9").contains("caf"));
    }

    #[test]
    fn atomic_write_replaces_existing_file() {
        let dir = temp_dir("atomic");
        let path = dir.join("a.md");
        atomic_write(&path, "premier").unwrap();
        atomic_write(&path, "second").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "second");
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "fichiers temporaires restants");
        fs::remove_dir_all(&dir).ok();
    }
}
