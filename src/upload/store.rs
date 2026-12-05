//! Where Upload files live: the bucket Push provides, behind [`Store`] so
//! tests use [`Memory`].
//!
//! The bucket is private and its endpoint is only reachable inside the
//! cluster, so the hub reads objects itself and serves them from
//! `/uploads/…`. Requests are signed with `SigV4` (`rusty_s3`) and sent with
//! `reqwest`, path-style.

use std::{collections::HashMap, sync::Mutex, time::Duration};

use anyhow::{Context as _, bail};
use async_trait::async_trait;
use bytes::Bytes;
use rusty_s3::{Bucket, Credentials, S3Action, UrlStyle};
use url::Url;

/// Object storage as the hub uses it: whole objects by key.
#[async_trait]
pub trait Store: Send + Sync {
    async fn put(&self, key: &str, bytes: Vec<u8>, content_type: &str) -> anyhow::Result<()>;
    /// The object, or `None` when there is none under `key`.
    async fn get(&self, key: &str) -> anyhow::Result<Option<Bytes>>;
    /// Removes the object; removing a missing one succeeds.
    async fn delete(&self, key: &str) -> anyhow::Result<()>;
}

/// The bucket's settings, from `S3_ENDPOINT`, `S3_BUCKET`,
/// `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY` and `S3_REGION`.
#[derive(Clone)]
pub struct S3Config {
    pub endpoint: Url,
    pub bucket: String,
    pub access_key_id: String,
    pub secret_access_key: String,
    pub region: String,
}

impl std::fmt::Debug for S3Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("S3Config")
            .field("endpoint", &self.endpoint.as_str())
            .field("bucket", &self.bucket)
            .field("region", &self.region)
            .finish_non_exhaustive()
    }
}

impl S3Config {
    /// The settings from the environment with `prefix` (`S3_` in the
    /// cluster), or `None` when the endpoint or bucket is unset.
    pub fn from_env(prefix: &str) -> anyhow::Result<Option<Self>> {
        let var = |name: &str| {
            std::env::var(format!("{prefix}{name}"))
                .ok()
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let (Some(endpoint), Some(bucket)) = (var("ENDPOINT"), var("BUCKET")) else {
            return Ok(None);
        };
        Ok(Some(Self {
            endpoint: Url::parse(&endpoint).with_context(|| format!("{prefix}ENDPOINT"))?,
            bucket,
            access_key_id: var("ACCESS_KEY_ID")
                .with_context(|| format!("{prefix}ACCESS_KEY_ID is not set"))?,
            secret_access_key: var("SECRET_ACCESS_KEY")
                .with_context(|| format!("{prefix}SECRET_ACCESS_KEY is not set"))?,
            region: var("REGION").unwrap_or_else(|| "garage".to_owned()),
        }))
    }
}

/// How long a signed request stays valid; it is sent at once.
const SIGNED_FOR: Duration = Duration::from_secs(60);

/// The Push bucket.
pub struct S3 {
    bucket: Bucket,
    credentials: Credentials,
    http: reqwest::Client,
}

impl S3 {
    pub fn new(config: &S3Config) -> anyhow::Result<Self> {
        Ok(Self {
            bucket: Bucket::new(
                config.endpoint.clone(),
                UrlStyle::Path,
                config.bucket.clone(),
                config.region.clone(),
            )
            .context("S3_ENDPOINT")?,
            credentials: Credentials::new(&config.access_key_id, &config.secret_access_key),
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(30))
                .build()?,
        })
    }
}

#[async_trait]
impl Store for S3 {
    async fn put(&self, key: &str, bytes: Vec<u8>, content_type: &str) -> anyhow::Result<()> {
        let url = self
            .bucket
            .put_object(Some(&self.credentials), key)
            .sign(SIGNED_FOR);
        let response = self
            .http
            .put(url)
            .header("content-type", content_type)
            .body(bytes)
            .send()
            .await
            .context("S3 PUT")?;
        if !response.status().is_success() {
            bail!(
                "S3 PUT {key}: {} {}",
                response.status(),
                response.text().await.unwrap_or_default()
            );
        }
        Ok(())
    }

    async fn get(&self, key: &str) -> anyhow::Result<Option<Bytes>> {
        let url = self
            .bucket
            .get_object(Some(&self.credentials), key)
            .sign(SIGNED_FOR);
        let response = self.http.get(url).send().await.context("S3 GET")?;
        match response.status().as_u16() {
            200 => Ok(Some(response.bytes().await.context("S3 GET body")?)),
            404 => Ok(None),
            status => bail!(
                "S3 GET {key}: {status} {}",
                response.text().await.unwrap_or_default()
            ),
        }
    }

    async fn delete(&self, key: &str) -> anyhow::Result<()> {
        let url = self
            .bucket
            .delete_object(Some(&self.credentials), key)
            .sign(SIGNED_FOR);
        let response = self.http.delete(url).send().await.context("S3 DELETE")?;
        if !response.status().is_success() && response.status().as_u16() != 404 {
            bail!(
                "S3 DELETE {key}: {} {}",
                response.status(),
                response.text().await.unwrap_or_default()
            );
        }
        Ok(())
    }
}

/// An in-memory store for tests and local runs without a bucket.
#[derive(Default)]
pub struct Memory {
    objects: Mutex<HashMap<String, (Bytes, String)>>,
}

impl Memory {
    /// The keys stored, sorted.
    pub fn keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self.objects.lock().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    }
}

#[async_trait]
impl Store for Memory {
    async fn put(&self, key: &str, bytes: Vec<u8>, content_type: &str) -> anyhow::Result<()> {
        self.objects.lock().unwrap().insert(
            key.to_owned(),
            (Bytes::from(bytes), content_type.to_owned()),
        );
        Ok(())
    }

    async fn get(&self, key: &str) -> anyhow::Result<Option<Bytes>> {
        Ok(self
            .objects
            .lock()
            .unwrap()
            .get(key)
            .map(|(b, _)| b.clone()))
    }

    async fn delete(&self, key: &str) -> anyhow::Result<()> {
        self.objects.lock().unwrap().remove(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn round_trip(store: &dyn Store) {
        let key = format!("uploads/test-{}.png", uuid::Uuid::new_v4());
        assert_eq!(store.get(&key).await.unwrap(), None, "missing at first");
        store
            .put(&key, b"\x89PNG fake".to_vec(), "image/png")
            .await
            .unwrap();
        assert_eq!(
            store.get(&key).await.unwrap().as_deref(),
            Some(&b"\x89PNG fake"[..])
        );
        store.delete(&key).await.unwrap();
        assert_eq!(store.get(&key).await.unwrap(), None, "gone");
        store.delete(&key).await.unwrap();
    }

    #[tokio::test]
    async fn memory_round_trip() {
        round_trip(&Memory::default()).await;
    }

    /// Against a real S3 server: `scripts/ci.sh test` starts Garage (what
    /// Push runs) and sets `S3_TEST_*`. Without them the test passes
    /// without checking, unless `COMMUNITY_REQUIRE_S3` is set, as it is in CI.
    #[tokio::test]
    async fn s3_round_trip() {
        let Some(config) = S3Config::from_env("S3_TEST_").unwrap() else {
            assert!(
                std::env::var_os("COMMUNITY_REQUIRE_S3").is_none(),
                "COMMUNITY_REQUIRE_S3 is set but S3_TEST_ENDPOINT is not"
            );
            eprintln!("S3_TEST_ENDPOINT unset; skipping the S3 round trip");
            return;
        };
        round_trip(&S3::new(&config).unwrap()).await;
    }

    #[test]
    fn secrets_stay_out_of_debug_output() {
        let config = S3Config {
            endpoint: Url::parse("http://garage.garage.svc:3900").unwrap(),
            bucket: "b".into(),
            access_key_id: "GKid".into(),
            secret_access_key: "very-secret".into(),
            region: "garage".into(),
        };
        let debug = format!("{config:?}");
        assert!(
            !debug.contains("very-secret") && !debug.contains("GKid"),
            "{debug}"
        );
    }
}
