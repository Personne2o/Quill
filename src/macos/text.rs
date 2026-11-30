//! Coloration « Markdown en direct » : conversion des plages produites par
//! `crate::markdown` en attributs AppKit appliqués à la `NSTextStorage`.

#![allow(non_snake_case)]

use super::ns;
use super::objc::{self, send0, send2, Id, NSRange, NSSize};
use crate::markdown::{self, LIVE_STYLE_LIMIT};
use crate::settings::{Family, Settings};
use std::collections::HashMap;

const SERIF_NAMES: &[&str] = &[
    "New York",
    "Iowan Old Style",
    "Charter",
    "Georgia",
    "Times New Roman",
];
const SANS_NAMES: &[&str] = &["SF Pro Text", "Helvetica Neue", "Lucida Grande", "Arial"];
const MONO_NAMES: &[&str] = &["SF Mono", "Menlo", "Monaco", "Courier New"];

pub fn family_names(family: Family) -> &'static [&'static str] {
    match family {
        Family::Serif => SERIF_NAMES,
        Family::Sans => SANS_NAMES,
        Family::Mono => MONO_NAMES,
    }
}

fn heading_scale(level: u8) -> f64 {
    match level {
        1 => 1.78,
        2 => 1.45,
        3 => 1.24,
        4 => 1.12,
        5 => 1.03,
        _ => 0.96,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Ink {
    Text,
    Marker,
    Quote,
    Code,
    Link,
    Url,
}

impl Ink {
    fn of(style: &markdown::RunStyle) -> Ink {
        if style.marker {
            Ink::Marker
        } else if style.url {
            Ink::Url
        } else if style.link {
            Ink::Link
        } else if style.mono {
            Ink::Code
        } else if style.quote {
            Ink::Quote
        } else {
            Ink::Text
        }
    }

    fn color(self) -> Id {
        match self {
            Ink::Text => ns::label_color(),
            Ink::Marker => ns::tertiary_label_color(),
            Ink::Quote => ns::secondary_label_color(),
            Ink::Code => ns::code_color(),
            Ink::Link => ns::link_color(),
            Ink::Url => ns::secondary_label_color(),
        }
    }
}

#[derive(PartialEq)]
struct StyleKey {
    size_tenths: u32,
    family: u8,
    measure: u32,
}

pub struct Styler {
    size: f64,
    family: Family,
    measure: f64,
    key: StyleKey,
    fonts: HashMap<(u32, bool, bool, bool), Id>,
    dicts: HashMap<(u32, bool, bool, bool, u8), Id>,
    paragraph: Id,
    typing: Id,
}

impl Styler {
    pub fn new(settings: &Settings) -> Styler {
        let key = StyleKey {
            size_tenths: (settings.font_size * 10.0) as u32,
            family: settings.family as u8,
            measure: settings.measure as u32,
        };
        let mut styler = Styler {
            size: settings.font_size,
            family: settings.family,
            measure: settings.measure,
            key,
            fonts: HashMap::new(),
            dicts: HashMap::new(),
            paragraph: objc::null(),
            typing: objc::null(),
        };
        styler.refresh_paragraph();
        styler
    }

    /// Reprend les réglages courants et vide les caches si nécessaire.
    pub fn sync(&mut self, settings: &Settings) {
        let key = StyleKey {
            size_tenths: (settings.font_size * 10.0) as u32,
            family: settings.family as u8,
            measure: settings.measure as u32,
        };
        if key != self.key {
            self.key = key;
            self.size = settings.font_size;
            self.family = settings.family;
            self.measure = settings.measure;
            self.fonts.clear();
            self.dicts.clear();
            self.refresh_paragraph();
        }
    }

    fn refresh_paragraph(&mut self) {
        self.paragraph = ns::paragraph_style(self.size * 0.34);
        self.typing = objc::null();
    }

    fn font(&mut self, size: f64, mono: bool, bold: bool, italic: bool) -> Id {
        let key = ((size * 10.0).round() as u32, mono, bold, italic);
        if let Some(font) = self.fonts.get(&key) {
            return *font;
        }
        let names = if mono {
            MONO_NAMES
        } else {
            family_names(self.family)
        };
        let base = ns::font(names, size);
        let font = ns::font_with_traits(base, bold, italic);
        // Les polices renvoyées sont autorelease : on les retient avant de les
        // garder dans le cache, sinon elles disparaîtraient au prochain pool.
        let font = objc::retain(font);
        self.fonts.insert(key, font);
        font
    }

    fn attributes(&mut self, style: &markdown::RunStyle) -> Id {
        let mono = style.mono;
        let bold = style.bold && !style.marker;
        let italic = style.italic && !style.marker;
        let mut size = self.size;
        if style.heading > 0 {
            size *= heading_scale(style.heading);
        }
        if style.url {
            size *= 0.88;
        } else if mono && style.heading == 0 {
            size *= 0.94;
        }
        let ink = Ink::of(style);
        let key = ((size * 10.0).round() as u32, mono, bold, italic, ink as u8);
        if let Some(dict) = self.dicts.get(&key) {
            return *dict;
        }
        let font = self.font(size, mono, bold, italic);
        let color = ink.color();
        let dict = ns::text_attributes(font, color, self.paragraph);
        if style.link {
            ns::set_object(dict, ns::number(1), ns::attr_underline());
        }
        let dict = objc::retain(dict);
        self.dicts.insert(key, dict);
        dict
    }

    fn base_attributes(&mut self) -> Id {
        let style = markdown::RunStyle::default();
        self.attributes(&style)
    }

    fn typing_attributes(&mut self) -> Id {
        if !self.typing.is_null() {
            return self.typing;
        }
        let font = self.font(self.size, false, false, false);
        let dict = ns::text_attributes(font, ns::label_color(), self.paragraph);
        self.typing = objc::retain(dict);
        self.typing
    }

    /// Recolore uniquement une fenêtre de caractères `[first, last)`.
    ///
    /// Utilisé pendant la frappe sur les documents longs : le coût dominant
    /// n'est pas l'analyse (quelques millisecondes) mais le nombre d'appels
    /// `setAttributes:range:` envoyés à AppKit.
    pub fn apply_window(&mut self, text_view: Id, text: &str, first: usize, last: usize) {
        self.restyle(text_view, text, Some((first, last)));
    }

    /// Applique la coloration Markdown complète.
    pub fn apply(&mut self, text_view: Id, text: &str) {
        self.restyle(text_view, text, None);
    }

    fn restyle(&mut self, text_view: Id, text: &str, window: Option<(usize, usize)>) {
        if text.chars().count() > LIVE_STYLE_LIMIT {
            self.apply_plain(text_view, text);
            return;
        }
        if objc::responds_to(text_view, "hasMarkedText") && ns::get_flag(text_view, "hasMarkedText")
        {
            // Composition IME en cours : ne pas toucher aux attributs.
            return;
        }

        let offsets = markdown::utf16_offsets(text);
        let total = *offsets.last().unwrap_or(&0);
        let runs = markdown::styled_runs(text);

        let storage: Id = ns::get_id(text_view, "textStorage");
        let undo: Id = ns::get_id(text_view, "undoManager");
        let can_group = !undo.is_null() && objc::responds_to(undo, "disableUndoRegistration");

        unsafe {
            if can_group {
                ns::call0(undo, "disableUndoRegistration");
            }
            let _: () = send0(storage, objc::sel("beginEditing"));
            if total > 0 {
                if runs.is_empty() {
                    let base = self.base_attributes();
                    let _: () = send2(
                        storage,
                        objc::sel("setAttributes:range:"),
                        base,
                        NSRange::new(0, total),
                    );
                }
                for run in runs {
                    let (first_char, last_char) = match window {
                        Some((a, b)) => (
                            run.start.max(a.min(offsets.len() - 1)),
                            run.end.min(b.min(offsets.len() - 1)),
                        ),
                        None => (run.start, run.end),
                    };
                    if last_char <= first_char {
                        continue;
                    }
                    let start = offsets[first_char];
                    let end = offsets[last_char];
                    if end <= start {
                        continue;
                    }
                    let attributes = self.attributes(&run.style);
                    let _: () = send2(
                        storage,
                        objc::sel("setAttributes:range:"),
                        attributes,
                        NSRange::new(start, end - start),
                    );
                }
            }
            let _: () = send0(storage, objc::sel("endEditing"));
            if can_group {
                ns::call0(undo, "enableUndoRegistration");
            }
        }

        let typing = self.typing_attributes();
        ns::set_id(text_view, "setTypingAttributes:", typing);
    }

    /// Texte uniforme (Markdown en direct désactivé, ou document très long).
    pub fn apply_plain(&mut self, text_view: Id, text: &str) {
        let total = text.encode_utf16().count();
        let storage: Id = ns::get_id(text_view, "textStorage");
        let undo: Id = ns::get_id(text_view, "undoManager");
        let can_group = !undo.is_null() && objc::responds_to(undo, "disableUndoRegistration");
        unsafe {
            if can_group {
                ns::call0(undo, "disableUndoRegistration");
            }
            let _: () = send0(storage, objc::sel("beginEditing"));
            if total > 0 {
                let base = self.base_attributes();
                let _: () = send2(
                    storage,
                    objc::sel("setAttributes:range:"),
                    base,
                    NSRange::new(0, total),
                );
            }
            let _: () = send0(storage, objc::sel("endEditing"));
            if can_group {
                ns::call0(undo, "enableUndoRegistration");
            }
        }
        let typing = self.typing_attributes();
        ns::set_id(text_view, "setTypingAttributes:", typing);
    }

    /// Garde une colonne de lecture confortable en centrant le bloc de texte.
    pub fn update_inset(&self, text_view: Id) {
        let width = ns::view_bounds(ns::get_id(text_view, "enclosingScrollView"))
            .size
            .width;
        let width = if width > 0.0 {
            width
        } else {
            self.measure + 96.0
        };
        let horizontal = ((width - self.measure) / 2.0).max(34.0);
        ns::set_size(
            text_view,
            "setTextContainerInset:",
            NSSize {
                width: horizontal,
                height: 28.0,
            },
        );
    }

    /// Police de base, utile pour les réglages de la `NSTextView`.
    pub fn base_font(&mut self) -> Id {
        self.font(self.size, false, false, false)
    }
}
