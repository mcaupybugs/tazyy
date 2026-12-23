#!/bin/bash
# Builds tazyy for this system and packs it into dist/ for a release.
set -euo pipefail
cd "$(dirname "$0")"
[ ! -f env.sh ] || source env.sh
export TAZYY_PACKAGE=1
rm -rf dist
mkdir -p dist

case "$(uname -s)" in
  Darwin)
    if [ "$(uname -m)" = arm64 ]; then
      libraries='"frameworks/libtranscribe.0.6.dylib","frameworks/libggml.1.dylib","frameworks/libggml-base.1.dylib","frameworks/libggml-cpu.1.dylib","frameworks/libggml-metal.1.dylib"'
      npx --yes @tauri-apps/cli@2 build --bundles app --config "{\"bundle\":{\"macOS\":{\"frameworks\":[$libraries]}}}"
    else
      GGML_METAL=OFF npx --yes @tauri-apps/cli@2 build --bundles app
    fi
    arch="$(uname -m | sed 's/x86_64/x64/')"
    tar -czf "dist/tazyy-macos-$arch.tar.gz" -C target/release/bundle/macos tazyy.app
    ;;
  Linux)
    cargo build --release --features tauri/custom-protocol
    mkdir -p dist/tazyy/lib
    cp target/release/tazyy dist/tazyy/
    cp frameworks/*.so* dist/tazyy/lib/
    cp icons/128x128.png dist/tazyy/icon.png
    tar -czf dist/tazyy-linux-x64.tar.gz -C dist tazyy
    rm -r dist/tazyy
    ;;
  *)
    cargo build --release --features tauri/custom-protocol
    mkdir -p dist/tazyy
    cp target/release/tazyy.exe frameworks/*.dll dist/tazyy/
    # The C++ runtime, for computers that don't have it yet.
    cp /c/Windows/System32/{msvcp140,vcruntime140,vcruntime140_1}.dll dist/tazyy/
    (cd dist && 7z a -bso0 tazyy-windows-x64.zip tazyy)
    rm -r dist/tazyy
    ;;
esac
ls -lh dist
