#!/usr/bin/env bash
#
# Construit Quill.app (bundle macOS) depuis les sources Rust.
#
#   ./scripts/bundle-macos.sh                 # architecture de la machine
#   ./scripts/bundle-macos.sh x86_64-apple-darwin   # force l'Intel
#
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

version="$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -n1)"
target="${1:-}"
binary_name="quill"
app="dist/Quill.app"

if [[ -n "$target" ]]; then
  echo "→ compilation pour la cible $target"
  cargo build --release --target "$target"
  bin_dir="target/$target/release"
  slug="$target"
else
  echo "→ compilation pour l'architecture de cette machine ($(uname -m))"
  cargo build --release
  bin_dir="target/release"
  slug="$(uname -m)"
fi

if [[ ! -x "$bin_dir/$binary_name" ]]; then
  echo "✗ binaire introuvable : $bin_dir/$binary_name" >&2
  exit 1
fi

echo "→ assemblage du bundle $app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

cp "$bin_dir/$binary_name" "$app/Contents/MacOS/$binary_name"
sed "s/__VERSION__/$version/g" scripts/Info.plist > "$app/Contents/Info.plist"
printf 'APPL????' > "$app/Contents/PkgInfo"

# Icône : conversion PNG → .icns si les outils Apple sont disponibles.
if [[ -f assets/icon.png ]] && command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
  work="$(mktemp -d)"
  iconset="$work/QuillIcon.iconset"
  mkdir -p "$iconset"
  for size in 16 32 128 256 512; do
    sips -z "$size" "$size" assets/icon.png --out "$iconset/icon_${size}x${size}.png" >/dev/null
    double=$((size * 2))
    sips -z "$double" "$double" assets/icon.png --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
  done
  if iconutil -c icns "$iconset" -o "$app/Contents/Resources/QuillIcon.icns" 2>/dev/null; then
    echo "→ icône générée"
  else
    echo "! iconutil a échoué, le bundle utilisera l'icône générique" >&2
  fi
  rm -rf "$work"
else
  echo "! assets/icon.png absent ou outils Apple indisponibles : icône générique" >&2
fi

# Signature ad-hoc : indispensable pour lancer l'app sur les Mac Intel récents
# sans avertissement de développeur non identifié.
if command -v codesign >/dev/null 2>&1; then
  codesign --force --sign - "$app" >/dev/null 2>&1 && echo "→ signature ad-hoc appliquée" \
    || echo "! signature ad-hoc impossible (l'app fonctionne quand même)" >&2
fi

archive="dist/Quill-$version-macos-$slug.zip"
rm -f "$archive"
if command -v ditto >/dev/null 2>&1; then
  ditto -c -k --keepParent "$app" "$archive"
else
  (cd dist && zip -qry "$(basename "$archive")" Quill.app)
fi

echo
echo "✓ $app"
echo "✓ $archive"
echo
echo "Lancement : open $app"
