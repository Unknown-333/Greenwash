#!/bin/sh
# Install a prebuilt greenwash from GitHub Releases.
#
#   curl -fsSL https://raw.githubusercontent.com/Unknown-333/Greenwash/main/install.sh | sh
#
# Environment:
#   GREENWASH_VERSION      release tag such as v0.1.1 (default: the latest release)
#   GREENWASH_INSTALL_DIR  where to put the binary (default: ~/.local/bin)
#
# Works on Linux x86_64, macOS (Apple Silicon and Intel) and Git Bash on Windows.
# The download is checked against the release's .sha256 file.
set -eu

repo="Unknown-333/Greenwash"
version="${GREENWASH_VERSION:-latest}"
dest="${GREENWASH_INSTALL_DIR:-${HOME}/.local/bin}"

say() { printf 'greenwash install: %s\n' "$*" >&2; }
fail() { say "error: $*"; exit 2; }

command -v curl >/dev/null 2>&1 || fail "curl is required"

os=$(uname -s)
arch=$(uname -m)
case "$os" in
  Linux) case "$arch" in x86_64 | amd64) target=x86_64-unknown-linux-gnu ;; *) target="" ;; esac; ext=tar.gz ;;
  Darwin) case "$arch" in arm64 | aarch64) target=aarch64-apple-darwin ;; x86_64) target=x86_64-apple-darwin ;; *) target="" ;; esac; ext=tar.gz ;;
  MINGW* | MSYS* | CYGWIN*) case "$arch" in x86_64 | amd64) target=x86_64-pc-windows-msvc ;; *) target="" ;; esac; ext=zip ;;
  *) target="" ext="" ;;
esac
[ -n "$target" ] || fail "no prebuilt binary for $os $arch. Build from source: cargo install --git https://github.com/$repo --locked"

if [ "$version" = latest ]; then
  # /releases/latest redirects to /releases/tag/<tag>; no API token needed.
  url=$(curl -fsSL --retry 3 -o /dev/null -w '%{url_effective}' "https://github.com/$repo/releases/latest") ||
    fail "cannot reach github.com to find the latest release"
  tag=${url##*/}
else
  tag=$version
fi
case "$tag" in
  v[0-9]*) ;;
  *) fail "not a release tag: '$tag' (expected something like v0.1.1)" ;;
esac

name="greenwash-$tag-$target"
base="https://github.com/$repo/releases/download/$tag"
tmp=$(mktemp -d 2>/dev/null || mktemp -d -t greenwash)
trap 'cd /; rm -rf "$tmp"' EXIT
cd "$tmp"

say "downloading $name.$ext"
curl -fsSL --retry 3 -o "$name.$ext" "$base/$name.$ext" || fail "download failed: $base/$name.$ext"
curl -fsSL --retry 3 -o "$name.$ext.sha256" "$base/$name.$ext.sha256" || fail "download failed: $base/$name.$ext.sha256"

lower() { tr -d ' \r\n' | tr '[:upper:]' '[:lower:]'; }
want=$(cut -d' ' -f1 <"$name.$ext.sha256" | lower)
if command -v sha256sum >/dev/null 2>&1; then
  got=$(sha256sum "$name.$ext" | cut -d' ' -f1 | lower)
elif command -v shasum >/dev/null 2>&1; then
  got=$(shasum -a 256 "$name.$ext" | cut -d' ' -f1 | lower)
else
  fail "sha256sum or shasum is required to check the download"
fi
[ -n "$want" ] && [ "$want" = "$got" ] || fail "checksum mismatch for $name.$ext (want $want, got $got)"

if [ "$ext" = zip ]; then
  exe=greenwash.exe
  if command -v unzip >/dev/null 2>&1; then
    unzip -q -o "$name.$ext"
  elif command -v powershell.exe >/dev/null 2>&1; then
    powershell.exe -NoProfile -NonInteractive -Command "Expand-Archive -Force -Path '$name.$ext' -DestinationPath '.'"
  else
    fail "unzip is required"
  fi
else
  exe=greenwash
  tar -xzf "$name.$ext"
fi
[ -f "$name/$exe" ] || fail "archive has no $name/$exe"

mkdir -p "$dest"
cp "$name/$exe" "$dest/$exe"
chmod 755 "$dest/$exe"
say "installed $("$dest/$exe" --version) to $dest/$exe"
case ":$PATH:" in
  *":$dest:"*) ;;
  *) say "$dest is not on PATH; add it, for example: export PATH=\"$dest:\$PATH\"" ;;
esac
