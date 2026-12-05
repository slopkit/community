# Matrix homeserver on slopkit.dev, signed in through Clerk

Chat runs on a new tuwunel homeserver, separate from the personal one on omega, defined next to it in `nix-configs/kubenix` so it gets the same RocksDB backups and snapshots. Its server name is `slopkit.dev` (user IDs `@alice:slopkit.dev`), delegated from the apex through `.well-known/matrix`. It federates, so people can join from their existing Matrix accounts. Local accounts are created only through OIDC login with Clerk (ADR 0002), and the Clerk username becomes the localpart, so one SlopKit handle works in the hub and in chat. Rooms: `#community` plus one room per Project, linked from the Project's page.

## Considered Options

- `@alice:matrix.techtailors.net` or `@alice:techtailors.net`: rejected, because the community is SlopKit's and its IDs should say so.
- Open registration or federation-only: rejected, because people should not need to create a second account to talk.
