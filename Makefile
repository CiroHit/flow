BINARY      := pi-flow
INSTALL_DIR := $(HOME)/.local/bin
VERSION     := $(shell grep -m1 '^version' Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/')
OS          := $(shell uname -s | tr '[:upper:]' '[:lower:]')
ARCH        := $(shell uname -m)
PKG         := $(BINARY)-v$(VERSION)-$(OS)-$(ARCH)

.PHONY: help version check test lint fmt build install package clean \
	bump-patch bump-minor bump-major bump-auto release-dry-run \
	release-patch release-minor release-major release-auto

help:
	@echo "$(BINARY) v$(VERSION) — Available targets:"
	@echo "  make version          Print current Semantic Version"
	@echo "  make check            Run fmt + lint + test"
	@echo "  make build            Compile release binary (target/release/$(BINARY))"
	@echo "  make install          Build release binary and install to $(INSTALL_DIR)/$(BINARY)"
	@echo "  make package          Create dist/$(PKG).tar.gz + .sha256"
	@echo "  make release-dry-run  Preview next SemVer bump from Conventional Commits"
	@echo "  make release-patch    Check + SemVer patch bump, commit & tag"
	@echo "  make release-minor    Check + SemVer minor bump, commit & tag"
	@echo "  make release-major    Check + SemVer major bump, commit & tag"
	@echo "  make release-auto     Check + SemVer bump from Conventional Commits, commit & tag"
	@echo "  make clean            Remove target/ and dist/"

version:
	@echo "$(VERSION)"

check: fmt lint test

fmt:
	cargo fmt --check

lint:
	cargo clippy --all-targets -- -D warnings

test:
	cargo test

build:
	cargo build --release

install: build
	mkdir -p $(INSTALL_DIR)
	rm -f $(INSTALL_DIR)/$(BINARY)
	cp target/release/$(BINARY) $(INSTALL_DIR)/$(BINARY)
	chmod +x $(INSTALL_DIR)/$(BINARY)

package: build
	@mkdir -p "dist/$(PKG)"
	@cp target/release/$(BINARY) README.md CHANGELOG.md "dist/$(PKG)/"
	@tar -czf "dist/$(PKG).tar.gz" -C dist "$(PKG)"
	@if command -v sha256sum >/dev/null 2>&1; then \
		sha256sum "dist/$(PKG).tar.gz" > "dist/$(PKG).tar.gz.sha256"; \
	else \
		shasum -a 256 "dist/$(PKG).tar.gz" > "dist/$(PKG).tar.gz.sha256"; \
	fi
	@echo "Packaged: dist/$(PKG).tar.gz"

clean:
	cargo clean
	rm -rf dist

bump-patch bump-minor bump-major bump-auto: bump-%:
	python3 scripts/bump-version.py $*

release-dry-run:
	python3 scripts/bump-version.py auto --dry-run

release-patch release-minor release-major release-auto: release-%: check
	python3 scripts/bump-version.py $*
	@ver=$$(grep -m1 '^version' Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/'); \
	git add Cargo.toml Cargo.lock CHANGELOG.md && \
	git commit -m "chore(release): v$$ver" && \
	git tag "v$$ver" && \
	echo "Tagged v$$ver. Run: git push origin main --follow-tags"
