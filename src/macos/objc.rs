//! Accès minimal mais typé au runtime Objective-C.
//!
//! Quill n'utilise aucune caisse externe : ce module déclare directement
//! `libobjc` et fournit des enveloppes sûres côté types pour `objc_msgSend`.
//!
//! ABI : sur x86_64 (cible Intel), les structures de plus de 16 octets — comme
//! `NSRect` — sont renvoyées via un pointeur caché, ce qui impose
//! `objc_msgSend_stret`. On passe donc par `send_rect()` pour ces cas.

#![allow(non_snake_case)]

use std::ffi::{c_char, c_void, CString};
use std::mem;
use std::ptr;

pub type Id = *mut c_void;
pub type Sel = *const c_void;

#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_getName(selector: Sel) -> *const c_char;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_msgSend();
    #[cfg(target_arch = "x86_64")]
    fn objc_msgSend_stret();
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
    fn objc_allocateClassPair(superclass: Id, name: *const c_char, extra_bytes: usize) -> Id;
    fn objc_registerClassPair(cls: Id);
    fn class_addMethod(cls: Id, name: Sel, imp: *const c_void, types: *const c_char) -> bool;
    fn objc_setExceptionPreprocessor(preprocessor: Option<extern "C" fn(Id) -> Id>);
}

// ---------------------------------------------------------------------------
// Structures géométriques (Foundation / CoreGraphics)
// ---------------------------------------------------------------------------

pub type CGFloat = f64;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct NSPoint {
    pub x: CGFloat,
    pub y: CGFloat,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct NSSize {
    pub width: CGFloat,
    pub height: CGFloat,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct NSRect {
    pub origin: NSPoint,
    pub size: NSSize,
}

impl NSRect {
    pub const fn new(x: CGFloat, y: CGFloat, width: CGFloat, height: CGFloat) -> Self {
        NSRect {
            origin: NSPoint { x, y },
            size: NSSize { width, height },
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NSRange {
    pub location: usize,
    pub length: usize,
}

impl NSRange {
    pub const fn new(location: usize, length: usize) -> Self {
        NSRange { location, length }
    }
}

// ---------------------------------------------------------------------------
// Recherche de classes / sélecteurs
// ---------------------------------------------------------------------------

fn cstring(s: &str) -> CString {
    // Les noms de classes et de sélecteurs ne contiennent jamais d'octet nul ;
    // on nettoie par sécurité plutôt que de paniquer.
    CString::new(s.replace('\0', "")).unwrap_or_else(|_| CString::new("").unwrap())
}

pub fn class(name: &str) -> Id {
    let c = cstring(name);
    let id = unsafe { objc_getClass(c.as_ptr()) };
    debug_assert!(!id.is_null(), "classe Objective-C introuvable : {name}");
    id
}

pub fn class_exists(name: &str) -> bool {
    let c = cstring(name);
    !unsafe { objc_getClass(c.as_ptr()) }.is_null()
}

pub fn sel(name: &str) -> Sel {
    let c = cstring(name);
    unsafe { sel_registerName(c.as_ptr()) }
}

// ---------------------------------------------------------------------------
// Envoi de messages
// ---------------------------------------------------------------------------

/// Trace de diagnostic : désactivée sauf si `QUILL_SMOKE_FILE` est défini
/// (voir `app::smoke_mark`). Elle enregistre chaque sélecteur envoyé pour
/// savoir lequel lève une exception AppKit.
fn smoke_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("QUILL_SMOKE_FILE").is_some())
}

/// Trace sélecteur par sélecteur : très bavarde, réservée au diagnostic
/// (`QUILL_TRACE=1` en plus de `QUILL_SMOKE_FILE`).
fn trace_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("QUILL_TRACE").is_some())
}

fn trace_selector(selector: Sel) {
    if !trace_enabled() {
        return;
    }
    let raw = unsafe { sel_getName(selector) };
    let name = if raw.is_null() {
        "<sélecteur nul>".to_string()
    } else {
        unsafe { std::ffi::CStr::from_ptr(raw) }
            .to_string_lossy()
            .into_owned()
    };
    crate::macos::app::smoke_mark(&format!("send {name}"));
}

macro_rules! define_send {
    ($name:ident $(, $arg:ident : $ty:ident)*) => {
        /// Envoie un message Objective-C et renvoie `R`.
        #[allow(clippy::too_many_arguments)]
        #[inline]
        pub unsafe fn $name<R $(, $ty)*>(obj: Id, sel: Sel $(, $arg: $ty)*) -> R {
            trace_selector(sel);
            let f: extern "C" fn(Id, Sel $(, $ty)*) -> R =
                mem::transmute(objc_msgSend as *const ());
            f(obj, sel $(, $arg)*)
        }
    };
}

define_send!(send0);
define_send!(send1, a: A);
define_send!(send2, a: A, b: B);
define_send!(send3, a: A, b: B, c: C);
define_send!(send4, a: A, b: B, c: C, d: D);
define_send!(send5, a: A, b: B, c: C, d: D, e: E);
define_send!(send6, a: A, b: B, c: C, d: D, e: E, f: F);

/// Message dont la valeur de retour est une `NSRect` (32 octets).
pub unsafe fn send_rect0(obj: Id, sel: Sel) -> NSRect {
    trace_selector(sel);
    let mut out = mem::MaybeUninit::<NSRect>::uninit();
    #[cfg(target_arch = "x86_64")]
    {
        let f: extern "C" fn(*mut NSRect, Id, Sel) =
            mem::transmute(objc_msgSend_stret as *const ());
        f(out.as_mut_ptr(), obj, sel);
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let f: extern "C" fn(Id, Sel) -> NSRect = mem::transmute(objc_msgSend as *const ());
        out.write(f(obj, sel));
    }
    out.assume_init()
}

// ---------------------------------------------------------------------------
// Construction d'objets
// ---------------------------------------------------------------------------

/// `[[Classe alloc] init]`
pub fn new_object(class_name: &str) -> Id {
    unsafe {
        let cls = class(class_name);
        let obj: Id = send0(cls, sel("alloc"));
        send0(obj, sel("init"))
    }
}

/// `[[Classe alloc] initWith...]` : l'appelant fournit l'initialisation complète.
pub fn alloc(class_name: &str) -> Id {
    unsafe { send0::<Id>(class(class_name), sel("alloc")) }
}

/// Enregistre (une seule fois) une classe Objective-C héritant de `NSObject`.
pub fn register_class(name: &str, methods: &[(&str, *const c_void, &str)]) -> Id {
    if class_exists(name) {
        return class(name);
    }
    unsafe {
        let superclass = class("NSObject");
        let cname = cstring(name);
        let cls = objc_allocateClassPair(superclass, cname.as_ptr(), 0);
        assert!(!cls.is_null(), "impossible de créer la classe {name}");
        for (method, imp, types) in methods {
            let t = cstring(types);
            let added = class_addMethod(cls, sel(method), *imp, t.as_ptr());
            debug_assert!(added, "méthode {method} non ajoutée");
        }
        objc_registerClassPair(cls);
        cls
    }
}

// ---------------------------------------------------------------------------
// Compagnons
// ---------------------------------------------------------------------------

/// Bloc `@autoreleasepool { … }` sous forme RAII.
pub struct Pool(*mut c_void);

impl Pool {
    pub fn new() -> Self {
        Pool(unsafe { objc_autoreleasePoolPush() })
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        unsafe { objc_autoreleasePoolPop(self.0) }
    }
}

impl Default for Pool {
    fn default() -> Self {
        Pool::new()
    }
}

/// Empêche qu'une panique Rust traverse une frontière Objective-C (ce qui
/// ferait planter l'application sans explication).
pub fn guard(label: &'static str, f: impl FnOnce()) {
    if smoke_enabled() {
        crate::macos::app::smoke_mark(&format!("guard {label}"));
    }
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    if let Err(err) = result {
        let message = err
            .downcast_ref::<&str>()
            .map(|s| (*s).to_string())
            .or_else(|| err.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "panique inconnue".to_string());
        eprintln!("[quill] erreur interne dans {label} : {message}");
    }
}

/// Journalise le nom et la raison de chaque exception Objective-C levée.
///
/// AppKit abandonne le processus dès qu'une exception traverse une frame Rust ;
/// ce préprocesseur (branché sur le runtime) écrit au moins la cause sur la
/// sortie d'erreur, ce qui rend le diagnostic possible en intégration continue.
pub fn install_exception_logger() {
    unsafe { objc_setExceptionPreprocessor(Some(log_exception)) }
}

extern "C" fn log_exception(exception: Id) -> Id {
    // Aucune opération faillible ici : on ne doit pas paniquer dans un callback
    // du runtime.
    unsafe {
        let name = describe(exception, "name");
        let reason = describe(exception, "reason");
        eprintln!("[quill] exception Objective-C : {name} — {reason}");
    }
    exception
}

unsafe fn describe(obj: Id, selector: &str) -> String {
    if obj.is_null() {
        return String::from("<nul>");
    }
    let value: Id = send0(obj, sel(selector));
    if value.is_null() {
        return String::from("<nul>");
    }
    let utf8: *const c_char = send0(value, sel("UTF8String"));
    if utf8.is_null() {
        return String::from("<illisible>");
    }
    std::ffi::CStr::from_ptr(utf8)
        .to_string_lossy()
        .into_owned()
}

pub fn retain(obj: Id) -> Id {
    if obj.is_null() {
        return obj;
    }
    unsafe { send0(obj, sel("retain")) }
}

pub fn responds_to(obj: Id, selector: &str) -> bool {
    if obj.is_null() {
        return false;
    }
    let yes: i8 = unsafe { send1(obj, sel("respondsToSelector:"), sel(selector)) };
    yes != 0
}

pub fn null() -> Id {
    ptr::null_mut()
}

/// Utile pour les tests de vivacité : ne compile pas si `Id` change de taille.
const _: () = assert!(mem::size_of::<Id>() == mem::size_of::<usize>());
