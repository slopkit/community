# Identity in Clerk, authorization in the app

Clerk owns identity for the whole `slopkit.dev` root domain: sign-up, sign-in, password reset, email verification, and GitLab, GitHub and MetaMask sign-in. We stay on Clerk's free features, so there is no TOTP, no passkeys and no second factor; the hub does not build its own either. Its Account Portal lives at `account.slopkit.dev`, so later SlopKit apps can share accounts. Each Member's Clerk username is their public handle everywhere, including Matrix. The hub keeps a cached Member row (created on the first authenticated request and kept current by Clerk webhooks), but Roles, Permissions and assignments live only in the hub's Postgres, never in Clerk metadata. Clerk answers "who is this"; each app answers "what may they do", because the access model (ADR 0001) is app logic.

## Consequences

- Sign-in and sign-up screens are custom, built with Clerk's headless SDK and slopkit/ui components. Account settings (password, email addresses, connected accounts, username) use Clerk's prebuilt `<UserProfile/>`, themed to match.
- Production needs our own OAuth credentials for GitLab (gitlab.com) and GitHub. Development uses Clerk's shared ones.
