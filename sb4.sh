#!/bin/sh
# Linux: builds the tools when they are not built or are out of date, then runs `sb4` from this
# checkout with what it is given. `sh sb4.sh build` builds everything from extracted/; see README.md.
set -e
cd "$(dirname "$0")"
# Faceship needs Rust 1.99.1 or newer: older ones have compiler bugs that were fixed in point
# releases. A Rust that came with rustup is updated here (to the stable one, never nightly).
oldest=1.99.1
rust_ok() {
    have=$(cargo --version 2>/dev/null | cut -d' ' -f2 | cut -d- -f1)
    [ -n "$have" ] && [ "$(printf '%s\n%s\n' "$oldest" "$have" | sort -V | head -n 1)" = "$oldest" ]
}
if command -v cargo >/dev/null 2>&1 && ! rust_ok; then
    if command -v rustup >/dev/null 2>&1; then
        echo "Rust is older than $oldest: updating it (rustup update stable)."
        rustup update stable
    fi
    rust_ok || { echo "Faceship needs Rust $oldest or newer (the stable one): run 'rustup update stable' and 'rustup default stable', or install Rust from https://rustup.rs, then run this again." >&2; exit 1; }
fi
cargo build --release --quiet -p sb4
exec target/release/sb4 "$@"
