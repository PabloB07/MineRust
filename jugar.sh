#!/usr/bin/env bash
# =============================================================
#  jugar.sh — Lanza «Minecraft básico» (Rust + macroquad)
#
#  · Ejecuta el binario RELEASE ya compilado y al día.
#  · Si no existe o el código cambió, compila en release
#    automáticamente (la primera vez tarda unos minutos; después
#    incremental). Release es ~2x más rápido que debug (corrección
#    B7: jugar.sh ejecutaba el binario debug por defecto) y el
#    bucle principal limita a 60 FPS.
#  · Asegura DISPLAY para XWayland (miniquad dibuja vía OpenGL/X11).
#  · Con `--server` (o `server`) ejecuta el servidor dedicado headless
#    `minerust-servidor` y le pasa el resto de argumentos (--port, etc.).
#
#  Uso:  ./jugar.sh
#        ./jugar.sh --server --port 25565
# =============================================================
set -euo pipefail

DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$DIR"

# rustup instala cargo/rustc en ~/.cargo/bin (puede no estar en el PATH).
export PATH="$HOME/.cargo/bin:$PATH"

SERVER_MODE=0
if [ "${1:-}" = "--server" ] || [ "${1:-}" = "server" ]; then
    SERVER_MODE=1
    shift
fi

if [ "$SERVER_MODE" = "1" ]; then
    REL="target/release/minerust-servidor"
    DEB="target/debug/minerust-servidor"
else
    REL="target/release/minecraft-basico"
    DEB="target/debug/minecraft-basico"
    # miniquad usa OpenGL vía X11/XWayland: asegurar que DISPLAY exista.
    if [ -z "${DISPLAY:-}" ]; then
        export DISPLAY=":0"
    fi
fi

# ¿Falta el binario o hay fuentes/Cargo más recientes que él?
stale() {
    [ -x "$1" ] || return 0
    [ -n "$(find src Cargo.toml Cargo.lock -newer "$1" -print -quit 2>/dev/null)" ]
}

# 1) Release al día: ejecutar directamente.
if [ -x "$REL" ] && ! stale "$REL"; then
    if [ "$SERVER_MODE" = "1" ]; then
        echo "[jugar] Ejecutando (release servidor)..."
    else
        echo "[jugar] Ejecutando (release)..."
    fi
    exec "$REL" "$@"
fi

# 2) Compilar release (preferido: mejor rendimiento).
if command -v cargo >/dev/null 2>&1; then
    echo "[jugar] Compilando (release; la primera vez tarda unos minutos)..."
    cargo build --release
    echo "[jugar] Ejecutando..."
    exec "$REL" "$@"
fi

# 3) Sin cargo: último recurso, binario debug al día si existe.
if [ -x "$DEB" ] && ! stale "$DEB"; then
    echo "[jugar] Aviso: no hay cargo; ejecutando build debug desactualizada (más lenta)..."
    exec "$DEB" "$@"
fi

echo "[jugar] Error: no hay binario compilado ni 'cargo' en el PATH." >&2
echo "[jugar] Instala Rust con: curl https://sh.rustup.rs | sh" >&2
exit 1
