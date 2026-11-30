# Quill

**Un éditeur d'écriture natif pour macOS (Intel), écrit en Rust — sans une seule dépendance.**

Quill parle directement à AppKit et Foundation par le runtime Objective-C : pas de
webview, pas de framework tiers, pas de `node_modules`. Le binaire fait quelques
centaines de kilooctets, démarre instantanément et ressemble à une vraie
application macOS parce qu'il en est une.

<p align="center">
  <img src="assets/icon.png" width="140" alt="Icône Quill">
</p>

## Ce que fait Quill

- **Écriture en Markdown, mise en forme en direct.** Les titres grossissent, le
  gras, l'italique, le `code`, les citations, les listes et les liens se colorent
  pendant la frappe. Les caractères de syntaxe restent visibles mais s'effacent
  visuellement : le fichier reste du Markdown pur, lisible partout.
- **Une colonne de lecture centrée** : la largeur de ligne reste confortable quelle
  que soit la taille de la fenêtre.
- **Compteur de mots en continu** dans le sous-titre de la fenêtre : mots, temps de
  lecture estimé (200 mots/minute) et état du document.
- **Enregistrement automatique** silencieux, plus l'écriture atomique sur disque
  (fichier temporaire + renommage : jamais de document à moitié écrit).
- **Export HTML autonome** avec un thème clair/sombre soigné, prêt à publier.
- **Annulation/rétablissement fiables** : la coloration ne pollue jamais l'historique.
- **Thème clair / sombre / système**, typographie intelligente (guillemets
  français, tirets cadratins) activable, trois familles de police (serif, sans-serif,
  monospace) et taille de texte réglable.
- **Fenêtre, menus, panneaux et alertes 100 % natifs** : barre de recherche
  d'AppKit (⌘F), vérification orthographique, proxy icon, point « modifié » dans
  le bouton de fermeture, plein écran.

## Construire

Prérequis : macOS (Intel pour la cible `x86_64-apple-darwin`) et Rust stable
installé via [rustup](https://rustup.rs). Aucune autre dépendance n'est
nécessaire : `cargo build` ne télécharge aucun crate.

```bash
# 1. Compiler et lancer en développement
cargo run

# 2. Vérifier la logique (fonctionne aussi sur Linux/CI)
cargo test

# 3. Produire Quill.app + une archive zip
./scripts/bundle-macos.sh
open dist/Quill.app
```

Sur un Mac Apple Silicon, pour produire malgré tout un binaire **Intel** :

```bash
rustup target add x86_64-apple-darwin
./scripts/bundle-macos.sh x86_64-apple-darwin   # ou : make arch
```

`make` résume tout : `make test`, `make run`, `make app`, `make arch`.

L'archive générée (`dist/Quill-<version>-macos-x86_64.zip`) contient un bundle
signé ad hoc : sur un Mac Intel récent, `Clic droit → Ouvrir` suffit pour lever
l'avertissement Gatekeeper la première fois.

## Utilisation

`quill [FICHIER.md]` — ou glissez un fichier Markdown sur l'application.

| Raccourci | Action |
| --- | --- |
| ⌘N / ⌘O | nouveau / ouvrir |
| ⌘S / ⇧⌘S | enregistrer / enregistrer sous |
| ⇧⌘E | exporter en HTML |
| ⌘1 ⌘2 ⌘3 / ⌘0 | titres 1-3 / corps de texte |
| ⌘B ⌘I ⌘K | gras / italique / code |
| ⌘= / ⌘- / ⌥⌘0 | taille du texte / taille par défaut |
| ⌥⌘M | Markdown en direct |
| ⌥⌘T | typographie intelligente |
| ⌥⌘A | enregistrement automatique |
| ⌃⌘F | plein écran |
| ⌘F / ⌘G / ⇧⌘G | rechercher / suivant / précédent |

Les préférences sont mémorisées dans
`~/Library/Application Support/Quill/settings.conf` (format `clé=valeur`, lisible
et modifiable à la main).

## Comment c'est fait

```
src/
├── main.rs          point d'entrée, arguments, aide
├── doc.rs           document : chemin, état modifié, écriture atomique
├── markdown.rs      analyse Markdown (plages stylées) + export HTML
├── settings.rs      préférences (fichier clé=valeur)
├── stats.rs         mots, caractères, temps de lecture
└── macos/
    ├── objc.rs      runtime Objective-C : classes, sélecteurs, objc_msgSend
    ├── ns.rs        enveloppes Foundation/AppKit (chaînes, couleurs, panneaux)
    ├── text.rs      application des styles Markdown à la NSTextStorage
    ├── window.rs    fenêtre, vue texte, barre de menus
    └── app.rs       état, actions du menu, rappels du délégué AppKit
```

Points notables :

- **Zéro crate.** `libobjc` est déclaré à la main (`objc_msgSend`,
  `objc_allocateClassPair`, `class_addMethod`…). Les appels sont typés par des
  fonctions génériques qui transmuent le pointeur de `objc_msgSend`.
- **ABI Intel prise en compte** : sur `x86_64`, les valeurs de retour de plus de
  16 octets (comme `NSRect`) passent par `objc_msgSend_stret` — c'est le rôle de
  `send_rect0()`.
- **Délégué écrit en Rust** : la classe `QuillController` est créée au démarrage,
  ses méthodes étant des fonctions `extern "C"` enregistrées à chaud.
- **Aucun interblocage** : l'état vit derrière un `Mutex`, mais aucun appel modal
  (alerte, panneau d'enregistrement) n'est fait en le tenant ; une panique dans un
  rappel Objective-C est rattrapée pour ne pas faire tomber l'application.

### Vérifier sans Mac

La couche AppKit peut être contrôlée depuis n'importe quelle machine :

```bash
cargo test                     # 36 tests de la logique
cargo check --features ffi-check   # type-check de la couche Objective-C
```

### Vérification automatique

Le workflow `.github/workflows/build.yml` s'exécute sur un runner macOS à chaque
poussée :

1. `cargo test` (36 tests) et `cargo check --features ffi-check` ;
2. compilation croisée vers `x86_64-apple-darwin`, fabrication du bundle, puis
   contrôle avec `lipo -info` — la CI échoue si le binaire publié n'est pas
   Intel ;
3. **test de démarrage réel** : l'application est lancée, doit ouvrir sa fenêtre,
   écrire son rapport de diagnostic puis quitter avec le code 0 (le binaire Intel
   est exécuté via Rosetta sur les runners Apple Silicon) ;
4. publication de `Quill-macos-x86_64.zip` et, sur un tag `v*`, de la release.

Les variables d'environnement suivantes servent à ce diagnostic (sans effet en
usage normal) :

| Variable | Effet |
| --- | --- |
| `QUILL_SMOKE_FILE` | écrit les étapes du démarrage puis un rapport (`phase=alive`, titre, nombre de segments stylés…) dans ce fichier |
| `QUILL_SMOKE_EXIT` | avec la précédente : quitte proprement dès le rapport écrit |
| `QUILL_NO_MANUAL_LAUNCH` | `1` : laisse `-[NSApplication run]` appeler `finishLaunching` |
| `QUILL_TRACE` | journalise chaque sélecteur Objective-C envoyé (très bavard) |

## Limites connues

- Quill est volontairement mono-fenêtre : un document à la fois (ouverture
  multiple possible via plusieurs instances).
- La coloration en direct s'arrête au-delà de 400 000 caractères pour préserver
  la réactivité de la frappe (le texte reste parfaitement éditable).
- L'export HTML gère le Markdown courant (titres, emphase, code, listes,
  citations, liens, règles) — pas encore les tableaux ni les images.
- Si AppKit lève une exception Objective-C, elle traverse une frame Rust et le
  processus s'arrête (Rust ne sait pas rattraper une exception étrangère). Le
  journal `QUILL_TRACE`/`QUILL_SMOKE_FILE` et le préprocesseur d'exceptions
  branché en mode diagnostic permettent de retrouver l'appel fautif — c'est
  ainsi qu'a été corrigée la création des minuteries.

## Licence

MIT © 2026 Personne2o
