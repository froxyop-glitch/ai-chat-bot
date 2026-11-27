#!/usr/bin/env bash
set -euo pipefail

export PATH="$HOME/.cargo/bin:$PATH"
mkdir -p "$HOME/.cargo/bin"

if ! command -v cargo >/dev/null 2>&1; then
  echo "Installing rustup..."
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
fi

if [ -f "$HOME/.cargo/env" ]; then
  # shellcheck disable=SC1091
  source "$HOME/.cargo/env"
fi

rustup target add wasm32-unknown-unknown

if ! command -v trunk >/dev/null 2>&1; then
  TRUNK_VERSION="v0.21.4"
  echo "Downloading Trunk ${TRUNK_VERSION}..."
  if curl -fsSL "https://github.com/trunk-rs/trunk/releases/download/${TRUNK_VERSION}/trunk-x86_64-unknown-linux-gnu.tar.gz" | tar -xz -C "$HOME/.cargo/bin"; then
    chmod +x "$HOME/.cargo/bin/trunk"
  else
    echo "Fallback: installing Trunk via cargo..."
    cargo install --locked trunk
  fi
fi

echo "Building Leptos WASM frontend with Trunk..."
trunk build --release