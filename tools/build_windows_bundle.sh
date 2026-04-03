#!/usr/bin/env bash
set -euo pipefail

TARGET="x86_64-pc-windows-gnu"
PROFILE="release"
OUT_DIR="dist-win"

if [[ "${1:-}" == "--debug" ]]; then
  PROFILE="debug"
fi

mkdir -p "$OUT_DIR"

echo "[1/4] Building for $TARGET ($PROFILE)..."
if [[ "$PROFILE" == "release" ]]; then
  RUSTFLAGS="${RUSTFLAGS:-}" cargo build --release --target "$TARGET"
  EXE_PATH="target/$TARGET/release/genzo.exe"
else
  RUSTFLAGS="${RUSTFLAGS:-}" cargo build --target "$TARGET"
  EXE_PATH="target/$TARGET/debug/genzo.exe"
fi

echo "[2/4] Collecting runtime DLL paths..."
GPP="x86_64-w64-mingw32-g++"
LIBSTDCPP_DLL="$($GPP -print-file-name=libstdc++-6.dll)"
LIBGCC_DLL="$($GPP -print-file-name=libgcc_s_seh-1.dll)"
WINPTHREAD_DLL="$($GPP -print-file-name=libwinpthread-1.dll)"
LIBGOMP_DLL="$($GPP -print-file-name=libgomp-1.dll)"

echo "[3/4] Copying executable and DLLs..."
cp "$EXE_PATH" "$OUT_DIR/genzo.exe"
cp "$LIBSTDCPP_DLL" "$OUT_DIR/"

# These may be needed depending on toolchain/runtime resolution on host.
if [[ -f "$LIBGCC_DLL" ]]; then
  cp "$LIBGCC_DLL" "$OUT_DIR/"
fi
if [[ -f "$WINPTHREAD_DLL" ]]; then
  cp "$WINPTHREAD_DLL" "$OUT_DIR/"
fi
if [[ -f "$LIBGOMP_DLL" ]]; then
  cp "$LIBGOMP_DLL" "$OUT_DIR/"
fi

echo "[4/4] Done. Bundle contents:"
ls -lh "$OUT_DIR"

echo
echo "Copy the entire '$OUT_DIR' folder to Windows and run genzo.exe there."
