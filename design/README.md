# SlopKit Community: static design (slice D1)

Plain HTML and CSS, no build. Open [screens.html](screens.html) for the list; every screen works at desktop and phone width (breakpoints at 860 and 560 px).

- `style.css` holds the tokens under slopkit/ui names (`--vk-color-*`, `--vk-font-*`, `--vk-radius-*`), so the E2 theme can take them as they are: ground `#0a0d14`, surface `#131824`, ink `#e9edf3`, muted `#8891a1`, accent `#5ab9fc`; Schibsted Grotesk and JetBrains Mono; sharp corners (1–2 px).
- `icons.js` inlines the icons: lucide for the interface, the real GitHub, GitLab and MetaMask marks on the sign-in buttons (fetched with better-icons). In the app they become `<vk-icon>`.
- Every part carries `data-vk`: the `vk-*` component it becomes, or `new:vk-…` where none fits. [COMPONENTS.md](COMPONENTS.md) lists the gaps.

Motion follows the design skill: hover 150 ms in, 120 ms out, press 90 ms on one ease-out curve; buttons step 1 px up and press 1 px down, linked cards lift 2 px, links draw their underline, and the vote arrow rises 2 px. Nothing moves on scroll. Under `prefers-reduced-motion` everything rests.

## Content

Real: Project names, subtitles, descriptions, sites and repositories (from the hub's `index.html`); changelog text and versions for Pot, Rig, Analytics and Clown (from their `CHANGELOG.md` files).

Stand-ins, there only to fill the screens: every Suggestion, Vote count, Comment, Member handle, chat message, email address (on `.example`) and Role permission count. The hub does not exist yet, so none of them are real, and none should be quoted as if they were.
