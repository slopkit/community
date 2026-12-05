//! Pictures from the rooms (avatars, images, custom emoji), served by the
//! hub. The browser never talks to the homeserver: the hub fetches the file
//! through the authenticated media endpoints as the bot, checks its type and
//! size, and keeps it in a bounded in-memory cache. Only media that a
//! message or member of a listed room refers to is served, so the proxy
//! cannot be used to fetch anything else.

use std::{
    collections::{HashMap, VecDeque},
    fmt,
    sync::Mutex,
};

use bytes::Bytes;

use crate::matrix::{Client, MatrixError, client::MediaSize};

/// The largest file the proxy passes on.
pub const MAX_BYTES: usize = 8 * 1024 * 1024;
/// How much the cache holds in all.
const CACHE_BYTES: usize = 64 * 1024 * 1024;

/// The image types the proxy serves. Never SVG, which can carry script.
const IMAGE_TYPES: [&str; 5] = [
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "image/avif",
];

/// An `mxc://server/media_id` URI, checked to hold only the characters the
/// spec allows, so it is safe in a path.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Mxc {
    pub server: String,
    pub id: String,
}

impl Mxc {
    pub fn parse(uri: &str) -> Option<Self> {
        let (server, id) = uri.strip_prefix("mxc://")?.split_once('/')?;
        Self::new(server, id)
    }

    pub fn new(server: &str, id: &str) -> Option<Self> {
        let server_ok = !server.is_empty()
            && server.len() <= 255
            && server
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'));
        let id_ok = !id.is_empty()
            && id.len() <= 255
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'));
        (server_ok && id_ok).then(|| Self {
            server: server.to_owned(),
            id: id.to_owned(),
        })
    }

    /// The hub's URL for this file at `size`.
    pub fn url(&self, size: Size) -> String {
        format!(
            "/chat/media/{}/{}?size={}",
            self.server,
            self.id,
            size.as_str()
        )
    }
}

impl fmt::Display for Mxc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "mxc://{}/{}", self.server, self.id)
    }
}

/// The sizes the proxy serves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Size {
    /// 96 × 96, cropped: avatars and emoji.
    Avatar,
    /// Fits 800 × 600: an image in a message.
    Thumb,
    /// The file itself, up to [`MAX_BYTES`].
    Full,
}

impl Size {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Avatar => "avatar",
            Self::Thumb => "thumb",
            Self::Full => "full",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "avatar" => Some(Self::Avatar),
            "thumb" => Some(Self::Thumb),
            "full" => Some(Self::Full),
            _ => None,
        }
    }

    fn request(self) -> MediaSize {
        match self {
            Self::Avatar => MediaSize::Crop(96, 96),
            Self::Thumb => MediaSize::Scale(800, 600),
            Self::Full => MediaSize::Original,
        }
    }
}

/// A file ready to serve.
#[derive(Clone, Debug)]
pub struct File {
    pub content_type: &'static str,
    pub bytes: Bytes,
}

/// Why a file is not served.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// Not referred to by a listed room, or gone from the homeserver.
    NotFound,
    /// Larger than [`MAX_BYTES`], or not an image.
    Unsuitable,
    /// The homeserver did not answer.
    Unavailable,
}

/// Fetches and caches media for the proxy.
pub struct MediaCache {
    client: Option<Client>,
    cache: Mutex<Lru>,
}

#[derive(Default)]
struct Lru {
    entries: HashMap<(Mxc, Size), File>,
    order: VecDeque<(Mxc, Size)>,
    bytes: usize,
}

impl Lru {
    fn get(&mut self, key: &(Mxc, Size)) -> Option<File> {
        let file = self.entries.get(key)?.clone();
        if let Some(at) = self.order.iter().position(|k| k == key) {
            let key = self.order.remove(at).expect("the position exists");
            self.order.push_back(key);
        }
        Some(file)
    }

    fn put(&mut self, key: (Mxc, Size), file: File) {
        if self.entries.contains_key(&key) {
            return;
        }
        self.bytes += file.bytes.len();
        self.entries.insert(key.clone(), file);
        self.order.push_back(key);
        while self.bytes > CACHE_BYTES {
            let Some(old) = self.order.pop_front() else {
                break;
            };
            if let Some(file) = self.entries.remove(&old) {
                self.bytes -= file.bytes.len();
            }
        }
    }
}

impl MediaCache {
    pub fn new(client: Option<Client>) -> Self {
        Self {
            client,
            cache: Mutex::new(Lru::default()),
        }
    }

    /// The file at `size`. The caller has checked that a listed room refers
    /// to `mxc`.
    pub async fn get(&self, mxc: &Mxc, size: Size) -> Result<File, Refused> {
        let key = (mxc.clone(), size);
        if let Some(file) = self.cache.lock().expect("not poisoned").get(&key) {
            return Ok(file);
        }
        let client = self.client.as_ref().ok_or(Refused::Unavailable)?;
        let media = match client
            .media(&mxc.server, &mxc.id, size.request(), MAX_BYTES)
            .await
        {
            Ok(media) => media,
            Err(MatrixError::TooLarge) => return Err(Refused::Unsuitable),
            Err(MatrixError::Api { status: 404, .. }) => return Err(Refused::NotFound),
            // A server that cannot thumbnail this file: try the file itself.
            Err(MatrixError::Api { status: 400, .. }) if size != Size::Full => {
                return Box::pin(self.get(mxc, Size::Full)).await;
            }
            Err(error) => {
                tracing::warn!(%error, %mxc, "could not fetch media");
                return Err(Refused::Unavailable);
            }
        };
        let content_type = IMAGE_TYPES
            .into_iter()
            .find(|t| *t == media.content_type)
            .ok_or(Refused::Unsuitable)?;
        let file = File {
            content_type,
            bytes: media.bytes,
        };
        self.cache
            .lock()
            .expect("not poisoned")
            .put(key, file.clone());
        Ok(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_well_formed_mxc_uris_are_accepted() {
        let mxc = Mxc::parse("mxc://slopkit.dev/AbC_12-x").unwrap();
        assert_eq!(
            mxc.url(Size::Thumb),
            "/chat/media/slopkit.dev/AbC_12-x?size=thumb"
        );
        for bad in [
            "https://slopkit.dev/x",
            "mxc://slopkit.dev/",
            "mxc:///abc",
            "mxc://slopkit.dev/../../etc",
            "mxc://evil.example/a?b",
            "mxc://evil example/a",
            "mxc://slopkit.dev/a/b",
        ] {
            assert_eq!(Mxc::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_cache_drops_the_oldest_files_past_its_budget() {
        let mut lru = Lru::default();
        let big = || File {
            content_type: "image/png",
            bytes: Bytes::from(vec![0; CACHE_BYTES / 3 + 1]),
        };
        let key = |n: &str| (Mxc::new("s", n).unwrap(), Size::Thumb);
        lru.put(key("a"), big());
        lru.put(key("b"), big());
        assert!(lru.get(&key("a")).is_some(), "a is now the newest");
        lru.put(key("c"), big());
        assert!(lru.get(&key("b")).is_none());
        assert!(lru.get(&key("a")).is_some());
        assert!(lru.bytes <= CACHE_BYTES);
    }
}
