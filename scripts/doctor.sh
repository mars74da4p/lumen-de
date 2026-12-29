#!/usr/bin/env bash
# 🩺 Run the Lumen doctor without installing anything globally.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

if [ -f "$HOME/.cargo/env" ]; then
    # shellcheck disable=SC1091
    source "$HOME/.cargo/env"
fi

exec cargo run -q -p lumen-ctl -- doctor
