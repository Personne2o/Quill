# Quill — éditeur d'écriture natif pour macOS (Intel), en Rust
#
#   make test    vérifie la logique + la couche AppKit (types)
#   make run     lance l'application en développement
#   make app     produit dist/Quill.app et une archive zip

VERSION := $(shell sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -n1)
ARCH    ?= x86_64-apple-darwin

.PHONY: all build run test check app arch clean fmt

all: test build

build:
	cargo build --release

run:
	cargo run

test:
	cargo test

check:
	cargo check --features ffi-check

# Version Intel explicite (à préférer pour distribuer sur Mac Intel).
arch:
	rustup target add $(ARCH) || true
	./scripts/bundle-macos.sh $(ARCH)

app:
	./scripts/bundle-macos.sh

fmt:
	cargo fmt

clean:
	cargo clean
	rm -rf dist
