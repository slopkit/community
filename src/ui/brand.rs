//! The SlopKit site chrome, as every slopkit.dev site draws it: the master
//! mark that opens the product menu, the `slopkit / mob` lockup, and the
//! footer.
//!
//! The Astro sites get this from `@slopkit/brand` (slopkit/site,
//! `packages/brand`). The hub is not an Astro site, so the parts it needs are
//! copied here: [`PRODUCTS`] from `src/registry.ts`, the glyphs from
//! `glyphs/`, the mark from `src/mark.ts` and the styles in
//! `assets/brand.css` from `src/styles/`. Change them there first.

use topcoat::{
    Result,
    context::Cx,
    view::{Unescaped, View, component, view},
};

/// slopkit.dev, the hub every product links back to.
pub const HUB_URL: &str = "https://slopkit.dev/";

/// This hub's product name (`HUB.communityName` in `@slopkit/brand`).
pub const NAME: &str = "Mob";

/// This hub's source (`HUB.communityGithub`).
pub const GITHUB_URL: &str = "https://github.com/slopkit/mob";

/// The hub's accent, the K of the mark. The Mob glyph (`community`) wears it.
pub const ACCENT: &str = "#a5f3fc";

/// One SlopKit product, as the product menu and the footer list it.
pub struct Product {
    /// Glyph file name.
    pub key: &'static str,
    pub name: &'static str,
    /// One line under the name.
    pub tagline: &'static str,
    pub url: &'static str,
    pub accent: &'static str,
}

/// Every SlopKit product, in `@slopkit/brand`'s order.
pub const PRODUCTS: &[Product] = &[
    product(
        "clown",
        "Clown",
        "Web components for static pages",
        "https://clown.slopkit.dev/",
        "#6366f1",
    ),
    product(
        "roast",
        "Roast",
        "Review comments pinned to live previews",
        "https://roast.slopkit.dev/",
        "#ea580c",
    ),
    product(
        "pot",
        "Pot",
        "One task, every repo",
        "https://pot.slopkit.dev/",
        "#d946ef",
    ),
    product(
        "agency",
        "Agency",
        "Agents that work your merge requests",
        "https://agency.slopkit.dev/",
        "#10b981",
    ),
    product(
        "rig",
        "Rig",
        "Build agents from layers",
        "https://rig.slopkit.dev/",
        "#84cc16",
    ),
    product(
        "analytics",
        "Analytics",
        "Events, commands and metrics in one place",
        "https://rat.slopkit.dev/",
        "#f59e0b",
    ),
    product(
        "hurl",
        "Hurl",
        "Deploys from one deploy.nix",
        "https://hurl.slopkit.dev/",
        "#0891b2",
    ),
    product(
        "skills",
        "Skills",
        "Workflows for coding agents",
        "https://skills.slopkit.dev/",
        "#e11d48",
    ),
    product(
        "hunt",
        "Hunt",
        "Tests for the product you deployed",
        "https://hunt.slopkit.dev/",
        "#eab308",
    ),
    product(
        "jetlag",
        "Jetlag",
        "Time travel for deployments",
        "https://jetlag.slopkit.dev/",
        "#60a5fa",
    ),
    product(
        "decoy",
        "Decoy",
        "Stand-ins for third-party APIs",
        "https://decoy.slopkit.dev/",
        "#fb7185",
    ),
    product(
        "stalker",
        "Stalker",
        "Tracing without touching the code",
        "https://stalker.slopkit.dev/",
        "#22d3ee",
    ),
    product(
        "cram",
        "Cram",
        "A whole environment in one file",
        "https://cram.slopkit.dev/",
        "#a78bfa",
    ),
    product(
        "narc",
        "Narc",
        "One quality policy, every gate",
        "https://narc.slopkit.dev/",
        "#dc2626",
    ),
    product(
        "hoard",
        "Hoard",
        "Buckets and keys from a manifest",
        "https://hoard.slopkit.dev/",
        "#ca8a04",
    ),
    product(
        "gawk",
        "Gawk",
        "Dashboards over the data you have",
        "https://gawk.slopkit.dev/",
        "#14b8a6",
    ),
    product(
        "mem",
        "Mem",
        "Memory for coding agents",
        "https://mem.slopkit.dev/",
        "#f472b6",
    ),
    product(
        "reftag",
        "Reftag",
        "Identifiers that cost two tokens",
        "https://reftag.slopkit.dev/",
        "#4ade80",
    ),
    product(
        "mob",
        "Mob",
        "Feature requests, votes and changelogs in one place",
        "https://mob.slopkit.dev/",
        "#a5f3fc",
    ),
];

const fn product(
    key: &'static str,
    name: &'static str,
    tagline: &'static str,
    url: &'static str,
    accent: &'static str,
) -> Product {
    Product {
        key,
        name,
        tagline,
        url,
        accent,
    }
}

/// `--sk-item-accent` for the glyph and `--sk-item-ink`, the shade of it
/// the name is written in.
fn item_style(p: &Product) -> String {
    format!(
        "--sk-item-accent: {}; --sk-item-ink: {}",
        p.accent,
        crate::ui::project::ink(p.accent)
    )
}

/// The glyph files, a 24 px grid stroked in `currentColor`.
fn glyph_file(key: &str) -> &'static str {
    match key {
        "clown" => include_str!("brand/clown.svg"),
        "roast" => include_str!("brand/roast.svg"),
        "pot" => include_str!("brand/pot.svg"),
        "agency" => include_str!("brand/agency.svg"),
        "rig" => include_str!("brand/rig.svg"),
        "analytics" => include_str!("brand/analytics.svg"),
        "hurl" => include_str!("brand/hurl.svg"),
        "skills" => include_str!("brand/skills.svg"),
        "hunt" => include_str!("brand/hunt.svg"),
        "jetlag" => include_str!("brand/jetlag.svg"),
        "decoy" => include_str!("brand/decoy.svg"),
        "stalker" => include_str!("brand/stalker.svg"),
        "cram" => include_str!("brand/cram.svg"),
        "narc" => include_str!("brand/narc.svg"),
        "hoard" => include_str!("brand/hoard.svg"),
        "gawk" => include_str!("brand/gawk.svg"),
        "mem" => include_str!("brand/mem.svg"),
        "reftag" => include_str!("brand/reftag.svg"),
        "mob" | "community" => include_str!("brand/mob.svg"),
        _ => "",
    }
}

/// A product glyph at `size` px, decorative.
pub fn glyph(key: &str, size: u16) -> Unescaped<String> {
    let file = glyph_file(key);
    let inner = file
        .find('>')
        .and_then(|open| file.rfind("</svg>").map(|close| &file[open + 1..close]))
        .unwrap_or("")
        .trim();
    // Trusted: the glyphs are files in this repo.
    Unescaped::new_unchecked(format!(
        r#"<svg class="sk-glyph" viewBox="0 0 24 24" width="{size}" height="{size}" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{inner}</svg>"#
    ))
}

/// The SlopKit master mark at `size` px, decorative.
pub fn mark(size: u16) -> Unescaped<String> {
    let file = include_str!("brand/mark.svg").trim();
    // Trusted: the mark is a file in this repo.
    Unescaped::new_unchecked(file.replacen(
        "<svg ",
        &format!(r#"<svg class="sk-mark" width="{size}" height="{size}" aria-hidden="true" "#),
        1,
    ))
}

/// The GitHub mark at `size` px in `currentColor`, decorative
/// (`GitHubIcon.astro`).
pub fn github_icon(size: u16) -> Unescaped<String> {
    Unescaped::new_unchecked(format!(
        r#"<svg viewBox="0 0 24 24" width="{size}" height="{size}" aria-hidden="true"><path fill="currentColor" d="M12 .3a12 12 0 0 0-3.8 23.38c.6.12.83-.26.83-.57L9 21.07c-3.34.72-4.04-1.61-4.04-1.61-.55-1.39-1.33-1.76-1.33-1.76-1.09-.74.08-.73.08-.73 1.2.09 1.84 1.24 1.84 1.24 1.07 1.83 2.8 1.3 3.49 1 .1-.78.42-1.31.76-1.61-2.66-.3-5.47-1.33-5.47-5.93 0-1.31.47-2.38 1.24-3.22-.14-.3-.54-1.52.1-3.18 0 0 1-.32 3.3 1.23a11.5 11.5 0 0 1 6 0c2.28-1.55 3.29-1.23 3.29-1.23.64 1.66.24 2.88.12 3.18a4.65 4.65 0 0 1 1.23 3.22c0 4.61-2.8 5.63-5.48 5.92.42.36.81 1.1.81 2.22l-.01 3.29c0 .31.2.69.82.57A12 12 0 0 0 12 .3"></path></svg>"#
    ))
}

/// The mark that opens the menu of every SlopKit product: a popover, so it
/// works without JS; `assets/brand.js` also opens it on hover.
#[component]
pub async fn switcher(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        <div class="sk-switcher" data-sk-switcher="">
            <button class="sk-switcher__trigger" type="button" popovertarget="sk-products"
                aria-label="All SlopKit products">
                (mark(28))
                <svg class="sk-switcher__chevron" viewBox="0 0 12 12" width="12" height="12" aria-hidden="true"><path d="M3 4.5 6 7.5 9 4.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"></path></svg>
            </button>
            <div id="sk-products" class="sk-switcher__menu" popover="">
                <div class="sk-switcher__pinned">
                    <a class="sk-switcher__hub" href=(HUB_URL)>
                        (mark(28))
                        <span class="sk-switcher__hub-name">"slopkit.dev"</span>
                        <span class="sk-switcher__hub-note">"Every product, one page"</span>
                    </a>
                    <a class="sk-switcher__hub sk-switcher__hub--community" href="/" aria-current="page">
                        (glyph("community", 28))
                        <span class="sk-switcher__hub-name">(NAME)</span>
                        <span class="sk-switcher__hub-note">"Suggest, vote, follow what ships"</span>
                    </a>
                </div>
                <ul class="sk-switcher__list">
                    for p in PRODUCTS {
                        <li>
                            <a class="sk-switcher__item" href=(p.url)
                                style=(item_style(p))>
                                (glyph(p.key, 18))
                                <span class="sk-switcher__item-name">(p.name)</span>
                                <span class="sk-switcher__item-tagline">(p.tagline)</span>
                            </a>
                        </li>
                    }
                </ul>
            </div>
        </div>
    })
}

/// The shared footer: what the hub is, every product, the hub's own links
/// and its source, and who made it.
#[component]
pub async fn footer(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        <footer class="sk-footer">
            <div class="sk-footer__inner">
                <div class="sk-footer__about">
                    <a class="sk-footer__brand" href=(HUB_URL)>
                        (mark(24))
                        <span>"slopkit"</span>
                    </a>
                    <p>(NAME) ": feature requests, voted on."</p>
                </div>
                <nav class="sk-footer__products" aria-label="SlopKit products">
                    <h2>"Products"</h2>
                    <ul>
                        for p in PRODUCTS {
                            <li>
                                <a href=(p.url) style=(item_style(p))>
                                    (glyph(p.key, 14))
                                    (p.name)
                                </a>
                            </li>
                        }
                    </ul>
                </nav>
                <nav class="sk-footer__site" aria-label=(format!("{NAME} links"))>
                    <h2>(NAME)</h2>
                    <ul>
                        <li><a href="/">"Suggestions"</a></li>
                        <li><a href="/roadmap">"Roadmap"</a></li>
                        <li><a href="/changelog">"Changelog"</a></li>
                        <li><a href="/chat">"Chat"</a></li>
                        <li><a href="/projects">"Projects"</a></li>
                        <li><a href=(GITHUB_URL)>"Source"</a></li>
                    </ul>
                </nav>
            </div>
            <div class="sk-footer__base">
                <p>"Made by " <a href="https://wito.dev/">"wito"</a> "."</p>
                <a class="sk-footer__aix" href="https://0rwx.com/" aria-label="AI:X">
                    (Unescaped::new_unchecked(include_str!("brand/aix.svg").trim().to_owned()))
                </a>
            </div>
        </footer>
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_product_has_a_glyph() {
        let empty = glyph("none", 18);
        for key in PRODUCTS.iter().map(|p| p.key).chain(["community"]) {
            assert_ne!(*glyph(key, 18), *empty, "{key}");
        }
    }
}
