#!/usr/bin/env bash
# Builds the release binary and its asset bundle into dist/, as the CI `build`
# job does, so `docker build .` can package them.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release --locked
topcoat asset bundle --release
rm -rf dist && mkdir -p dist
cp target/release/community dist/community
cp -r target/release/assets dist/assets
ls -lh dist
