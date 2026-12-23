#!/bin/bash
# Installs tazyy on macOS or Linux. The app downloads its own models on first launch.
set -euo pipefail

RELEASE="${TAZYY_RELEASE:-https://github.com/mcaupybugs/tazyy/releases/latest/download}"
APPS="${TAZYY_APPS:-/Applications}"
SHARE="${XDG_DATA_HOME:-$HOME/.local/share}"

fail() { echo "tazyy: $1" >&2; exit 1; }

sha256() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }

# Downloads one release file, checks it, and unpacks it into $work.
fetch() {
  echo "Downloading tazyy"
  curl -fL --progress-bar -o "$work/$1" "$RELEASE/$1" || fail "could not download the app."
  curl -fsSL -o "$work/sums" "$RELEASE/SHA256SUMS" || fail "could not download the checksums."
  [ "$(sha256 "$work/$1")" = "$(awk -v file="$1" '$2 == file { print $1 }' "$work/sums")" ] ||
    fail "the app was damaged on the way. Run this again."
  tar -xzf "$work/$1" -C "$work"
}

install_mac() {
  [ "$(sw_vers -productVersion | cut -d. -f1)" -ge 13 ] || fail "needs macOS 13 or later."
  [ -w "$APPS" ] || fail "no permission to write to $APPS. Use an administrator account."
  if [ "$(sysctl -n hw.optional.arm64 2>/dev/null)" = 1 ]; then arch=arm64; else arch=x64; fi

  fetch "tazyy-macos-$arch.tar.gz"
  codesign --verify --deep --strict "$work/tazyy.app" || fail "the app is damaged."
  pkill -f "$APPS/tazyy.app/Contents/MacOS/tazyy" 2>/dev/null || true
  if [ -d "$APPS/tazyy.app" ] && [ "$APPS" = /Applications ]; then
    # macOS ties the Accessibility permission to one exact build. Clear tazyy's old one so it can ask again.
    tccutil reset Accessibility com.mcaupybugs.tazyy >/dev/null 2>&1 || true
  fi
  rm -rf "$APPS/tazyy.app"
  mv "$work/tazyy.app" "$APPS/tazyy.app"
  sleep 1
  [ -n "${TAZYY_NO_OPEN:-}" ] || open "$APPS/tazyy.app"
}

install_linux() {
  [ "$(uname -m)" = x86_64 ] || fail "only 64-bit Intel and AMD computers are supported so far."
  grep -qw avx2 /proc/cpuinfo || fail "needs a processor with AVX2 (most since 2013)."

  fetch tazyy-linux-x64.tar.gz
  if missing="$(ldd "$work/tazyy/tazyy" | grep 'not found')"; then
    echo "$missing" >&2
    echo "Some system libraries are missing. Install them, then run this again:" >&2
    echo "  Debian, Ubuntu: sudo apt install libwebkit2gtk-4.1-0 libayatana-appindicator3-1 libasound2" >&2
    echo "  Fedora:         sudo dnf install webkit2gtk4.1 libayatana-appindicator-gtk3 alsa-lib" >&2
    echo "  Arch:           sudo pacman -S webkit2gtk-4.1 libayatana-appindicator alsa-lib" >&2
    exit 1
  fi
  pkill -f "$SHARE/tazyy/tazyy" 2>/dev/null || true
  mkdir -p "$SHARE/applications" "$HOME/.local/bin"
  rm -rf "$SHARE/tazyy"
  mv "$work/tazyy" "$SHARE/tazyy"
  ln -sf "$SHARE/tazyy/tazyy" "$HOME/.local/bin/tazyy"
  cat > "$SHARE/applications/tazyy.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=tazyy
Comment=Offline voice typing
Exec="$SHARE/tazyy/tazyy"
Icon=$SHARE/tazyy/icon.png
Categories=Utility;
EOF
  [ -n "${TAZYY_NO_OPEN:-}" ] || nohup "$SHARE/tazyy/tazyy" >/dev/null 2>&1 &
}

main() {
  work="$(mktemp -d)"
  trap 'rm -rf "$work"' EXIT
  case "$(uname -s)" in
    Darwin) install_mac ;;
    Linux) install_linux ;;
    *) fail "on Windows, use install.ps1 (see the README)." ;;
  esac
  echo
  echo "Installed. tazyy opens and walks you through the setup."
}

main "$@"
