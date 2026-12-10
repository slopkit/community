//! The SlopKit site chrome, as every slopkit.dev site draws it: the master
//! mark that opens the product menu, the `slopkit / community` lockup, and the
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

/// The hub's accent, the K of the mark. The Community glyph wears it.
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
        "https://cram-demo.slopkit.dev/",
        "#a78bfa",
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
        "community" => include_str!("brand/community.svg"),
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
                        <span class="sk-switcher__hub-name">"Community"</span>
                        <span class="sk-switcher__hub-note">"Suggest, vote, follow what ships"</span>
                    </a>
                </div>
                <ul class="sk-switcher__list">
                    for p in PRODUCTS {
                        <li>
                            <a class="sk-switcher__item" href=(p.url)
                                style=(format!("--sk-item-accent: {}", p.accent))>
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

/// The shared footer: what the hub is, every product, the hub's own links,
/// and who made it.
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
                    <p>"Community: suggest what comes next, vote, and follow what ships."</p>
                </div>
                <nav class="sk-footer__products" aria-label="SlopKit products">
                    <h2>"Products"</h2>
                    <ul>
                        for p in PRODUCTS {
                            <li>
                                <a href=(p.url) style=(format!("--sk-item-accent: {}", p.accent))>
                                    (glyph(p.key, 14))
                                    (p.name)
                                </a>
                            </li>
                        }
                    </ul>
                </nav>
                <nav class="sk-footer__site" aria-label="Community links">
                    <h2>"Community"</h2>
                    <ul>
                        <li><a href="/">"Suggestions"</a></li>
                        <li><a href="/roadmap">"Roadmap"</a></li>
                        <li><a href="/changelog">"Changelog"</a></li>
                        <li><a href="/chat">"Chat"</a></li>
                        <li><a href="/projects">"Projects"</a></li>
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
