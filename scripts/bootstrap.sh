#!/usr/bin/env bash
# ⚡ Lumen bootstrap: build the workspace, run tests and print the doctor report.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

if [ -f "$HOME/.cargo/env" ]; then
    # shellcheck disable=SC1091
    source "$HOME/.cargo/env"
fi

if ! command -v cargo >/dev/null 2>&1; then
    echo "❌ cargo не найден. Поставь Rust: https://rustup.rs"
    exit 1
fi

echo "⚡ Lumen bootstrap — собираем workspace..."
cargo build --workspace

echo
echo "🧪 Тесты..."
cargo test --workspace

echo
exec cargo run -q -p lumen-ctl -- doctor
