#!/usr/bin/env bash
# Install Lumen starter configs into XDG directories, backing up existing files.
#
#   ~/.config/labwc/{rc.xml,menu.xml,autostart,environment}
#   ~/.config/lumen/config.toml            (only if absent)
#   ~/.local/share/themes/Lumen/labwc/themerc
#
# Does NOT start labwc or touch the currently running session.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

STAMP="$(date +%Y%m%d-%H%M%S)"
CONFIG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
LABWC_DIR="$CONFIG_HOME/labwc"
LUMEN_DIR="$CONFIG_HOME/lumen"
THEME_DIR="$DATA_HOME/themes/Lumen/labwc"

backup() {
    local target="$1"
    if [ -e "$target" ] || [ -L "$target" ]; then
        cp -a "$target" "$target.bak.$STAMP"
        echo "  ↳ backup: $target.bak.$STAMP"
    fi
}

install_file() {
    local src="$1"
    local dst="$2"
    install -d "$(dirname "$dst")"
    backup "$dst"
    install -m 0644 "$src" "$dst"
    echo "  [ok] $dst"
}

echo "Lumen install-session"
echo

for file in rc.xml menu.xml autostart environment; do
    install_file "configs/labwc/$file" "$LABWC_DIR/$file"
done
chmod 0755 "$LABWC_DIR/autostart"

install_file "themes/Lumen/labwc/themerc" "$THEME_DIR/themerc"

install -d "$LUMEN_DIR"
if [ -e "$LUMEN_DIR/config.toml" ]; then
    echo "  [skip] $LUMEN_DIR/config.toml уже существует — не трогаем"
else
    install -m 0644 "configs/lumen/config.toml" "$LUMEN_DIR/config.toml"
    echo "  [ok] $LUMEN_DIR/config.toml"
fi

echo
echo "Готово. Что дальше:"
echo "  1) Установить labwc и друзей (Arch): sudo pacman -S labwc swaybg foot"
echo "  2) Собрать бинарники: ./scripts/bootstrap.sh"
echo "  3) Войти в сессию labwc и запустить lumen-session/панель из autostart."
