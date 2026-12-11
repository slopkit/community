#!/usr/bin/env sh
# Installs the latest release of the Mob server (the community crate) from its cram
# update channel and verifies its SHA-256 against the GitLab package registry.
#   curl -fsSL https://community.slopkit.dev/install.sh | sh
# COMMUNITY_CHANNEL picks a channel (default stable), COMMUNITY_VERSION an exact
# version, COMMUNITY_INSTALL_DIR the directory (default ~/.local/bin),
# COMMUNITY_SHA256 the expected checksum (default: looked up in the package
# registry). The binary updates itself afterwards: `community update`.
# It needs Postgres and its settings in the environment (README: Configuration).
# Served by the hub itself (src/channel.rs); this file mirrors hunt's installer.
set -eu

app="community"
base="https://community.slopkit.dev/.well-known/cram"
dest="${COMMUNITY_INSTALL_DIR:-$HOME/.local/bin}"
if [ -n "${COMMUNITY_VERSION:-}" ]; then
  ref="versions/${COMMUNITY_VERSION}"
else
  ref="channels/${COMMUNITY_CHANNEL:-stable}"
fi

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) ;;
  *)
    echo "$app: this installer supports Linux x86_64 only" >&2
    exit 1
    ;;
esac

command -v curl >/dev/null 2>&1 || {
  echo "$app: curl is required" >&2
  exit 1
}

if command -v sha256sum >/dev/null 2>&1; then
  sha256() { sha256sum "$1" | awk '{print $1}'; }
elif command -v shasum >/dev/null 2>&1; then
  sha256() { shasum -a 256 "$1" | awk '{print $1}'; }
else
  echo "$app: sha256sum or shasum is required to verify the download" >&2
  exit 1
fi

url="$(curl -fsSL "$base/$ref" | head -n 1 | tr -d '\r')"
case "$url" in
  https://*) ;;
  *)
    echo "$app: no release at $base/$ref" >&2
    exit 1
    ;;
esac

# Expected checksum: COMMUNITY_SHA256, else the file_sha256 GitLab records for the
# release binary. The URL is <api>/packages/generic/<app>/<version>/<file>.
expected="${COMMUNITY_SHA256:-}"
if [ -z "$expected" ]; then
  api="${url%%/packages/generic/*}"
  rest="${url#*/packages/generic/}"
  version="$(printf '%s' "$rest" | cut -d/ -f2)"
  file="$(printf '%s' "$rest" | cut -d/ -f3)"
  if [ "$api" = "$url" ] || [ -z "$version" ] || [ -z "$file" ]; then
    echo "$app: cannot look up a checksum for $url; set COMMUNITY_SHA256" >&2
    exit 1
  fi
  package_id="$(curl -fsSL "$api/packages?package_type=generic&package_name=$app&package_version=$version&order_by=created_at&sort=desc" \
    | sed -n 's/^\[{"id":\([0-9][0-9]*\),.*/\1/p' | head -n 1)"
  if [ -n "$package_id" ]; then
    expected="$(curl -fsSL "$api/packages/$package_id/package_files?per_page=100" \
      | tr '{' '\n' \
      | sed -n "s/^\"id\":\([0-9][0-9]*\),.*\"file_name\":\"$file\".*\"file_sha256\":\"\([0-9a-f]\{64\}\)\".*/\1 \2/p" \
      | sort -n | tail -n 1 | cut -d' ' -f2)"
  fi
  if [ -z "$expected" ]; then
    echo "$app: no SHA-256 for $file $version in the package registry; set COMMUNITY_SHA256" >&2
    exit 1
  fi
fi

tmp="$(mktemp)"
trap 'rm -f "$tmp"' EXIT
echo "downloading $url"
curl -fsSL "$url" -o "$tmp"

actual="$(sha256 "$tmp")"
if [ "$actual" != "$expected" ]; then
  echo "$app: checksum mismatch" >&2
  echo "  expected $expected" >&2
  echo "  got      $actual" >&2
  exit 1
fi
echo "sha256 $actual"

chmod 755 "$tmp"
mkdir -p "$dest"
mv "$tmp" "$dest/$app"
trap - EXIT

"$dest/$app" --version
case ":$PATH:" in
  *":$dest:"*) ;;
  *) echo "$app is installed at $dest/$app; add $dest to PATH: export PATH=\"$dest:\$PATH\"" ;;
esac
