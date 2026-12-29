#!/usr/bin/env bash
# Run formatting, lint and tests.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

if [ -f "$HOME/.cargo/env" ]; then
    # shellcheck disable=SC1091
    source "$HOME/.cargo/env"
fi

if ! command -v cargo >/dev/null 2>&1; then
    echo "cargo не найден. Поставь Rust: https://rustup.rs"
    exit 1
fi

echo "cargo fmt..."
cargo fmt --all -- --check

echo "cargo clippy..."
cargo clippy --workspace --all-targets -- -D warnings

echo "cargo test..."
cargo test --workspace

echo
echo "Все проверки пройдены."
