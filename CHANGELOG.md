# Changelog

All notable changes to Mob, the SlopKit feature request hub, are listed
here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
and versions follow [Semantic Versioning](https://semver.org/). The hub shows
this file as the Mob Project's Changelog; each release tag `vX.Y.Z` must have
its section here before it is pushed (CI checks).

## [Unreleased]

### Added

- API keys: a Member makes them on their account, picks what each one may do (its scopes), and revokes them there. A key is shown once.
- A JSON API under `/api/v1` for scripts and agents: list and search Suggestions, write one, comment and vote, as the key's Member and within its scopes.
- Cram, Narc, Hoard, Gawk, Mem and Reftag are Projects, so they get Suggestions, a Changelog and a room like the other tools.
- Admins set each Project's phase (Build, Review, Test, Ship or Monitor) on the Projects admin screen.

### Changed

- The hub is called Mob: the header reads "slopkit / mob", and page titles, link previews and the product menu say Mob. The address stays community.slopkit.dev.
- The product menu and the footer list Narc, Hoard, Gawk, Mem and Reftag, and the header and footer link to Mob's source on GitHub.
- The product menu now opens with two larger links, each with its logo: slopkit.dev and Mob.
- The hub wears the new SlopKit look shared by every slopkit.dev site: the SlopKit mark opens a menu of every product, the colours and headings follow slopkit.dev, and a footer lists the products and the hub's pages.
- The browser tab, home-screen icon and link previews show the new Mob icon and share card.
- Projects is laid out like slopkit.dev: the tools grouped by phase, on flat cards with the new logos, each tool's glyph in its colour on a dark tile, and its tagline as its subtitle.
- Wherever the hub names a Project (under Suggestions, on the Roadmap, in the Changelog, in Chat, in the product menu and the footer), the name has its logo on the left and is written in its brand colour.
- The API keys link moved into the left menu of the account settings.
- Mob's Project links to its own site, mob.slopkit.dev.

## [0.1.1] - 2026-12-06

### Fixed

- The header no longer jumps or blinks when you switch pages. The page-switch fade used to catch the bar before it finished loading, so the brand changed size, the links shifted and the avatar and name blinked. The header now loads before the page first appears.
- Page views report the web analytics library as 0.1.1 instead of 0.1.0.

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

[Unreleased]: https://gitlab.techtailors.net/slopkit/mob/-/compare/v0.1.1...main
[0.1.1]: https://gitlab.techtailors.net/slopkit/mob/-/tags/v0.1.1
[0.1.0]: https://gitlab.techtailors.net/slopkit/mob/-/tags/v0.1.0
