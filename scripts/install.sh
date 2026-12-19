#!/usr/bin/env sh
# Install a goodbar release binary for this machine.
#
#   GOODBAR_VERSION=v0.2.0 sh scripts/install.sh
#
# The archive and the release's SHA256SUMS are both downloaded, and the archive
# is verified before it is unpacked. Nothing is piped into a shell.
set -eu

VERSION="${GOODBAR_VERSION:-v0.2.0}"
BIN_DIR="${GOODBAR_BIN_DIR:-$HOME/.local/bin}"
REPO="${GOODBAR_REPO:-tweedge/goodbar}"

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) TARGET=x86_64-unknown-linux-musl ;;
  Linux-aarch64 | Linux-arm64) TARGET=aarch64-unknown-linux-musl ;;
  Darwin-x86_64) TARGET=x86_64-apple-darwin ;;
  Darwin-arm64) TARGET=aarch64-apple-darwin ;;
  *)
    echo "unsupported platform: $(uname -s)-$(uname -m)" >&2
    exit 1
    ;;
esac

base="https://github.com/${REPO}/releases/download/${VERSION}"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

curl -fsSL -o "$tmp/goodbar.tar.gz" "${base}/goodbar-${TARGET}.tar.gz"
curl -fsSL -o "$tmp/SHA256SUMS" "${base}/SHA256SUMS"

# A missing checksum must fail the install, not pass it silently.
line="$(grep "goodbar-${TARGET}.tar.gz\$" "$tmp/SHA256SUMS")" || {
  echo "no checksum for goodbar-${TARGET}.tar.gz in ${VERSION}" >&2
  exit 1
}
if command -v sha256sum >/dev/null 2>&1; then
  printf '%s\n' "$line" | (cd "$tmp" && sha256sum -c -)
else
  printf '%s\n' "$line" | (cd "$tmp" && shasum -a 256 -c -)
fi

tar -xzf "$tmp/goodbar.tar.gz" -C "$tmp" goodbar
mkdir -p "$BIN_DIR"
install -m 0755 "$tmp/goodbar" "$BIN_DIR/goodbar"
echo "installed ${BIN_DIR}/goodbar (${VERSION})"
