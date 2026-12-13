BINARY := pi-flow
INSTALL_DIR := $(HOME)/.local/bin

.PHONY: check test fmt clippy build install package clean

check: fmt clippy test

fmt:
	cargo fmt --check

clippy:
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
	mkdir -p dist
	tar -czf dist/$(BINARY)-$(shell uname -s | tr '[:upper:]' '[:lower:]')-$(shell uname -m).tar.gz -C target/release $(BINARY)
	shasum -a 256 dist/$(BINARY)-*.tar.gz > dist/SHA256SUMS

clean:
	cargo clean
