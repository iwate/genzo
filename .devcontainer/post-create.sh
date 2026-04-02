#!/usr/bin/env bash
set -euo pipefail

export DEBIAN_FRONTEND=noninteractive

workspace_dir="$(cd "$(dirname "$0")/.." && pwd)"

sudo apt-get update
sudo apt-get install -y --no-install-recommends \
  clang \
  libclang-dev \
  gcc-mingw-w64-x86-64 \
  g++-mingw-w64-x86-64

# Windows GNU target for cross-compiling from the container
rustup target add x86_64-pc-windows-gnu

mkdir -p /tmp/target
sudo chown -R "$(id -u):$(id -g)" /tmp/target
rm -rf "$workspace_dir/target"
ln -s /tmp/target "$workspace_dir/target"