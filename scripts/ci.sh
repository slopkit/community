#!/usr/bin/env bash
#
# CI steps for the NixOS shell runners (discworld, agentix). Each step runs in
# a pinned Nix shell: Rust 1.99.1 with the x86_64 musl target, a host cc for
# build scripts, the musl cross linker, Postgres 17 and Garage (the S3 server
# Push runs, for the upload store's integration test). The flake revs are the
# ones slopkit/rig and slopkit/roast pin, so the runners already hold these
# store paths, and anything missing comes from the runners' substituters (the
# Attic cache at cache.slopkit.dev, then cache.nixos.org).
#
# Compilation goes through mr boxington (`mbx`, scripts/install-mbx.sh) with
# the remote cache at mbx-cache.techtailors.net, namespace slopkit/community:
# merge requests read it with the group's MBX_CACHE_TOKEN, `main` also writes
# with this project's protected MBX_CACHE_WRITE_TOKEN. mbx keys its entries by
# the exact rustc, which is the same release rig uses, so dependencies rig has
# compiled come back from the cache too. Cargo's home (registry, topcoat CLI)
# is shared under ~/.cache on the runner; the target directory is per job.
#
# Usage: scripts/ci.sh lint|test|dist
set -euo pipefail

step="${1:?usage: scripts/ci.sh lint|test|dist}"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cache="${COMMUNITY_CI_CACHE:-$HOME/.cache/community-cargo}"
export CARGO_HOME="$cache/home"
# Per job: in CI the checkout is per runner slot and cleaned before each job,
# so concurrent jobs never wait on one another's build-directory lock.
export CARGO_TARGET_DIR="${CI_PROJECT_DIR:+$CI_PROJECT_DIR/target-ci}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$cache/target-$step}"
export CARGO_TERM_COLOR=always
export TOPCOAT_CLI_VERSION=0.12.1
# rustup is not involved: the toolchain comes from the Nix shell.
export RUSTUP_TOOLCHAIN=

if [ -z "${COMMUNITY_CI_IN_SHELL:-}" ]; then
  export COMMUNITY_CI_IN_SHELL=1
  mbx_dir="$(bash "$root/scripts/install-mbx.sh" --path)"
  export PATH="$mbx_dir:$PATH"
  bash "$root/scripts/install-mbx.sh" "$mbx_dir"
  if [ -n "${MBX_CACHE_WRITE_TOKEN:-}" ]; then
    export MBX_REMOTE_TOKEN="$MBX_CACHE_WRITE_TOKEN" MBX_REMOTE_MODE=read-write
  elif [ -n "${MBX_CACHE_TOKEN:-}" ]; then
    export MBX_REMOTE_TOKEN="$MBX_CACHE_TOKEN" MBX_REMOTE_MODE=read-only
  fi
  if [ -n "${MBX_REMOTE_TOKEN:-}" ]; then
    export MBX_REMOTE_URL=https://mbx-cache.techtailors.net
    export MBX_REMOTE_NAMESPACE=slopkit/community
    # Large blobs upload while the runner is busy compiling (see rig's CI).
    export MBX_HTTP_TIMEOUT=120 MBX_HTTP_WRITE_STALL_BUDGET=120
    echo "mbx: remote cache $MBX_REMOTE_URL ($MBX_REMOTE_MODE)"
  else
    echo "mbx: no cache token; local cache only"
  fi
  exec nix --extra-experimental-features 'nix-command flakes' shell --impure --expr '
  let
    overlay = import (builtins.getFlake "github:oxalica/rust-overlay/67f1944c7c99d8dbb57fa3d83043bc0a92cbcc56");
    pkgs = import (builtins.getFlake "github:NixOS/nixpkgs/d2f67949798825fe853f7c5d0492b8bf016d3f88") { overlays = [ overlay ]; };
    rust = pkgs.rust-bin.stable."1.99.1".default.override {
      targets = [ "x86_64-unknown-linux-musl" ];
    };
  in [
    rust
    pkgs.stdenv.cc                   # host cc for build scripts and proc-macros
    pkgs.pkgsCross.musl64.stdenv.cc  # x86_64 musl linker for the release binary
    pkgs.postgresql_17
    pkgs.garage
    pkgs.coreutils
    pkgs.gnugrep
  ]
  ' -c bash "$0" "$@"
fi

cd "$root"
export PATH="$CARGO_HOME/bin:$PATH"
rustc --version
mbx --version

ensure_topcoat() {
  if ! topcoat --version 2>/dev/null | grep -q "$TOPCOAT_CLI_VERSION"; then
    mbx install topcoat-cli --version "$TOPCOAT_CLI_VERSION" --locked
  fi
}

# Commands run on exit, so every throwaway server is stopped.
cleanup=()
trap 'for c in "${cleanup[@]}"; do eval "$c"; done' EXIT

# A throwaway Postgres for this job, on a free port, removed on exit. Nothing
# in it has to survive a crash, so it skips durability: every #[sqlx::test]
# creates a database, and CREATE DATABASE fsyncs a whole template. On
# discworld's encrypted btrfs that made the suite take 240 s instead of 17 s.
start_postgres() {
  local dir port
  dir="$(mktemp -d)"
  port="$(shuf -i 20000-60000 -n 1)"
  initdb -D "$dir/data" -U community --auth=trust --no-sync >/dev/null
  pg_ctl -D "$dir/data" -l "$dir/log" -w start -o "-p $port -k $dir -c listen_addresses=127.0.0.1 \
    -c fsync=off -c synchronous_commit=off -c full_page_writes=off" >/dev/null
  cleanup+=("pg_ctl -D '$dir/data' -m immediate stop >/dev/null 2>&1; rm -rf '$dir'")
  createdb -h 127.0.0.1 -p "$port" -U community community
  export DATABASE_URL="postgres://community@127.0.0.1:$port/community"
  echo "postgres on port $port"
}

# A throwaway Garage with one bucket for the S3 round trip; the test fails
# rather than skips when it is missing.
start_garage() {
  local dir
  dir="$(mktemp -d)"
  eval "$(bash "$root/scripts/garage.sh" "$dir")"
  cleanup+=("kill $GARAGE_PID 2>/dev/null; rm -rf '$dir'")
  export COMMUNITY_REQUIRE_S3=1
  echo "garage at $S3_TEST_ENDPOINT"
}

case "$step" in
  lint)
    cargo fmt --check
    mbx clippy --all-targets --locked -- -D warnings
    ;;
  test)
    ensure_topcoat
    start_postgres
    start_garage
    mbx build --all-targets --locked
    topcoat asset bundle
    mbx test --locked
    ;;
  dist)
    ensure_topcoat
    target=x86_64-unknown-linux-musl
    export CC_x86_64_unknown_linux_musl=x86_64-unknown-linux-musl-cc
    export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=x86_64-unknown-linux-musl-cc
    export CARGO_BUILD_TARGET="$target"
    mbx build --release --locked
    topcoat asset bundle --release
    rm -rf dist && mkdir -p dist
    install -m 0755 "$CARGO_TARGET_DIR/$target/release/community" dist/community
    cp -r "$CARGO_TARGET_DIR/$target/release/assets" dist/assets
    # The flake cram packs on a release tag (cram.toml: path:./dist#community).
    cp nix/release/flake.nix nix/release/flake.lock dist/
    ls -lh dist
    ;;
  *)
    echo "unknown step: $step" >&2
    exit 2
    ;;
esac
