.PHONY: help install lint fmt test build assets demo doctor clean

help:
	@echo "All_Crawler dev targets (Rust)"
	@echo "  make install   cargo build"
	@echo "  make lint      cargo fmt --check + clippy -D warnings + rustdoc -D warnings"
	@echo "  make fmt       cargo fmt (write mode)"
	@echo "  make test      cargo test (offline; live tests are --ignored)"
	@echo "  make build     cargo build --release"
	@echo "  make assets    re-render logo/social PNGs from the SVGs (resvg)"
	@echo "  make demo      offline parser demo from bundled fixtures"
	@echo "  make doctor    check Chrome / credentials readiness (no secrets printed)"
	@echo "  make clean     cargo clean"

install:
	cargo build

lint:
	cargo fmt --check
	cargo clippy --all-targets -- -D warnings
	RUSTDOCFLAGS="-D warnings" cargo doc --no-deps

fmt:
	cargo fmt

test:
	cargo test

build:
	cargo build --release

assets:
	cargo run --example render_assets

demo:
	cargo run -- demo

doctor:
	cargo run -- doctor

clean:
	cargo clean
