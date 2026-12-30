#!/usr/bin/env bash
# Install the checked-in PureDarwin SDK stub libraries to /tmp/apple-sdk
# (or DARWIN_SDK). These stubs only provide link-time symbol names for the
# cross-compiler; at runtime the binaries use PureDarwin's real libraries.
set -euo pipefail
REPO="$(cd "$(dirname "$0")/.." && pwd)"
DEST="${DARWIN_SDK:-/tmp/apple-sdk}"
mkdir -p "$DEST"
cp -R "$REPO/scripts/darwin_sdk/." "$DEST/"
echo "SDK stubs installed to $DEST"
