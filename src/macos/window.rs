//! Construction du menu principal, de la fenêtre et de la vue texte.

#![allow(non_snake_case)]

use super::app::smoke_mark;
use super::ns;
use super::objc::{
    self, alloc, class, null, send0, send1, send2, send3, send4, Id, NSRect, NSSize,
};
use crate::settings::{Appearance, Family, Settings};

pub const MOD_COMMAND: usize = 1 << 20;
pub const MOD_SHIFT: usize = 1 << 17;
pub const MOD_OPTION: usize = 1 << 19;
pub const MOD_CONTROL: usize = 1 << 18;

const NS_WINDOW_STYLE_TITLED: usize = 1;
const NS_WINDOW_STYLE_CLOSABLE: usize = 2;
const NS_WINDOW_STYLE_MINIATURIZABLE: usize = 4;
const NS_WINDOW_STYLE_RESIZABLE: usize = 8;
const NS_BACKING_STORED: usize = 2;
const NS_NO_BORDER: usize = 0;
const NS_VIEW_WIDTH_SIZABLE: usize = 2;

/// Références aux éléments de menu dont l'état (coche) évolue.
pub struct MenuHandles {
    pub smart_typography: Id,
    pub live_markdown: Id,
    pub autosave: Id,
    pub appearance: [Id; 3],
    pub family: [Id; 3],
    pub window_menu: Id,
}

fn new_menu(title: &str) -> Id {
    unsafe {
        let menu = alloc("NSMenu");
        send1(menu, objc::sel("initWithTitle:"), ns::nsstr(title))
    }
}

fn push(menu: Id, item: Id) {
    if menu.is_null() || item.is_null() {
        return;
    }
    unsafe {
        let _: () = send1(menu, objc::sel("addItem:"), item);
    }
}

fn separator(menu: Id) {
    unsafe {
        let item: Id = send0(class("NSMenuItem"), objc::sel("separatorItem"));
        push(menu, item);
    }
}

fn item(title: &str, action: &str, key: &str, mask: Option<usize>, target: Id) -> Id {
    unsafe {
        let entry = alloc("NSMenuItem");
        let selector = if action.is_empty() {
            null()
        } else {
            objc::sel(action)
        };
        let entry: Id = send3(
            entry,
            objc::sel("initWithTitle:action:keyEquivalent:"),
            ns::nsstr(title),
            selector,
            ns::nsstr(key),
        );
        if !target.is_null() {
            let _: () = send1(entry, objc::sel("setTarget:"), target);
        }
        if let Some(mask) = mask {
            let _: () = send1(entry, objc::sel("setKeyEquivalentModifierMask:"), mask);
        }
        entry
    }
}

fn submenu(title: &str) -> Id {
    new_menu(title)
}

fn attach_submenu(menu: Id, title: &str, key: &str, target: Id, sub: Id) -> Id {
    let parent = item(title, "", key, None, target);
    unsafe {
        let _: () = send1(parent, objc::sel("setSubmenu:"), sub);
    }
    push(menu, parent);
    parent
}

/// Construit la barre de menus complète et renvoie les éléments à état.
pub fn build_menus(app: Id, delegate: Id, settings: &Settings) -> MenuHandles {
    smoke_mark("menus: main_menu");
    let main_menu = new_menu("MainMenu");
    let app_name = "Quill";

    // --- Menu application -------------------------------------------------
    smoke_mark("menus: app_menu");
    let app_menu = new_menu(app_name);
    push(
        app_menu,
        item("À propos de Quill", "showAbout:", "", None, delegate),
    );
    separator(app_menu);
    push(
        app_menu,
        item(
            "Aide de Quill",
            "showHelp:",
            "?",
            Some(MOD_COMMAND),
            delegate,
        ),
    );
    separator(app_menu);
    push(
        app_menu,
        item("Masquer Quill", "hide:", "h", Some(MOD_COMMAND), null()),
    );
    push(
        app_menu,
        item(
            "Masquer les autres",
            "hideOtherApplications:",
            "h",
            Some(MOD_COMMAND | MOD_OPTION),
            null(),
        ),
    );
    push(
        app_menu,
        item("Tout afficher", "unhideAllApplications:", "", None, null()),
    );
    separator(app_menu);
    push(
        app_menu,
        item(
            "Quitter Quill",
            "terminate:",
            "q",
            Some(MOD_COMMAND),
            null(),
        ),
    );
    let app_entry = item(app_name, "", "", None, null());
    unsafe {
        let _: () = send1(app_entry, objc::sel("setSubmenu:"), app_menu);
    }
    push(main_menu, app_entry);

    // --- Fichier ----------------------------------------------------------
    smoke_mark("menus: fichier");
    let file_menu = new_menu("Fichier");
    push(
        file_menu,
        item("Nouveau", "newDocument:", "n", Some(MOD_COMMAND), delegate),
    );
    push(
        file_menu,
        item("Ouvrir…", "openDocument:", "o", Some(MOD_COMMAND), delegate),
    );
    separator(file_menu);
    push(
        file_menu,
        item(
            "Enregistrer",
            "saveDocument:",
            "s",
            Some(MOD_COMMAND),
            delegate,
        ),
    );
    push(
        file_menu,
        item(
            "Enregistrer sous…",
            "saveDocumentAs:",
            "s",
            Some(MOD_COMMAND | MOD_SHIFT),
            delegate,
        ),
    );
    push(
        file_menu,
        item(
            "Exporter en HTML…",
            "exportDocument:",
            "e",
            Some(MOD_COMMAND | MOD_SHIFT),
            delegate,
        ),
    );
    separator(file_menu);
    push(
        file_menu,
        item("Fermer", "performClose:", "w", Some(MOD_COMMAND), null()),
    );
    attach_submenu(main_menu, "Fichier", "", delegate, file_menu);

    // --- Édition ----------------------------------------------------------
    smoke_mark("menus: edition");
    let edit_menu = new_menu("Édition");
    push(
        edit_menu,
        item("Annuler", "undo:", "z", Some(MOD_COMMAND), null()),
    );
    push(
        edit_menu,
        item(
            "Rétablir",
            "redo:",
            "z",
            Some(MOD_COMMAND | MOD_SHIFT),
            null(),
        ),
    );
    separator(edit_menu);
    push(
        edit_menu,
        item("Couper", "cut:", "x", Some(MOD_COMMAND), null()),
    );
    push(
        edit_menu,
        item("Copier", "copy:", "c", Some(MOD_COMMAND), null()),
    );
    push(
        edit_menu,
        item("Coller", "paste:", "v", Some(MOD_COMMAND), null()),
    );
    push(
        edit_menu,
        item(
            "Coller et adapter le style",
            "pasteAsPlainText:",
            "v",
            Some(MOD_COMMAND | MOD_SHIFT | MOD_OPTION),
            null(),
        ),
    );
    push(edit_menu, item("Supprimer", "delete:", "", None, null()));
    push(
        edit_menu,
        item(
            "Tout sélectionner",
            "selectAll:",
            "a",
            Some(MOD_COMMAND),
            null(),
        ),
    );
    separator(edit_menu);

    smoke_mark("menus: rechercher");
    let find_menu = submenu("Rechercher");
    let find_item = |title: &str, key: &str, mask: Option<usize>, tag: isize| {
        let entry = item(title, "performFindPanelAction:", key, mask, null());
        ns::set_int(entry, "setTag:", tag);
        entry
    };
    push(
        find_menu,
        find_item("Rechercher…", "f", Some(MOD_COMMAND), 1),
    );
    push(
        find_menu,
        find_item("Rechercher le suivant", "g", Some(MOD_COMMAND), 2),
    );
    push(
        find_menu,
        find_item(
            "Rechercher le précédent",
            "g",
            Some(MOD_COMMAND | MOD_SHIFT),
            3,
        ),
    );
    push(
        find_menu,
        find_item("Rechercher dans la sélection", "e", Some(MOD_COMMAND), 7),
    );
    attach_submenu(edit_menu, "Rechercher", "", null(), find_menu);

    smoke_mark("menus: orthographe");
    let spelling_menu = submenu("Orthographe");
    push(
        spelling_menu,
        item(
            "Vérifier pendant la frappe",
            "toggleContinuousSpellChecking:",
            ":",
            Some(MOD_COMMAND),
            null(),
        ),
    );
    push(
        spelling_menu,
        item(
            "Corriger automatiquement",
            "toggleAutomaticSpellingCorrection:",
            ";",
            Some(MOD_COMMAND),
            null(),
        ),
    );
    attach_submenu(edit_menu, "Orthographe", "", null(), spelling_menu);
    attach_submenu(main_menu, "Édition", "", null(), edit_menu);

    // --- Format -----------------------------------------------------------
    smoke_mark("menus: format");
    let format_menu = new_menu("Format");
    let heading = |title: &str, key: &str, mask: usize, level: isize| {
        let entry = item(title, "applyHeading:", key, Some(mask), delegate);
        ns::set_int(entry, "setTag:", level);
        entry
    };
    push(format_menu, heading("Titre 1", "1", MOD_COMMAND, 1));
    push(format_menu, heading("Titre 2", "2", MOD_COMMAND, 2));
    push(format_menu, heading("Titre 3", "3", MOD_COMMAND, 3));
    push(format_menu, heading("Corps de texte", "0", MOD_COMMAND, 0));
    separator(format_menu);
    let emphasis = |title: &str, key: &str, mask: usize, kind: isize| {
        let entry = item(title, "toggleEmphasis:", key, Some(mask), delegate);
        ns::set_int(entry, "setTag:", kind);
        entry
    };
    push(format_menu, emphasis("Gras", "b", MOD_COMMAND, 1));
    push(format_menu, emphasis("Italique", "i", MOD_COMMAND, 2));
    push(format_menu, emphasis("Code", "k", MOD_COMMAND, 3));
    separator(format_menu);

    smoke_mark("menus: police");
    let font_menu = submenu("Police");
    let mut family_items = [null(); 3];
    for (index, family) in [Family::Serif, Family::Sans, Family::Mono]
        .iter()
        .enumerate()
    {
        let entry = item(family.label(), "setFamily:", "", None, delegate);
        ns::set_int(entry, "setTag:", index as isize);
        ns::set_int(
            entry,
            "setState:",
            if *family == settings.family { 1 } else { 0 },
        );
        push(font_menu, entry);
        family_items[index] = entry;
    }
    attach_submenu(format_menu, "Police", "", delegate, font_menu);

    smoke_mark("menus: taille");
    let size_menu = submenu("Taille du texte");
    push(
        size_menu,
        item(
            "Plus grand",
            "increaseFontSize:",
            "=",
            Some(MOD_COMMAND),
            delegate,
        ),
    );
    push(
        size_menu,
        item(
            "Plus petit",
            "decreaseFontSize:",
            "-",
            Some(MOD_COMMAND),
            delegate,
        ),
    );
    push(
        size_menu,
        item(
            "Taille par défaut",
            "resetFontSize:",
            "0",
            Some(MOD_COMMAND | MOD_OPTION),
            delegate,
        ),
    );
    attach_submenu(format_menu, "Taille du texte", "", delegate, size_menu);
    separator(format_menu);

    let smart = item(
        "Typographie intelligente",
        "toggleSmartTypography:",
        "t",
        Some(MOD_COMMAND | MOD_OPTION),
        delegate,
    );
    ns::set_int(
        smart,
        "setState:",
        if settings.smart_typography { 1 } else { 0 },
    );
    push(format_menu, smart);

    let live = item(
        "Markdown en direct",
        "toggleLiveMarkdown:",
        "m",
        Some(MOD_COMMAND | MOD_OPTION),
        delegate,
    );
    ns::set_int(
        live,
        "setState:",
        if settings.live_markdown { 1 } else { 0 },
    );
    push(format_menu, live);
    attach_submenu(main_menu, "Format", "", null(), format_menu);

    // --- Présentation -----------------------------------------------------
    smoke_mark("menus: presentation");
    let view_menu = new_menu("Présentation");
    let appearance_menu = submenu("Apparence");
    let mut appearance_items = [null(); 3];
    for (index, appearance) in [Appearance::System, Appearance::Light, Appearance::Dark]
        .iter()
        .enumerate()
    {
        let entry = item(appearance.label(), "setAppearance:", "", None, delegate);
        ns::set_int(entry, "setTag:", index as isize);
        ns::set_int(
            entry,
            "setState:",
            if *appearance == settings.appearance {
                1
            } else {
                0
            },
        );
        push(appearance_menu, entry);
        appearance_items[index] = entry;
    }
    attach_submenu(view_menu, "Apparence", "", delegate, appearance_menu);
    separator(view_menu);

    let autosave = item(
        "Enregistrement automatique",
        "toggleAutosave:",
        "a",
        Some(MOD_COMMAND | MOD_OPTION),
        delegate,
    );
    ns::set_int(autosave, "setState:", if settings.autosave { 1 } else { 0 });
    push(view_menu, autosave);
    separator(view_menu);
    push(
        view_menu,
        item(
            "Plein écran",
            "toggleFullScreen:",
            "f",
            Some(MOD_COMMAND | MOD_CONTROL),
            null(),
        ),
    );
    attach_submenu(main_menu, "Présentation", "", null(), view_menu);

    // --- Fenêtre ----------------------------------------------------------
    smoke_mark("menus: fenetre");
    let window_menu = new_menu("Fenêtre");
    push(
        window_menu,
        item(
            "Réduire",
            "performMiniaturize:",
            "m",
            Some(MOD_COMMAND),
            null(),
        ),
    );
    push(window_menu, item("Zoom", "performZoom:", "", None, null()));
    separator(window_menu);
    push(
        window_menu,
        item(
            "Tout ramener au premier plan",
            "arrangeInFront:",
            "",
            None,
            null(),
        ),
    );
    attach_submenu(main_menu, "Fenêtre", "", null(), window_menu);

    // --- Aide -------------------------------------------------------------
    smoke_mark("menus: aide");
    let help_menu = new_menu("Aide");
    push(
        help_menu,
        item("Aide de Quill", "showHelp:", "", None, delegate),
    );
    attach_submenu(main_menu, "Aide", "", null(), help_menu);

    unsafe {
        let _: () = send1(app, objc::sel("setMainMenu:"), main_menu);
        let _: () = send1(app, objc::sel("setWindowsMenu:"), window_menu);
    }

    MenuHandles {
        smart_typography: smart,
        live_markdown: live,
        autosave,
        appearance: appearance_items,
        family: family_items,
        window_menu,
    }
}

/// Crée la fenêtre, la vue défilante et la vue texte.
pub fn build_window() -> (Id, Id, Id) {
    unsafe {
        smoke_mark("window: alloc");
        let window = alloc("NSWindow");
        let frame = NSRect::new(0.0, 0.0, 1060.0, 780.0);
        let window: Id = send4(
            window,
            objc::sel("initWithContentRect:styleMask:backing:defer:"),
            frame,
            NS_WINDOW_STYLE_TITLED
                | NS_WINDOW_STYLE_CLOSABLE
                | NS_WINDOW_STYLE_MINIATURIZABLE
                | NS_WINDOW_STYLE_RESIZABLE,
            NS_BACKING_STORED,
            false,
        );
        // On garde la fenêtre en vie même après fermeture : l'état de
        // l'application en détient la référence.
        send1::<(), bool>(window, objc::sel("setReleasedWhenClosed:"), false);
        ns::set_str(window, "setTitle:", "Quill");
        ns::set_size(
            window,
            "setMinSize:",
            NSSize {
                width: 620.0,
                height: 420.0,
            },
        );
        ns::set_id(window, "setBackgroundColor:", ns::text_background_color());

        smoke_mark("window: contentView");
        let content: Id = ns::get_id(window, "contentView");
        let bounds = ns::view_bounds(content);

        smoke_mark("window: scroll");
        let scroll = alloc("NSScrollView");
        let scroll: Id = send1(scroll, objc::sel("initWithFrame:"), bounds);
        ns::fill_superview(scroll);
        ns::set_flag(scroll, "setHasVerticalScroller:", true);
        ns::set_flag(scroll, "setAutohidesScrollers:", true);
        ns::set_flag(scroll, "setDrawsBackground:", false);
        ns::set_int(scroll, "setBorderType:", NS_NO_BORDER as isize);

        smoke_mark("window: layout-manager");
        let storage = objc::new_object("NSTextStorage");
        let layout = objc::new_object("NSLayoutManager");
        let container = alloc("NSTextContainer");
        let container: Id = send1(
            container,
            objc::sel("initWithContainerSize:"),
            NSSize {
                width: bounds.size.width,
                height: f32::MAX as f64,
            },
        );
        let _: () = send1(storage, objc::sel("addLayoutManager:"), layout);
        let _: () = send1(layout, objc::sel("addTextContainer:"), container);

        let text_view = alloc("NSTextView");
        let text_view: Id = send2(
            text_view,
            objc::sel("initWithFrame:textContainer:"),
            bounds,
            container,
        );

        ns::set_size(
            text_view,
            "setMinSize:",
            NSSize {
                width: 0.0,
                height: bounds.size.height,
            },
        );
        ns::set_size(
            text_view,
            "setMaxSize:",
            NSSize {
                width: f32::MAX as f64,
                height: f32::MAX as f64,
            },
        );
        ns::set_flag(text_view, "setVerticallyResizable:", true);
        ns::set_flag(text_view, "setHorizontallyResizable:", false);
        ns::set_int(
            text_view,
            "setAutoresizingMask:",
            NS_VIEW_WIDTH_SIZABLE as isize,
        );
        ns::set_size(
            container,
            "setContainerSize:",
            NSSize {
                width: bounds.size.width,
                height: f32::MAX as f64,
            },
        );
        ns::set_flag(container, "setWidthTracksTextView:", true);

        // Réglages d'édition
        ns::set_flag(text_view, "setRichText:", false);
        ns::set_flag(text_view, "setAllowsUndo:", true);
        ns::set_flag(text_view, "setUsesFindBar:", true);
        ns::set_flag(text_view, "setContinuousSpellCheckingEnabled:", true);
        ns::set_flag(text_view, "setSmartInsertDeleteEnabled:", true);
        ns::set_flag(text_view, "setDrawsBackground:", false);
        ns::set_flag(text_view, "setImportsGraphics:", false);
        if objc::responds_to(text_view, "setUsesAdaptiveColorMappingForDarkAppearance:") {
            ns::set_flag(
                text_view,
                "setUsesAdaptiveColorMappingForDarkAppearance:",
                true,
            );
        }
        ns::set_double(container, "setLineFragmentPadding:", 0.0);

        let _: () = send1(scroll, objc::sel("setDocumentView:"), text_view);
        let _: () = send1(content, objc::sel("addSubview:"), scroll);

        (window, scroll, text_view)
    }
}

/// Applique les réglages de typographie intelligente à la vue texte.
/// Branche la fenêtre et la zone de texte sur leur délégué, puis restaure la
/// taille mémorisée. À n'appeler qu'une fois l'état de l'application installé :
/// `setFrameAutosaveName:` peut, à lui seul, déclencher `windowDidResize:`
/// (AppKit restaure la dernière position et notifie aussitôt).
pub fn attach_controller(window: Id, text_view: Id, delegate: Id) {
    unsafe {
        smoke_mark("attach: delegue");
        ns::set_id(window, "setDelegate:", delegate);
        ns::set_id(text_view, "setDelegate:", delegate);

        smoke_mark("attach: taille memorisee");
        let restored: bool = send1(
            window,
            objc::sel("setFrameAutosaveName:"),
            ns::nsstr("QuillMainWindow"),
        );
        if !restored {
            ns::call0(window, "center");
        }
        smoke_mark("attach: fait");
    }
}

pub fn configure_smart_typography(text_view: Id, enabled: bool) {
    for selector in [
        "setAutomaticQuoteSubstitutionEnabled:",
        "setAutomaticDashSubstitutionEnabled:",
        "setAutomaticTextReplacementEnabled:",
    ] {
        if objc::responds_to(text_view, selector) {
            ns::set_flag(text_view, selector, enabled);
        }
    }
}

/// Applique un thème d'apparence (système, clair, sombre) à toute l'application.
pub fn apply_appearance(app: Id, appearance: Appearance) {
    let name = match appearance {
        Appearance::System => {
            ns::set_id(app, "setAppearance:", null());
            return;
        }
        Appearance::Light => "NSAppearanceNameAqua",
        Appearance::Dark => "NSAppearanceNameDarkAqua",
    };
    unsafe {
        let resolved: Id = send1(
            class("NSAppearance"),
            objc::sel("appearanceNamed:"),
            ns::nsstr(name),
        );
        if !resolved.is_null() {
            let _: () = send1(app, objc::sel("setAppearance:"), resolved);
        }
    }
}

pub fn focus(text_view: Id) {
    let window: Id = ns::get_id(text_view, "window");
    if !window.is_null() {
        unsafe {
            let _: bool = send1(window, objc::sel("makeFirstResponder:"), text_view);
        }
    }
}
