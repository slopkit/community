# Changelog

All notable changes to the SlopKit Community hub are listed here. The format
follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions
follow [Semantic Versioning](https://semver.org/). The hub shows this file as
the Community Project's Changelog; each release tag `vX.Y.Z` must have its
section here before it is pushed (CI checks).

## [Unreleased]

## [0.1.0] - 2026-12-06

The first release, and the first one published as a single binary.

### Added

- Projects: the SlopKit products, each with its page, Matrix room and Changelog, plus Mob for this hub and "Other" for everything else.
- Suggestions with Votes, Statuses, title search, edits with Revisions and a limit of three open Suggestions per Member.
- Comments with threads, Comment Votes, edits with Revisions and a limit of 30 an hour.
- Sign-in, sign-up and account screens through Clerk, kept in sync by its webhooks.
- Roles and Permissions: Guests read, Members write, Contributors and Admins moderate; Admins from `ADMIN_EMAILS`.
- Image Uploads for Suggestions and Comments, re-encoded without metadata and stored in the Push bucket.
- Chat: each Project's Matrix room, readable on the hub.
- Changelogs read from each Project's `CHANGELOG.md` or GitLab Releases, with the Shipped Suggestions inline.
- Releases: `community-linux-amd64`, a signed self-extracting cram binary with the asset bundle inside, published on tags with an update channel at `https://community.slopkit.dev/.well-known/cram/` and an installer at `https://community.slopkit.dev/install.sh`.
- Start-up lists every missing setting at once; release builds require the full production configuration.

[Unreleased]: https://gitlab.techtailors.net/slopkit/community/-/compare/v0.1.0...main
[0.1.0]: https://gitlab.techtailors.net/slopkit/community/-/tags/v0.1.0
