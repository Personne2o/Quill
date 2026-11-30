//! État de l'application, actions du menu et rappels du délégué AppKit.
//!
//! Règle d'or : l'état vit derrière un `Mutex` et **aucun** appel modal
//! (alerte, panneau d'enregistrement) n'est effectué en le tenant, sinon un
//! rappel imbriqué du run loop provoquerait un interblocage.

#![allow(non_snake_case)]

use super::objc::{class, sel, send0, send1, send2, send5, Id, NSRange};
use super::text::Styler;
use super::window::{self, MenuHandles};
use super::{ns, objc};
use crate::doc::{self, Document};
use crate::markdown;
use crate::settings::{self, Appearance, Family, Settings};
use crate::stats;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

pub struct App {
    pub app: Id,
    pub delegate: Id,
    pub window: Id,
    pub scroll_view: Id,
    pub text_view: Id,
    pub doc: Document,
    pub settings: Settings,
    pub styler: Styler,
    pub menu: MenuHandles,
    pub autosave_timer: Id,
    pub allow_terminate: bool,
    /// Nombre de caractères au dernier passage (heuristique de recoloration).
    pub last_len: usize,
}

// L'état ne quitte jamais le thread principal : AppKit impose de toute façon
// d'y effectuer tous les appels.
unsafe impl Send for App {}

static APP: OnceLock<Mutex<App>> = OnceLock::new();

pub fn install(state: App) {
    let _ = APP.set(Mutex::new(state));
}

/// Accès à l'état global. Les verrous sont volontairement très courts.
pub fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> R {
    let cell = APP.get().expect("état Quill non initialisé");
    let mut guard = cell.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    f(&mut guard)
}

/// Au-delà de ce nombre de caractères, la frappe ne recolore que la zone du curseur.
const LOCAL_STYLE_THRESHOLD: usize = 8_000;
/// Une modification de plus de N caractères (collage, suppression massive)
/// déclenche une recoloration complète.
const LOCAL_EDIT_MAX: usize = 128;

const WELCOME: &str = "\
# Bienvenue dans Quill

Quill est un éditeur d'écriture **natif** pour macOS, écrit en Rust et sans
aucune dépendance : il parle directement à AppKit.

## Commencer à écrire

Tapez simplement ici. Le texte reste du Markdown pur — lisible par n'importe
quel autre éditeur — mais il est mis en forme pendant la frappe :

- les **titres** grossissent,
- le *gras* et l'*italique* s'affichent en style,
- le `code` passe en monospace,
- les [liens](https://example.org) se colorent.

> Une citation se distingue par une barre et une teinte plus douce.

## Raccourcis

- ⌘N nouveau document · ⌘O ouvrir · ⌘S enregistrer
- ⇧⌘S enregistrer sous · ⇧⌘E exporter en HTML
- ⌘1 / ⌘2 / ⌘3 pour les titres · ⌘0 pour le corps de texte
- ⌘B gras · ⌘I italique · ⌘K code
- ⌘= / ⌘- taille du texte · ⌃⌘F plein écran

Le sous-titre de la fenêtre indique en permanence le nombre de mots et le
temps de lecture estimé.

Bon travail !
";

impl App {
    pub fn current_text(&self) -> String {
        ns::get_str(self.text_view, "string")
    }

    pub fn cancel_autosave(&mut self) {
        if !self.autosave_timer.is_null() {
            ns::call0(self.autosave_timer, "invalidate");
            self.autosave_timer = objc::null();
        }
    }

    /// Recolore le texte. Sur un document long, seule la zone autour du curseur
    /// est retraitée pour garder la frappe fluide.
    pub fn apply_styles(&mut self) {
        self.styler.sync(&self.settings);
        let text = self.current_text();
        let length = text.chars().count();

        if !self.settings.live_markdown {
            self.styler.apply_plain(self.text_view, &text);
            self.last_len = length;
            return;
        }

        let big_change = length.abs_diff(self.last_len) > LOCAL_EDIT_MAX;
        if self.last_len > 0 && length > LOCAL_STYLE_THRESHOLD && !big_change {
            let offsets = markdown::utf16_offsets(&text);
            let selection = ns::selected_range(self.text_view);
            let caret = char_index_of_utf16(&offsets, selection.location);
            let chars: Vec<char> = text.chars().collect();
            let (first, last) = self.caret_window(&chars, caret);
            self.styler.apply_window(self.text_view, &text, first, last);
        } else {
            self.styler.apply(self.text_view, &text);
        }
        self.last_len = length;
    }

    /// Fenêtre de recoloration : deux lignes avant et deux lignes après le curseur.
    fn caret_window(&self, chars: &[char], caret: usize) -> (usize, usize) {
        let caret = caret.min(chars.len());
        let mut first = line_start(chars, caret);
        for _ in 0..2 {
            if first > 0 {
                first = line_start(chars, first - 1);
            }
        }
        let mut last = caret;
        let mut newlines = 0;
        while last < chars.len() && newlines < 2 {
            if chars[last] == '\n' {
                newlines += 1;
            }
            last += 1;
        }
        (first, last.max(first))
    }

    /// Recoloration complète (chargement, changement de réglages, action de menu).
    pub fn refresh(&mut self) {
        self.styler.sync(&self.settings);
        let text = self.current_text();
        if self.settings.live_markdown {
            self.styler.apply(self.text_view, &text);
        } else {
            self.styler.apply_plain(self.text_view, &text);
        }
        self.last_len = text.chars().count();
        self.styler.update_inset(self.text_view);
        self.update_chrome();
    }

    pub fn set_text(&mut self, text: &str) {
        ns::set_str(self.text_view, "setString:", text);
        self.refresh();
        ns::set_selected_range(self.text_view, NSRange::new(0, 0));
        ns::scroll_range_to_visible(self.text_view, NSRange::new(0, 0));
    }

    pub fn update_chrome(&mut self) {
        let text = self.current_text();
        let stats = stats::analyze(&text);
        let dirty = self.doc.is_dirty(&text);
        let name = self.doc.display_name();

        ns::set_str(self.window, "setTitle:", &name);
        ns::set_flag(self.window, "setDocumentEdited:", dirty);
        match &self.doc.path {
            Some(path) => ns::set_str(
                self.window,
                "setRepresentedFilename:",
                &path.to_string_lossy(),
            ),
            None => ns::set_str(self.window, "setRepresentedFilename:", ""),
        }

        if objc::responds_to(self.window, "setSubtitle:") {
            let state = if dirty {
                "Modifié"
            } else if self.doc.path.is_some() {
                "Enregistré"
            } else {
                "Brouillon"
            };
            let words = if stats.words == 0 {
                "Aucun mot".to_string()
            } else {
                stats.summary()
            };
            ns::set_str(self.window, "setSubtitle:", &format!("{words} · {state}"));
        }
    }

    pub fn on_text_change(&mut self) {
        self.apply_styles();
        self.update_chrome();
        self.schedule_autosave();
    }

    pub fn schedule_autosave(&mut self) {
        self.cancel_autosave();
        if !self.settings.autosave || self.doc.path.is_none() {
            return;
        }
        unsafe {
            let timer: Id = send5(
                class("NSTimer"),
                sel("scheduledTimerWithTimeInterval:target:selector:userInfo:repeats:"),
                2.5f64,
                self.delegate,
                sel("autosaveTimerFired:"),
                objc::null(),
                false,
            );
            self.autosave_timer = timer;
        }
    }

    /// Prépare une sauvegarde silencieuse : renvoie le chemin et le texte,
    /// le travail disque se fait ensuite hors du verrou.
    pub fn take_autosave_job(&mut self) -> Option<(PathBuf, String)> {
        self.cancel_autosave();
        let path = self.doc.path.clone()?;
        let text = self.current_text();
        if !self.doc.is_dirty(&text) {
            return None;
        }
        Some((path, text))
    }

    pub fn finish_autosave(&mut self, text: &str, success: bool) {
        if success {
            self.doc.saved = text.to_string();
        }
        self.update_chrome();
    }

    pub fn write_to(&mut self, path: &Path, text: &str) -> Result<(), String> {
        self.doc
            .save_as(path, text)
            .map_err(|err| format!("{err}"))?;
        self.refresh();
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Utilitaires
// ---------------------------------------------------------------------------

fn persist(settings: &Settings) {
    if let Err(err) = settings.save(&settings::config_path()) {
        eprintln!("[quill] préférences non enregistrées : {err}");
    }
}

fn char_index_of_utf16(offsets: &[usize], utf16: usize) -> usize {
    match offsets.binary_search(&utf16) {
        Ok(index) => index,
        Err(index) => index.saturating_sub(1),
    }
}

fn line_start(chars: &[char], index: usize) -> usize {
    chars[..index.min(chars.len())]
        .iter()
        .rposition(|&c| c == '\n')
        .map(|position| position + 1)
        .unwrap_or(0)
}

/// Remplacement de texte compatible avec l'annulation (⌘Z).
fn replace_range(text_view: Id, range: NSRange, new_text: &str) {
    unsafe {
        let allowed: bool = send2(
            text_view,
            sel("shouldChangeTextInRange:replacementString:"),
            range,
            ns::nsstr(new_text),
        );
        if !allowed {
            return;
        }
        let storage: Id = ns::get_id(text_view, "textStorage");
        let _: () = send2(
            storage,
            sel("replaceCharactersInRange:withString:"),
            range,
            ns::nsstr(new_text),
        );
        ns::call0(text_view, "didChangeText");
    }
}

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

/// Demande à l'utilisateur quoi faire des modifications non enregistrées.
/// Renvoie `true` si l'on peut continuer (fermeture, ouverture, nouveau…).
pub fn confirm_discard() -> bool {
    let (dirty, name) = with_app(|app| {
        let text = app.current_text();
        (app.doc.is_dirty(&text), app.doc.display_name())
    });
    if !dirty {
        return true;
    }

    let choice = ns::alert(
        &format!("Enregistrer les modifications apportées à « {name} » ?"),
        "Si vous ne les enregistrez pas, vos modifications seront perdues.",
        &["Enregistrer", "Ne pas enregistrer", "Annuler"],
    );

    match choice {
        0 => save_document(),
        1 => {
            with_app(|app| {
                let text = app.current_text();
                app.doc.saved = text;
                app.allow_terminate = true;
                app.update_chrome();
            });
            true
        }
        _ => false,
    }
}

pub fn new_document() {
    if !confirm_discard() {
        return;
    }
    with_app(|app| {
        app.doc = Document::with_saved_text("");
        app.cancel_autosave();
        app.allow_terminate = false;
        app.set_text("");
        window::focus(app.text_view);
    });
}

pub fn open_document() {
    if !confirm_discard() {
        return;
    }
    let directory = with_app(|app| app.doc.suggested_directory());
    let extensions = ["md", "markdown", "txt", "text", "mdx"];
    if let Some(path) = ns::choose_open_path(&extensions, Some(&directory)) {
        open_path(&path);
    }
}

pub fn open_path(path: &Path) {
    match Document::load(path) {
        Ok(opened) => {
            let text = opened.saved.clone();
            with_app(|app| {
                app.doc = opened;
                app.cancel_autosave();
                app.allow_terminate = false;
                app.set_text(&text);
                window::focus(app.text_view);
            });
        }
        Err(err) => {
            ns::alert(
                "Impossible d'ouvrir ce fichier",
                &format!("{err}\n\n{}", path.display()),
                &["OK"],
            );
        }
    }
}

fn write_and_report(path: &Path, text: &str) -> bool {
    match with_app(|app| app.write_to(path, text)) {
        Ok(()) => true,
        Err(err) => {
            ns::alert(
                "Impossible d'enregistrer le document",
                &format!("{err}\n\n{}", path.display()),
                &["OK"],
            );
            false
        }
    }
}

pub fn save_document() -> bool {
    let (path, text) = with_app(|app| (app.doc.path.clone(), app.current_text()));
    match path {
        Some(path) => write_and_report(&path, &text),
        None => save_document_as(),
    }
}

pub fn save_document_as() -> bool {
    let (text, name, directory) = with_app(|app| {
        (
            app.current_text(),
            app.doc.suggested_filename(),
            app.doc.suggested_directory(),
        )
    });
    match ns::choose_save_path(&name, doc::EXTENSION, &directory) {
        Some(path) => write_and_report(&path, &text),
        None => false,
    }
}

pub fn export_document() {
    let (text, name, directory, title) = with_app(|app| {
        let suggested = match &app.doc.path {
            Some(path) => {
                let mut name = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "document".to_string());
                name.push_str(".html");
                name
            }
            None => "Sans titre.html".to_string(),
        };
        (
            app.current_text(),
            suggested,
            app.doc.suggested_directory(),
            app.doc.display_name(),
        )
    });

    let Some(path) = ns::choose_save_path(&name, "html", &directory) else {
        return;
    };
    let html = markdown::to_html(&text, &title);
    if let Err(err) = doc::atomic_write(&path, &html) {
        ns::alert(
            "Export impossible",
            &format!("{err}\n\n{}", path.display()),
            &["OK"],
        );
    }
}

pub fn apply_heading(level: u8) {
    with_app(|app| {
        let text_view = app.text_view;
        let text = app.current_text();
        let chars: Vec<char> = text.chars().collect();
        let offsets = markdown::utf16_offsets(&text);
        let selection = ns::selected_range(text_view);
        let caret = char_index_of_utf16(&offsets, selection.location);
        let start = line_start(&chars, caret);

        let mut hashes = 0usize;
        while start + hashes < chars.len() && chars[start + hashes] == '#' && hashes < 6 {
            hashes += 1;
        }
        let mut prefix = hashes;
        if hashes > 0 && start + hashes < chars.len() && chars[start + hashes] == ' ' {
            prefix += 1;
        }

        let level = level.min(6);
        let toggling_off = (hashes as u8) == level || (level == 0 && hashes == 0);
        let new_prefix = if toggling_off || level == 0 {
            String::new()
        } else {
            format!("{} ", "#".repeat(level as usize))
        };

        let start16 = offsets[start];
        let end16 = offsets[start + prefix];
        if start16 == end16 && new_prefix.is_empty() {
            return;
        }

        replace_range(
            text_view,
            NSRange::new(start16, end16 - start16),
            &new_prefix,
        );
        let caret = start16 + new_prefix.encode_utf16().count();
        ns::set_selected_range(text_view, NSRange::new(caret, 0));
    });
}

pub fn toggle_emphasis(kind: usize) {
    with_app(|app| {
        let text_view = app.text_view;
        let text = app.current_text();
        let chars: Vec<char> = text.chars().collect();
        let offsets = markdown::utf16_offsets(&text);
        let selection = ns::selected_range(text_view);

        let marker = match kind {
            1 => "**",
            2 => "*",
            _ => "`",
        };
        let width = marker.chars().count();

        let start_char = char_index_of_utf16(&offsets, selection.location);
        let end_char = char_index_of_utf16(&offsets, selection.location + selection.length);
        let selected: String = chars[start_char..end_char].iter().collect();
        let selected16 = selected.encode_utf16().count();

        let before: String = if start_char >= width {
            chars[start_char - width..start_char].iter().collect()
        } else {
            String::new()
        };
        let after: String = if end_char + width <= chars.len() {
            chars[end_char..end_char + width].iter().collect()
        } else {
            String::new()
        };

        if !selected.is_empty() && before == marker && after == marker {
            let start16 = offsets[start_char - width];
            let end16 = offsets[end_char + width];
            replace_range(text_view, NSRange::new(start16, end16 - start16), &selected);
            ns::set_selected_range(text_view, NSRange::new(start16, selected16));
        } else if selected.is_empty() {
            let at = offsets[start_char];
            let inserted = format!("{marker}{marker}");
            replace_range(text_view, NSRange::new(at, 0), &inserted);
            let caret = at + marker.len();
            ns::set_selected_range(text_view, NSRange::new(caret, 0));
        } else {
            let start16 = offsets[start_char];
            let wrapped = format!("{marker}{selected}{marker}");
            replace_range(text_view, NSRange::new(start16, selection.length), &wrapped);
            ns::set_selected_range(text_view, NSRange::new(start16 + marker.len(), selected16));
        }
    });
}

pub fn change_font(direction: f64) {
    with_app(|app| {
        let changed = if direction > 0.0 {
            app.settings.increase_font()
        } else {
            app.settings.decrease_font()
        };
        if changed {
            app.styler.sync(&app.settings);
            app.refresh();
            persist(&app.settings);
        }
    });
}

pub fn reset_font_size() {
    with_app(|app| {
        app.settings.reset_font();
        app.styler.sync(&app.settings);
        app.refresh();
        persist(&app.settings);
    });
}

pub fn set_family(index: usize) {
    let family = match index {
        0 => Family::Serif,
        1 => Family::Sans,
        _ => Family::Mono,
    };
    with_app(|app| {
        app.settings.family = family;
        for (i, entry) in app.menu.family.iter().enumerate() {
            ns::set_int(*entry, "setState:", if i == index { 1 } else { 0 });
        }
        app.styler.sync(&app.settings);
        app.refresh();
        persist(&app.settings);
    });
}

pub fn set_appearance(index: usize) {
    let appearance = match index {
        0 => Appearance::System,
        1 => Appearance::Light,
        _ => Appearance::Dark,
    };
    with_app(|app| {
        app.settings.appearance = appearance;
        window::apply_appearance(app.app, appearance);
        for (i, entry) in app.menu.appearance.iter().enumerate() {
            ns::set_int(*entry, "setState:", if i == index { 1 } else { 0 });
        }
        app.refresh();
        ns::call0(app.window, "display");
        persist(&app.settings);
    });
}

pub fn toggle_smart_typography() {
    with_app(|app| {
        app.settings.smart_typography = !app.settings.smart_typography;
        window::configure_smart_typography(app.text_view, app.settings.smart_typography);
        ns::set_int(
            app.menu.smart_typography,
            "setState:",
            app.settings.smart_typography as isize,
        );
        persist(&app.settings);
    });
}

pub fn toggle_live_markdown() {
    with_app(|app| {
        app.settings.live_markdown = !app.settings.live_markdown;
        ns::set_int(
            app.menu.live_markdown,
            "setState:",
            app.settings.live_markdown as isize,
        );
        app.refresh();
        persist(&app.settings);
    });
}

pub fn toggle_autosave() {
    with_app(|app| {
        app.settings.autosave = !app.settings.autosave;
        ns::set_int(
            app.menu.autosave,
            "setState:",
            app.settings.autosave as isize,
        );
        if app.settings.autosave {
            app.schedule_autosave();
        } else {
            app.cancel_autosave();
        }
        persist(&app.settings);
    });
}

pub fn show_help() {
    let text = format!(
        "Quill {version}\n\
         \n\
         Écriture\n\
         ⌘N nouveau · ⌘O ouvrir · ⌘S enregistrer · ⇧⌘S enregistrer sous\n\
         ⇧⌘E exporter en HTML · ⌘W fermer\n\
         \n\
         Structure\n\
         ⌘1 ⌘2 ⌘3 titres 1 à 3 · ⌘0 corps de texte\n\
         ⌘B gras · ⌘I italique · ⌘K code\n\
         \n\
         Confort\n\
         ⌘= / ⌘- taille du texte · ⌥⌘0 taille par défaut\n\
         ⌥⌘M Markdown en direct · ⌥⌘T typographie intelligente\n\
         ⌥⌘A enregistrement automatique\n\
         ⌃⌘F plein écran · ⌘F rechercher\n\
         \n\
         Les documents sont de simples fichiers Markdown, lisibles par\n\
         n'importe quel autre éditeur.",
        version = env!("CARGO_PKG_VERSION")
    );
    ns::alert("Aide de Quill", &text, &["Fermer"]);
}

// ---------------------------------------------------------------------------
// Rappels Objective-C
// ---------------------------------------------------------------------------

extern "C" fn cb_text_did_change(_this: Id, _cmd: objc::Sel, _notification: Id) {
    let _pool = objc::Pool::new();
    objc::guard("textDidChange:", || with_app(|app| app.on_text_change()));
}

/// `application:openFile:` — double-clic sur un fichier dans le Finder.
extern "C" fn cb_open_file(_this: Id, _cmd: objc::Sel, _sender: Id, filename: Id) -> i8 {
    let _pool = objc::Pool::new();
    let mut opened = false;
    objc::guard("application:openFile:", || {
        let path = ns::string_from(filename);
        if !path.is_empty() && confirm_discard() {
            open_path(Path::new(&path));
            opened = true;
        }
    });
    if opened {
        1
    } else {
        0
    }
}

extern "C" fn cb_window_did_resize(_this: Id, _cmd: objc::Sel, _notification: Id) {
    let _pool = objc::Pool::new();
    objc::guard("windowDidResize:", || {
        with_app(|app| {
            app.styler.sync(&app.settings);
            app.styler.update_inset(app.text_view);
        })
    });
}

extern "C" fn cb_window_should_close(_this: Id, _cmd: objc::Sel, _window: Id) -> i8 {
    let _pool = objc::Pool::new();
    let mut allowed = false;
    objc::guard("windowShouldClose:", || {
        allowed = confirm_discard();
        if allowed {
            with_app(|app| app.cancel_autosave());
        }
    });
    if allowed {
        1
    } else {
        0
    }
}

extern "C" fn cb_should_terminate(_this: Id, _cmd: objc::Sel, _sender: Id) -> isize {
    let _pool = objc::Pool::new();
    let mut allowed = false;
    objc::guard("applicationShouldTerminate:", || {
        let already = with_app(|app| app.allow_terminate);
        allowed = already || confirm_discard();
        if allowed {
            with_app(|app| app.cancel_autosave());
        }
    });
    // NSApplicationTerminateReply : NSTerminateCancel = 0, NSTerminateNow = 1
    if allowed {
        1
    } else {
        0
    }
}

extern "C" fn cb_should_terminate_after_last_window(_this: Id, _cmd: objc::Sel, _sender: Id) -> i8 {
    let _pool = objc::Pool::new();
    1
}

/// Vérification de démarrage automatisable (utilisée par la CI) : appelée par
/// une minuterie une fois la boucle d'événements lancée. Écrit un rapport si
/// `QUILL_SMOKE_FILE` est défini et quitte l'application si `QUILL_SMOKE_EXIT`
/// l'est aussi.
extern "C" fn cb_smoke_check(_this: Id, _cmd: objc::Sel, _timer: Id) {
    let _pool = objc::Pool::new();
    objc::guard("smokeCheck:", || {
        let report = with_app(|app| {
            let text = app.current_text();
            let stats = stats::analyze(&text);
            let runs = markdown::styled_runs(&text).len();
            format!(
                "phase=alive\n\
                 window={}\n\
                 text_view={}\n\
                 title={:?}\n\
                 characters={}\n\
                 words={}\n\
                 styled_runs={}\n\
                 subtitle_supported={}\n\
                 appearance={}\n\
                 version={}\n",
                u8::from(!app.window.is_null()),
                u8::from(!app.text_view.is_null()),
                ns::get_str(app.window, "title"),
                stats.characters,
                stats.words,
                runs,
                u8::from(objc::responds_to(app.window, "setSubtitle:")),
                app.settings.appearance.as_str(),
                env!("CARGO_PKG_VERSION"),
            )
        });

        if let Some(path) = std::env::var_os("QUILL_SMOKE_FILE") {
            if let Err(err) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
                .and_then(|mut file| std::io::Write::write_all(&mut file, report.as_bytes()))
            {
                eprintln!("[quill] rapport de démarrage non écrit : {err}");
            }
            eprintln!("[quill] rapport de démarrage :\n{report}");
        }

        if std::env::var_os("QUILL_SMOKE_EXIT").is_some() {
            let app = with_app(|state| state.app);
            unsafe {
                let _: () = send1(app, sel("terminate:"), app);
            }
        }
    });
}

extern "C" fn cb_autosave_timer(_this: Id, _cmd: objc::Sel, _timer: Id) {
    let _pool = objc::Pool::new();
    objc::guard("autosaveTimerFired:", || {
        let job = with_app(|app| app.take_autosave_job());
        if let Some((path, text)) = job {
            let contents = doc::normalize_for_save(&text);
            let result = doc::atomic_write(&path, &contents);
            if let Err(err) = &result {
                eprintln!("[quill] enregistrement automatique impossible : {err}");
            }
            with_app(|app| app.finish_autosave(&text, result.is_ok()));
        }
    });
}

extern "C" fn cb_new_document(_this: Id, _cmd: objc::Sel, _sender: Id) {
    let _pool = objc::Pool::new();
    objc::guard("newDocument:", new_document);
}

extern "C" fn cb_open_document(_this: Id, _cmd: objc::Sel, _sender: Id) {
    let _pool = objc::Pool::new();
    objc::guard("openDocument:", open_document);
}

extern "C" fn cb_save_document(_this: Id, _cmd: objc::Sel, _sender: Id) {
    let _pool = objc::Pool::new();
    objc::guard("saveDocument:", || {
        save_document();
    });
}

extern "C" fn cb_save_document_as(_this: Id, _cmd: objc::Sel, _sender: Id) {
    let _pool = objc::Pool::new();
    objc::guard("saveDocumentAs:", || {
        save_document_as();
    });
}

extern "C" fn cb_export_document(_this: Id, _cmd: objc::Sel, _sender: Id) {
    let _pool = objc::Pool::new();
    objc::guard("exportDocument:", export_document);
}

extern "C" fn cb_show_about(_this: Id, _cmd: objc::Sel, _sender: Id) {
    let _pool = objc::Pool::new();
    objc::guard("showAbout:", ns::show_about_panel);
}

extern "C" fn cb_show_help(_this: Id, _cmd: objc::Sel, _sender: Id) {
    let _pool = objc::Pool::new();
    objc::guard("showHelp:", show_help);
}

extern "C" fn cb_increase_font(_this: Id, _cmd: objc::Sel, _sender: Id) {
    let _pool = objc::Pool::new();
    objc::guard("increaseFontSize:", || change_font(1.0));
}

extern "C" fn cb_decrease_font(_this: Id, _cmd: objc::Sel, _sender: Id) {
    let _pool = objc::Pool::new();
    objc::guard("decreaseFontSize:", || change_font(-1.0));
}

extern "C" fn cb_reset_font(_this: Id, _cmd: objc::Sel, _sender: Id) {
    let _pool = objc::Pool::new();
    objc::guard("resetFontSize:", reset_font_size);
}

extern "C" fn cb_toggle_smart(_this: Id, _cmd: objc::Sel, _sender: Id) {
    let _pool = objc::Pool::new();
    objc::guard("toggleSmartTypography:", toggle_smart_typography);
}

extern "C" fn cb_toggle_live(_this: Id, _cmd: objc::Sel, _sender: Id) {
    let _pool = objc::Pool::new();
    objc::guard("toggleLiveMarkdown:", toggle_live_markdown);
}

extern "C" fn cb_toggle_autosave(_this: Id, _cmd: objc::Sel, _sender: Id) {
    let _pool = objc::Pool::new();
    objc::guard("toggleAutosave:", toggle_autosave);
}

extern "C" fn cb_apply_heading(_this: Id, _cmd: objc::Sel, sender: Id) {
    let _pool = objc::Pool::new();
    objc::guard("applyHeading:", || {
        let level = ns::get_int(sender, "tag").clamp(0, 6) as u8;
        apply_heading(level);
    });
}

extern "C" fn cb_toggle_emphasis(_this: Id, _cmd: objc::Sel, sender: Id) {
    let _pool = objc::Pool::new();
    objc::guard("toggleEmphasis:", || {
        let kind = ns::get_int(sender, "tag").clamp(1, 3) as usize;
        toggle_emphasis(kind);
    });
}

extern "C" fn cb_set_family(_this: Id, _cmd: objc::Sel, sender: Id) {
    let _pool = objc::Pool::new();
    objc::guard("setFamily:", || {
        let index = ns::get_int(sender, "tag").clamp(0, 2) as usize;
        set_family(index);
    });
}

extern "C" fn cb_set_appearance(_this: Id, _cmd: objc::Sel, sender: Id) {
    let _pool = objc::Pool::new();
    objc::guard("setAppearance:", || {
        let index = ns::get_int(sender, "tag").clamp(0, 2) as usize;
        set_appearance(index);
    });
}

fn controller_class() -> Id {
    let methods: &[(&str, *const std::ffi::c_void, &str)] = &[
        (
            "textDidChange:",
            cb_text_did_change as *const std::ffi::c_void,
            "v@:@",
        ),
        (
            "windowDidResize:",
            cb_window_did_resize as *const std::ffi::c_void,
            "v@:@",
        ),
        (
            "windowShouldClose:",
            cb_window_should_close as *const std::ffi::c_void,
            "c@:@",
        ),
        (
            "applicationShouldTerminate:",
            cb_should_terminate as *const _,
            "q@:@",
        ),
        (
            "applicationShouldTerminateAfterLastWindowClosed:",
            cb_should_terminate_after_last_window as *const _,
            "c@:@",
        ),
        ("autosaveTimerFired:", cb_autosave_timer as *const _, "v@:@"),
        ("smokeCheck:", cb_smoke_check as *const _, "v@:@"),
        (
            "newDocument:",
            cb_new_document as *const std::ffi::c_void,
            "v@:@",
        ),
        (
            "openDocument:",
            cb_open_document as *const std::ffi::c_void,
            "v@:@",
        ),
        (
            "saveDocument:",
            cb_save_document as *const std::ffi::c_void,
            "v@:@",
        ),
        (
            "saveDocumentAs:",
            cb_save_document_as as *const std::ffi::c_void,
            "v@:@",
        ),
        (
            "exportDocument:",
            cb_export_document as *const std::ffi::c_void,
            "v@:@",
        ),
        (
            "showAbout:",
            cb_show_about as *const std::ffi::c_void,
            "v@:@",
        ),
        ("showHelp:", cb_show_help as *const std::ffi::c_void, "v@:@"),
        (
            "increaseFontSize:",
            cb_increase_font as *const std::ffi::c_void,
            "v@:@",
        ),
        (
            "decreaseFontSize:",
            cb_decrease_font as *const std::ffi::c_void,
            "v@:@",
        ),
        (
            "resetFontSize:",
            cb_reset_font as *const std::ffi::c_void,
            "v@:@",
        ),
        (
            "toggleSmartTypography:",
            cb_toggle_smart as *const _,
            "v@:@",
        ),
        (
            "toggleLiveMarkdown:",
            cb_toggle_live as *const std::ffi::c_void,
            "v@:@",
        ),
        (
            "toggleAutosave:",
            cb_toggle_autosave as *const std::ffi::c_void,
            "v@:@",
        ),
        (
            "applyHeading:",
            cb_apply_heading as *const std::ffi::c_void,
            "v@:@",
        ),
        (
            "toggleEmphasis:",
            cb_toggle_emphasis as *const std::ffi::c_void,
            "v@:@",
        ),
        (
            "setFamily:",
            cb_set_family as *const std::ffi::c_void,
            "v@:@",
        ),
        (
            "setAppearance:",
            cb_set_appearance as *const std::ffi::c_void,
            "v@:@",
        ),
    ];
    objc::register_class("QuillController", methods)
}

fn new_controller() -> Id {
    let cls = controller_class();
    let object: Id = unsafe { send0(cls, sel("new")) };
    objc::retain(object)
}

// ---------------------------------------------------------------------------
// Démarrage
// ---------------------------------------------------------------------------

/// Trace d'avancement utilisée par la vérification de démarrage de la CI : chaque
/// étape est ajoutée au fichier désigné par `QUILL_SMOKE_FILE`, ce qui permet de
/// savoir jusqu'où le démarrage est allé quand AppKit lève une exception.
pub fn smoke_mark(stage: &str) {
    if let Some(path) = std::env::var_os("QUILL_SMOKE_FILE") {
        use std::io::Write as _;
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            let _ = writeln!(file, "stage={stage}");
        }
    }
}

pub fn run(initial: Option<PathBuf>) {
    unsafe {
        let _pool = objc::Pool::new();

        if std::env::var_os("QUILL_SMOKE_FILE").is_some() {
            objc::install_exception_logger();
        }

        smoke_mark("1 sharedApplication");
        let app: Id = send0(class("NSApplication"), sel("sharedApplication"));
        smoke_mark("2 setActivationPolicy");
        let _: () = send1(app, sel("setActivationPolicy:"), 0isize); // Regular

        smoke_mark("3 new_controller");
        let delegate = new_controller();
        smoke_mark("4 setDelegate");
        let _: () = send1(app, sel("setDelegate:"), delegate);

        smoke_mark("5 settings");
        let settings = Settings::load(&settings::config_path());
        smoke_mark("6 menus");
        let menu = window::build_menus(app, delegate, &settings);
        smoke_mark("7 appearance");
        window::apply_appearance(app, settings.appearance);

        smoke_mark("8 window");
        let (window, scroll_view, text_view) = window::build_window();
        smoke_mark("9 typography");
        window::configure_smart_typography(text_view, settings.smart_typography);

        smoke_mark("10 styler");
        let mut styler = Styler::new(&settings);
        let base_font = styler.base_font();
        smoke_mark("11 setFont");
        ns::set_id(text_view, "setFont:", base_font);
        smoke_mark("12 update_inset");
        styler.update_inset(text_view);
        smoke_mark("13 document");

        let (mut document, mut contents, mut load_error) = (
            Document::with_saved_text(WELCOME),
            WELCOME.to_string(),
            None,
        );
        if let Some(path) = initial.as_deref() {
            match Document::load(path) {
                Ok(opened) => {
                    contents = opened.saved.clone();
                    document = opened;
                }
                Err(err) => load_error = Some(format!("{err}\n\n{}", path.display())),
            }
        }

        smoke_mark("14 install");
        install(App {
            app,
            delegate,
            window,
            scroll_view,
            text_view,
            doc: document,
            settings,
            styler,
            menu,
            autosave_timer: objc::null(),
            allow_terminate: false,
            last_len: 0,
        });

        // La fenêtre n'est branchée sur son délégué qu'ici : AppKit peut notifier
        // un redimensionnement dès la restauration de la taille, et nos
        // callbacks ont besoin de l'état.
        window::attach_controller(window, text_view, delegate);

        smoke_mark("15 set_text");
        with_app(|state| state.set_text(&contents));
        smoke_mark("16 update_chrome");
        with_app(|state| state.update_chrome());
        smoke_mark("17 finishLaunching-window");

        if let Some(message) = load_error {
            ns::alert("Impossible d'ouvrir ce fichier", &message, &["OK"]);
        }

        // Équivalent de ce que fait NSApplicationMain avant de lancer la boucle.
        // `-run` appelle `finishLaunching` de lui-même ; l'appel explicite peut
        // être désactivé pour le diagnostic (QUILL_NO_MANUAL_LAUNCH).
        if std::env::var("QUILL_NO_MANUAL_LAUNCH").as_deref() != Ok("1") {
            smoke_mark("18 finishLaunching");
            ns::call0(app, "finishLaunching");
        }
        smoke_mark("19 makeKeyAndOrderFront");
        let _: () = send1(window, sel("makeKeyAndOrderFront:"), objc::null());
        smoke_mark("20 activate");
        let _: () = send1(app, sel("activateIgnoringOtherApps:"), true);
        smoke_mark("21 focus");
        window::focus(text_view);
        smoke_mark("22 timer");

        if std::env::var_os("QUILL_SMOKE_FILE").is_some() {
            // Laisse à AppKit le temps de finir l'installation de la fenêtre.
            let _: Id = send5(
                class("NSTimer"),
                sel("scheduledTimerWithTimeInterval:target:selector:userInfo:repeats:"),
                1.5f64,
                delegate,
                sel("smokeCheck:"),
                objc::null(),
                false,
            );
        }

        let _: () = send0(app, sel("run"));
    }
}
