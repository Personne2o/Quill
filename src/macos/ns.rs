//! Petites enveloppes Foundation / AppKit : chaînes, couleurs, polices,
//! feuilles de dialogue et panneaux système.

#![allow(non_snake_case)]

use super::objc::{
    self, alloc, class, new_object, responds_to, send0, send1, send2, send_rect0, Id, NSRange,
    NSRect, NSSize, Sel,
};
use std::ffi::{c_char, CStr, CString};
use std::path::Path;

unsafe fn m0(obj: Id, name: &str) {
    let _: () = send0(obj, objc::sel(name));
}

unsafe fn m0r<R>(obj: Id, name: &str) -> R {
    send0(obj, objc::sel(name))
}

unsafe fn m1<A>(obj: Id, name: &str, a: A) {
    let _: () = send1(obj, objc::sel(name), a);
}

unsafe fn m1r<R, A>(obj: Id, name: &str, a: A) -> R {
    send1(obj, objc::sel(name), a)
}

/// Les envois passant par ce module sont défensifs : si un sélecteur n'existe
/// pas sur la version de macOS rencontrée, on journalise et on continue au lieu
/// de laisser AppKit lever une exception (qui tuerait l'application).
fn available(obj: Id, selector: &str) -> bool {
    if obj.is_null() {
        return false;
    }
    if objc::responds_to(obj, selector) {
        return true;
    }
    eprintln!("[quill] sélecteur indisponible, ignoré : {selector}");
    false
}

// Constantes AppKit utiles
pub const NS_MODAL_RESPONSE_OK: isize = 1;
pub const NS_ITALIC_FONT_MASK: usize = 1;
pub const NS_BOLD_FONT_MASK: usize = 2;

// Attributs de texte (symboles exportés par AppKit)
#[cfg_attr(target_os = "macos", link(name = "AppKit", kind = "framework"))]
#[cfg_attr(not(target_os = "macos"), link(name = "AppKit"))]
extern "C" {
    static NSFontAttributeName: Id;
    static NSForegroundColorAttributeName: Id;
    static NSBackgroundColorAttributeName: Id;
    static NSParagraphStyleAttributeName: Id;
    static NSUnderlineStyleAttributeName: Id;
}

#[allow(dead_code)]
pub fn attr_font() -> Id {
    unsafe { NSFontAttributeName }
}
pub fn attr_color() -> Id {
    unsafe { NSForegroundColorAttributeName }
}
pub fn attr_paragraph() -> Id {
    unsafe { NSParagraphStyleAttributeName }
}
pub fn attr_underline() -> Id {
    unsafe { NSUnderlineStyleAttributeName }
}
#[allow(dead_code)]
pub fn attr_background() -> Id {
    unsafe { NSBackgroundColorAttributeName }
}

// ---------------------------------------------------------------------------
// Chaînes
// ---------------------------------------------------------------------------

pub fn nsstr(value: &str) -> Id {
    let c = CString::new(value.replace('\0', "")).unwrap_or_else(|_| CString::new("").unwrap());
    unsafe {
        send1(
            class("NSString"),
            objc::sel("stringWithUTF8String:"),
            c.as_ptr(),
        )
    }
}

pub fn string_from(value: Id) -> String {
    if value.is_null() {
        return String::new();
    }
    unsafe {
        let ptr: *const c_char = send0(value, objc::sel("UTF8String"));
        if ptr.is_null() {
            String::new()
        } else {
            CStr::from_ptr(ptr).to_string_lossy().into_owned()
        }
    }
}

pub fn number(value: isize) -> Id {
    unsafe { send1(class("NSNumber"), objc::sel("numberWithInteger:"), value) }
}

pub fn array_of(items: &[Id]) -> Id {
    unsafe {
        send2(
            class("NSArray"),
            objc::sel("arrayWithObjects:count:"),
            items.as_ptr(),
            items.len(),
        )
    }
}

// ---------------------------------------------------------------------------
// Couleurs (sémantiques : elles s'adaptent seules au mode clair / sombre)
// ---------------------------------------------------------------------------

pub fn color(name: &str) -> Id {
    unsafe { send0(class("NSColor"), objc::sel(name)) }
}

pub fn label_color() -> Id {
    color("labelColor")
}
pub fn secondary_label_color() -> Id {
    color("secondaryLabelColor")
}
pub fn tertiary_label_color() -> Id {
    color("tertiaryLabelColor")
}
pub fn link_color() -> Id {
    if responds_to(class("NSColor"), "linkColor") {
        color("linkColor")
    } else {
        color("systemBlueColor")
    }
}
pub fn code_color() -> Id {
    color("systemPurpleColor")
}
pub fn text_background_color() -> Id {
    color("textBackgroundColor")
}

// ---------------------------------------------------------------------------
// Polices
// ---------------------------------------------------------------------------

pub fn font(names: &[&str], size: f64) -> Id {
    unsafe {
        for name in names {
            let f: Id = send2(
                class("NSFont"),
                objc::sel("fontWithName:size:"),
                nsstr(name),
                size,
            );
            if !f.is_null() {
                return f;
            }
        }
        send1(class("NSFont"), objc::sel("systemFontOfSize:"), size)
    }
}

/// Applique gras et/ou italique à une police existante.
pub fn font_with_traits(font: Id, bold: bool, italic: bool) -> Id {
    if font.is_null() || (!bold && !italic) {
        return font;
    }
    unsafe {
        let manager: Id = send0(class("NSFontManager"), objc::sel("sharedFontManager"));
        let mut current = font;
        if bold {
            let next: Id = send2(
                manager,
                objc::sel("convertFont:toHaveTrait:"),
                current,
                NS_BOLD_FONT_MASK,
            );
            if !next.is_null() {
                current = next;
            }
        }
        if italic {
            let next: Id = send2(
                manager,
                objc::sel("convertFont:toHaveTrait:"),
                current,
                NS_ITALIC_FONT_MASK,
            );
            if !next.is_null() {
                current = next;
            }
        }
        current
    }
}

pub fn paragraph_style(line_spacing: f64) -> Id {
    unsafe {
        let style: Id = send0(class("NSMutableParagraphStyle"), objc::sel("alloc"));
        let style: Id = send0(style, objc::sel("init"));
        m1(style, "setLineSpacing:", line_spacing);
        // Un peu d'air avant/après les paragraphes, agréable en écriture longue.
        style
    }
}

// ---------------------------------------------------------------------------
// Dictionnaires d'attributs
// ---------------------------------------------------------------------------

pub fn text_attributes(font: Id, foreground: Id, paragraph: Id) -> Id {
    unsafe {
        let dict = new_object("NSMutableDictionary");
        let _: () = send2(dict, objc::sel("setObject:forKey:"), font, attr_font());
        let _: () = send2(
            dict,
            objc::sel("setObject:forKey:"),
            foreground,
            attr_color(),
        );
        if !paragraph.is_null() {
            let _: () = send2(
                dict,
                objc::sel("setObject:forKey:"),
                paragraph,
                attr_paragraph(),
            );
        }
        dict
    }
}

pub fn set_object(dict: Id, value: Id, key: Id) {
    unsafe {
        let _: () = send2(dict, objc::sel("setObject:forKey:"), value, key);
    }
}

pub fn mutable_dict() -> Id {
    new_object("NSMutableDictionary")
}

// ---------------------------------------------------------------------------
// Vues et fenêtres
// ---------------------------------------------------------------------------

pub fn view_bounds(view: Id) -> NSRect {
    unsafe { send_rect0(view, objc::sel("bounds")) }
}

pub fn set_frame(view: Id, frame: NSRect) {
    unsafe { m1(view, "setFrame:", frame) }
}

/// Remplit la vue qui l'englobe (largeur + hauteur redimensionnables).
pub fn fill_superview(view: Id) {
    unsafe {
        let _: () = send1(view, objc::sel("setAutoresizingMask:"), 18usize); // width|height
    }
}

pub fn set_autoresizing(view: Id, mask: usize) {
    unsafe {
        let _: () = send1(view, objc::sel("setAutoresizingMask:"), mask);
    }
}

pub fn set_selected_range(text_view: Id, range: NSRange) {
    unsafe {
        let _: () = send1(text_view, objc::sel("setSelectedRange:"), range);
    }
}

pub fn selected_range(text_view: Id) -> NSRange {
    unsafe { send0(text_view, objc::sel("selectedRange")) }
}

pub fn scroll_range_to_visible(text_view: Id, range: NSRange) {
    unsafe {
        let _: () = send1(text_view, objc::sel("scrollRangeToVisible:"), range);
    }
}

// ---------------------------------------------------------------------------
// Dialogue et panneaux
// ---------------------------------------------------------------------------

/// Affiche une alerte modale et renvoie l'indice du bouton choisi (0 pour
/// le bouton par défaut).
pub fn alert(title: &str, message: &str, buttons: &[&str]) -> usize {
    unsafe {
        let alert = new_object("NSAlert");
        m1(alert, "setMessageText:", nsstr(title));
        if !message.is_empty() {
            m1(alert, "setInformativeText:", nsstr(message));
        }
        let _: () = send1(alert, objc::sel("setAlertStyle:"), 0isize);
        for button in buttons {
            let _: Id = send1(alert, objc::sel("addButtonWithTitle:"), nsstr(button));
        }
        let response: isize = send0(alert, objc::sel("runModal"));
        (response - 1000).max(0) as usize
    }
}

pub fn url_from_path(path: &Path) -> Id {
    unsafe {
        send1(
            class("NSURL"),
            objc::sel("fileURLWithPath:"),
            nsstr(&path.to_string_lossy()),
        )
    }
}

/// Ouvre le panneau « Enregistrer sous… » et renvoie le chemin choisi.
pub fn choose_save_path(
    name: &str,
    extension: &str,
    directory: &Path,
) -> Option<std::path::PathBuf> {
    unsafe {
        let panel: Id = send0(class("NSSavePanel"), objc::sel("savePanel"));
        if panel.is_null() {
            return None;
        }
        m1(panel, "setNameFieldStringValue:", nsstr(name));
        m1(panel, "setCanCreateDirectories:", true);
        m1(panel, "setExtensionHidden:", false);
        if responds_to(panel, "setAllowedFileTypes:") {
            m1(panel, "setAllowedFileTypes:", array_of(&[nsstr(extension)]));
        }
        if directory.is_dir() {
            m1(panel, "setDirectoryURL:", url_from_path(directory));
        }
        let response: isize = send0(panel, objc::sel("runModal"));
        if response != NS_MODAL_RESPONSE_OK {
            return None;
        }
        let url: Id = send0(panel, objc::sel("URL"));
        if url.is_null() {
            return None;
        }
        let path: Id = send0(url, objc::sel("path"));
        let path = string_from(path);
        if path.is_empty() {
            None
        } else {
            Some(std::path::PathBuf::from(path))
        }
    }
}

/// Ouvre le panneau « Ouvrir… » et renvoie le fichier choisi.
pub fn choose_open_path(
    extensions: &[&str],
    directory: Option<&Path>,
) -> Option<std::path::PathBuf> {
    unsafe {
        let panel: Id = send0(class("NSOpenPanel"), objc::sel("openPanel"));
        if panel.is_null() {
            return None;
        }
        m1(panel, "setCanChooseFiles:", true);
        m1(panel, "setCanChooseDirectories:", false);
        m1(panel, "setAllowsMultipleSelection:", false);
        m1(panel, "setResolvesAliases:", true);
        if responds_to(panel, "setAllowedFileTypes:") {
            let items: Vec<Id> = extensions.iter().map(|e| nsstr(e)).collect();
            m1(panel, "setAllowedFileTypes:", array_of(&items));
        }
        if let Some(dir) = directory {
            if dir.is_dir() {
                m1(panel, "setDirectoryURL:", url_from_path(dir));
            }
        }
        let response: isize = send0(panel, objc::sel("runModal"));
        if response != NS_MODAL_RESPONSE_OK {
            return None;
        }
        let url: Id = send0(panel, objc::sel("URL"));
        if url.is_null() {
            return None;
        }
        let path: Id = send0(url, objc::sel("path"));
        let path = string_from(path);
        if path.is_empty() {
            None
        } else {
            Some(std::path::PathBuf::from(path))
        }
    }
}

/// Affiche le panneau standard « À propos ».
pub fn show_about_panel() {
    unsafe {
        let app: Id = send0(class("NSApplication"), objc::sel("sharedApplication"));
        m1(app, "orderFrontStandardAboutPanel:", app);
    }
}

#[cfg_attr(target_os = "macos", link(name = "AppKit", kind = "framework"))]
#[cfg_attr(not(target_os = "macos"), link(name = "AppKit"))]
extern "C" {
    fn NSBeep();
}

pub fn beep() {
    unsafe { NSBeep() }
}

/// `-compare:`-free utilitaire : applique un booléen Objective-C.
pub fn set_flag(obj: Id, selector: &str, value: bool) {
    if !available(obj, selector) {
        return;
    }
    unsafe { m1(obj, selector, value) }
}

pub fn get_flag(obj: Id, selector: &str) -> bool {
    // `BOOL` vaut 0 ou 1 : on lit un octet et on compare, plutôt que de
    // convertir directement en `bool`.
    unsafe { m0r::<i8>(obj, selector) != 0 }
}

pub fn set_int(obj: Id, selector: &str, value: isize) {
    if !available(obj, selector) {
        return;
    }
    unsafe { m1(obj, selector, value) }
}

pub fn get_int(obj: Id, selector: &str) -> isize {
    unsafe { m0r::<isize>(obj, selector) }
}

pub fn set_size(obj: Id, selector: &str, value: NSSize) {
    if !available(obj, selector) {
        return;
    }
    unsafe { m1(obj, selector, value) }
}

pub fn set_rect(obj: Id, selector: &str, value: NSRect) {
    if !available(obj, selector) {
        return;
    }
    unsafe { m1(obj, selector, value) }
}

pub fn set_range(obj: Id, selector: &str, value: NSRange) {
    if !available(obj, selector) {
        return;
    }
    unsafe { m1(obj, selector, value) }
}

pub fn set_double(obj: Id, selector: &str, value: f64) {
    if !available(obj, selector) {
        return;
    }
    unsafe { m1(obj, selector, value) }
}

pub fn set_id(obj: Id, selector: &str, value: Id) {
    if !available(obj, selector) {
        return;
    }
    unsafe { m1(obj, selector, value) }
}

pub fn get_id(obj: Id, selector: &str) -> Id {
    unsafe { m0r::<Id>(obj, selector) }
}

pub fn set_str(obj: Id, selector: &str, value: &str) {
    if !available(obj, selector) {
        return;
    }
    unsafe { m1(obj, selector, nsstr(value)) }
}

pub fn get_str(obj: Id, selector: &str) -> String {
    string_from(get_id(obj, selector))
}

pub fn call0(obj: Id, selector: &str) {
    if !available(obj, selector) {
        return;
    }
    unsafe { m0(obj, selector) }
}

pub fn selector(name: &str) -> Sel {
    objc::sel(name)
}

pub fn alloc_object(class_name: &str) -> Id {
    alloc(class_name)
}
