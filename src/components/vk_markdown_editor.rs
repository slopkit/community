//! `<vk-markdown-editor>` from SlopKit UI (`packages/components/editor/vk-markdown-editor.js`).
//!
//! Installed from the `slopkit-ui` registry. The element itself is defined by the
//! library's JavaScript, which `slopkit_ui::head` loads; this module only renders
//! its markup on the server.

#![allow(dead_code, clippy::doc_markdown, clippy::similar_names)]

use topcoat::{
    Result,
    context::Cx,
    view::{Attributes, Child, View, component, view},
};

/// Values of the `mode` attribute of [`vk_markdown_editor`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkMarkdownEditorMode {
    /// `mode="write"` (the element's default)
    Write,
    /// `mode="preview"`
    Preview,
}

impl VkMarkdownEditorMode {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Write => "write",
            Self::Preview => "preview",
        }
    }
}

/// Markdown field with Write/Preview tabs, a formatting toolbar and image uploads. Slot a native `<textarea name>`: it posts with the form, and without JS it is a plain textarea. Preview renders through `vk-markdown`. Drop, paste or pick images: each fires a cancelable `vk-upload` ({ file, reject(message), respondWith(promise of {url} or url), progress(percent), signal }); unhandled, it POSTs multipart to `upload-url` (field `upload-field`) and expects JSON `{"url": "…"}`. A placeholder `![Uploading name…]()` holds the spot and becomes `![name](url)`; progress and errors show per file. Shortcuts: Ctrl/Cmd+B bold, +I italic, +K link, +E code.
///
/// Renders `<vk-markdown-editor>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `uploads: bool` → `uploads` — Enable uploads without `upload-url` (handle `vk-upload` with respondWith)
/// - `mode: VkMarkdownEditorMode` → `mode` (default `write`) — Active tab
/// - `disabled: bool` → `disabled`
///
/// # Attributes (through `attrs`)
///
/// `label`, `hint`, `error`, `name`, `value`, `placeholder`, `rows`, `upload-url`, `upload-field`, `accept`, `upload-hint`
///
/// # Slots
///
/// - `default` — Native `<textarea name>` (posts with the form)
/// - `label` — Optional `<label>` (otherwise generated from `label`)
/// - `actions` — Buttons at the end of the bottom strip (e.g. a submit button for a comment composer)
/// - `hint` — Optional hint element (otherwise generated from `hint`)
///
/// # Events
///
/// - `vk-upload` — Cancelable, before each upload: { file, reject(message), respondWith(promise), progress(percent), signal }
/// - `vk-uploaded` — { file: File, url: string, response: object }
/// - `vk-mode` — { mode: 'write' | 'preview' }
///
/// # Markup
///
/// ```html
/// <vk-markdown-editor label="Description" hint="Markdown. Images are uploaded to the hub." upload-url="/uploads" upload-hint="Drop images here or paste them. PNG, JPEG or WebP, up to 5 MB. Or">
/// <textarea name="body" rows="10" required></textarea>
/// </vk-markdown-editor>
/// ```
#[component]
pub async fn vk_markdown_editor(
    cx: &Cx,
    #[default] uploads: bool,
    #[default]
    #[into]
    mode: Option<VkMarkdownEditorMode>,
    #[default] disabled: bool,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-markdown-editor uploads=(uploads) mode=(mode.map(VkMarkdownEditorMode::as_str)) disabled=(disabled) (attrs)>(child)</vk-markdown-editor>
    })
}
