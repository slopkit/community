#!/bin/sh
#
# Prints the CHANGELOG.md section of one version, without its heading, for
# the GitLab Release. Fails when the version has no section, so a tag cannot
# be released before its Changelog entry is written. POSIX sh and awk: the
# release job runs it in the glab image.
#
# Usage: scripts/release-notes.sh 0.1.0   (a leading `v` is dropped)
set -eu

version="${1:?usage: scripts/release-notes.sh <version>}"
version="${version#v}"
root="$(cd "$(dirname "$0")/.." && pwd)"

notes="$(awk -v v="$version" '
  /^## \[/ { if (found) exit; found = (index($0, "## [" v "]") == 1); next }
  /^\[[^]]+\]: / { next }
  found { print }
' "$root/CHANGELOG.md")"

if [ -z "$(printf '%s' "$notes" | tr -d '[:space:]')" ]; then
  echo "CHANGELOG.md has no section for $version (## [$version] - YYYY-MM-DD)" >&2
  exit 1
fi
printf '%s\n' "$notes" | sed -e '/./,$!d'
