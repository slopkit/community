//! API keys: a Member's signed token for the JSON API under `/api/v1`.
//!
//! A key is a JWT (HS256, signed with `API_KEY_SECRET`) whose claims say who
//! it acts as and what it may do:
//!
//! - `iss`: the hub's origin; `aud`: [`AUDIENCE`].
//! - `sub`: the Member's id; `jti`: the key's row in `api_keys`.
//! - `scope`: Permission names separated by spaces (`suggestion.create
//!   comment.create`), each one of [`SCOPES`].
//! - `iat`, and `exp` unless the key never expires.
//!
//! A key narrows, it never widens: the request's grants are the Member's
//! Roles' grants that a scope names ([`crate::access::access`]). A key with
//! `suggestion.create` still writes under the three-Suggestion cap unless the
//! Member is a Contributor, and a Member who loses a Role loses it through
//! their keys too.
//!
//! The token is shown once and never stored. Revoking the row, or deleting
//! the Member, stops it at once.

use std::{collections::BTreeSet, fmt};

use chrono::{DateTime, Duration, Utc};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::access::{
    Permission,
    permission::{COMMENT, PROJECT, SUGGESTION, VOTE},
};

/// The `aud` every key carries: the JSON API, not anything else that might
/// share the secret one day.
pub const AUDIENCE: &str = "mob-api";

/// The Permissions a key may carry, in the order the form lists them. Only
/// what the API serves: managing Roles, Projects or other keys is not a
/// thing a key can do.
pub const SCOPES: &[Permission] = &[
    SUGGESTION.read(),
    SUGGESTION.create(),
    COMMENT.read(),
    COMMENT.create(),
    VOTE.create(),
    VOTE.delete(),
    PROJECT.read(),
];

/// What each scope lets a key do, for the form.
pub fn describe(scope: Permission) -> &'static str {
    match scope.name().as_str() {
        "suggestion.read" => "Read and search Suggestions",
        "suggestion.create" => "Write Suggestions",
        "comment.read" => "Read Comments",
        "comment.create" => "Write Comments",
        "vote.create" => "Vote for Suggestions",
        "vote.delete" => "Revoke your Votes",
        "project.read" => "List Projects",
        _ => "",
    }
}

/// How long a new key lives, as offered by the form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifetime {
    Days(i64),
    Never,
}

impl Lifetime {
    pub const CHOICES: [(&'static str, &'static str, Self); 4] = [
        ("30", "30 days", Self::Days(30)),
        ("90", "90 days", Self::Days(90)),
        ("365", "One year", Self::Days(365)),
        ("never", "Never expires", Self::Never),
    ];

    pub fn parse(value: &str) -> Option<Self> {
        Self::CHOICES
            .iter()
            .find(|(key, _, _)| *key == value)
            .map(|(_, _, lifetime)| *lifetime)
    }

    fn expires(self, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        match self {
            Self::Days(days) => Some(now + Duration::days(days)),
            Self::Never => None,
        }
    }
}

/// The HMAC secret keys are signed with.
#[derive(Clone)]
pub struct Signer {
    secret: Vec<u8>,
    issuer: String,
}

impl fmt::Debug for Signer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Signer")
            .field("issuer", &self.issuer)
            .finish_non_exhaustive()
    }
}

impl Signer {
    /// `secret` is `API_KEY_SECRET`; `issuer` the hub's origin.
    pub fn new(secret: impl Into<Vec<u8>>, issuer: impl Into<String>) -> Self {
        Self {
            secret: secret.into(),
            issuer: issuer.into(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Claims {
    iss: String,
    aud: String,
    sub: Uuid,
    jti: Uuid,
    scope: String,
    iat: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    exp: Option<i64>,
}

/// A request authenticated by a key: who it acts as and what it may use.
/// [`crate::auth::authentication`] puts it in the request context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyAuth {
    pub key_id: Uuid,
    pub member_id: Uuid,
    pub scopes: BTreeSet<Permission>,
}

impl KeyAuth {
    pub fn permits(&self, permission: Permission) -> bool {
        self.scopes.contains(&permission)
    }
}

/// Why a token was refused. The message goes back to the caller.
#[derive(Debug, PartialEq, Eq)]
pub enum Invalid {
    /// Not a key this hub signed, or a claim is wrong.
    Malformed,
    Expired,
    /// Revoked, unknown, or its Member is gone.
    Revoked,
}

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Malformed => "The API key is not valid.",
            Self::Expired => "The API key has expired.",
            Self::Revoked => "The API key has been revoked.",
        })
    }
}

/// Parses a `scope` claim or form list into Permissions; `None` when any
/// name is not one of [`SCOPES`].
pub fn parse_scopes<'a>(names: impl IntoIterator<Item = &'a str>) -> Option<BTreeSet<Permission>> {
    names
        .into_iter()
        .filter(|name| !name.is_empty())
        .map(|name| SCOPES.iter().copied().find(|p| p.name() == name))
        .collect()
}

fn scope_claim(scopes: &BTreeSet<Permission>) -> String {
    // Catalog order, so the claim reads the same way the form lists it.
    SCOPES
        .iter()
        .filter(|p| scopes.contains(p))
        .map(|p| p.name())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A key as `/account/api-keys` lists it.
#[derive(Clone, Debug, FromRow)]
pub struct ApiKey {
    pub id: Uuid,
    pub member_id: Uuid,
    pub name: String,
    pub scopes: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
}

impl ApiKey {
    pub fn is_active(&self, now: DateTime<Utc>) -> bool {
        self.revoked_at.is_none() && self.expires_at.is_none_or(|at| at > now)
    }
}

const COLUMNS: &str =
    "id, member_id, name, scopes, created_at, expires_at, last_used_at, revoked_at";

/// The longest name a key may have.
pub const NAME_MAX: usize = 80;

/// Stores a key for `member` and returns its row and the token, which is
/// shown once. `scopes` must not be empty.
pub async fn create(
    pool: &PgPool,
    signer: &Signer,
    member: Uuid,
    name: &str,
    scopes: &BTreeSet<Permission>,
    lifetime: Lifetime,
) -> anyhow::Result<(ApiKey, String)> {
    anyhow::ensure!(!scopes.is_empty(), "an API key needs at least one scope");
    let now = Utc::now();
    let expires_at = lifetime.expires(now);
    let names: Vec<String> = scope_claim(scopes).split(' ').map(str::to_owned).collect();
    let key: ApiKey = sqlx::query_as(&format!(
        "INSERT INTO api_keys (member_id, name, scopes, created_at, expires_at)
         VALUES ($1, $2, $3, $4, $5) RETURNING {COLUMNS}"
    ))
    .bind(member)
    .bind(name)
    .bind(&names)
    .bind(now)
    .bind(expires_at)
    .fetch_one(pool)
    .await?;
    let token = sign(signer, &key, now)?;
    Ok((key, token))
}

fn sign(signer: &Signer, key: &ApiKey, now: DateTime<Utc>) -> anyhow::Result<String> {
    let claims = Claims {
        iss: signer.issuer.clone(),
        aud: AUDIENCE.to_owned(),
        sub: key.member_id,
        jti: key.id,
        scope: key.scopes.join(" "),
        iat: now.timestamp(),
        exp: key.expires_at.map(|at| at.timestamp()),
    };
    Ok(jsonwebtoken::encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(&signer.secret),
    )?)
}

/// Checks a token's signature and claims, without the database.
fn decode(signer: &Signer, token: &str, now: i64) -> Result<Claims, Invalid> {
    let mut validation = Validation::new(Algorithm::HS256);
    validation.set_issuer(&[&signer.issuer]);
    validation.set_audience(&[AUDIENCE]);
    validation.set_required_spec_claims(&["iss", "aud", "sub"]);
    // `exp` is optional, so it is checked here rather than by the library,
    // which would refuse a key without one.
    validation.validate_exp = false;
    let claims = jsonwebtoken::decode::<Claims>(
        token,
        &DecodingKey::from_secret(&signer.secret),
        &validation,
    )
    .map_err(|_| Invalid::Malformed)?
    .claims;
    if claims.exp.is_some_and(|exp| exp <= now) {
        return Err(Invalid::Expired);
    }
    Ok(claims)
}

/// The [`KeyAuth`] of `token`: a valid signature and claims, a row that is
/// neither revoked nor expired, and a Member who is not deleted. Marks the
/// key as used.
pub async fn verify(
    pool: &PgPool,
    signer: &Signer,
    token: &str,
) -> anyhow::Result<Result<KeyAuth, Invalid>> {
    let claims = match decode(signer, token, Utc::now().timestamp()) {
        Ok(claims) => claims,
        Err(invalid) => return Ok(Err(invalid)),
    };
    let Some(scopes) = parse_scopes(claims.scope.split(' ')) else {
        return Ok(Err(Invalid::Malformed));
    };
    if scopes.is_empty() {
        return Ok(Err(Invalid::Malformed));
    }
    // One statement: the key is live, belongs to `sub`, and its Member is not
    // deleted; and it is marked as used.
    let live: Option<Vec<String>> = sqlx::query_scalar(
        "UPDATE api_keys k SET last_used_at = now()
         FROM members m
         WHERE k.id = $1 AND k.member_id = $2 AND m.id = k.member_id
           AND k.revoked_at IS NULL
           AND (k.expires_at IS NULL OR k.expires_at > now())
           AND m.deleted_at IS NULL
         RETURNING k.scopes",
    )
    .bind(claims.jti)
    .bind(claims.sub)
    .fetch_optional(pool)
    .await?;
    let Some(stored) = live else {
        return Ok(Err(Invalid::Revoked));
    };
    // The row is the authority; the claim can only name what it holds.
    let Some(stored) = parse_scopes(stored.iter().map(String::as_str)) else {
        return Ok(Err(Invalid::Malformed));
    };
    if !scopes.is_subset(&stored) {
        return Ok(Err(Invalid::Malformed));
    }
    Ok(Ok(KeyAuth {
        key_id: claims.jti,
        member_id: claims.sub,
        scopes,
    }))
}

/// `member`'s keys, newest first, revoked ones included.
pub async fn list(pool: &PgPool, member: Uuid) -> sqlx::Result<Vec<ApiKey>> {
    sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM api_keys WHERE member_id = $1 ORDER BY created_at DESC"
    ))
    .bind(member)
    .fetch_all(pool)
    .await
}

pub async fn find(pool: &PgPool, id: Uuid) -> sqlx::Result<Option<ApiKey>> {
    sqlx::query_as(&format!("SELECT {COLUMNS} FROM api_keys WHERE id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// Revokes the key; returns whether it was live until now.
pub async fn revoke(pool: &PgPool, id: Uuid) -> sqlx::Result<bool> {
    let done =
        sqlx::query("UPDATE api_keys SET revoked_at = now() WHERE id = $1 AND revoked_at IS NULL")
            .bind(id)
            .execute(pool)
            .await?;
    Ok(done.rows_affected() > 0)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const SECRET: &str = "test-api-key-secret";

    fn signer() -> Signer {
        Signer::new(SECRET, "http://localhost:3000")
    }

    fn key(scopes: &[&str], expires_at: Option<DateTime<Utc>>) -> ApiKey {
        ApiKey {
            id: Uuid::from_u128(7),
            member_id: Uuid::from_u128(1),
            name: "bot".into(),
            scopes: scopes.iter().map(|s| (*s).to_owned()).collect(),
            created_at: Utc::now(),
            expires_at,
            last_used_at: None,
            revoked_at: None,
        }
    }

    #[test]
    fn a_signed_key_decodes_to_its_claims() {
        let now = Utc::now();
        let token = sign(
            &signer(),
            &key(&["suggestion.create", "comment.create"], None),
            now,
        )
        .unwrap();
        let claims = decode(&signer(), &token, now.timestamp()).unwrap();
        assert_eq!(claims.sub, Uuid::from_u128(1));
        assert_eq!(claims.jti, Uuid::from_u128(7));
        assert_eq!(claims.scope, "suggestion.create comment.create");
        assert_eq!(claims.aud, AUDIENCE);
        assert_eq!(claims.exp, None);
    }

    #[test]
    fn another_secret_or_issuer_is_refused() {
        let now = Utc::now();
        let token = sign(&signer(), &key(&["suggestion.read"], None), now).unwrap();
        let other = Signer::new("another", "http://localhost:3000");
        assert_eq!(
            decode(&other, &token, now.timestamp()).unwrap_err(),
            Invalid::Malformed
        );
        let elsewhere = Signer::new(SECRET, "https://elsewhere.example");
        assert_eq!(
            decode(&elsewhere, &token, now.timestamp()).unwrap_err(),
            Invalid::Malformed
        );
        assert_eq!(
            decode(&signer(), "not.a.jwt", now.timestamp()).unwrap_err(),
            Invalid::Malformed
        );
    }

    #[test]
    fn an_expired_key_is_refused() {
        let now = Utc::now();
        let token = sign(
            &signer(),
            &key(&["suggestion.read"], Some(now - Duration::seconds(1))),
            now,
        )
        .unwrap();
        assert_eq!(
            decode(&signer(), &token, now.timestamp()).unwrap_err(),
            Invalid::Expired
        );
    }

    #[test]
    fn only_api_permissions_are_scopes() {
        assert!(parse_scopes(["suggestion.create", "vote.create"]).is_some());
        assert!(parse_scopes(["roles.manage"]).is_none());
        assert!(parse_scopes(["suggestion.status"]).is_none());
        assert!(parse_scopes(["api_key.create"]).is_none());
        assert_eq!(parse_scopes([""]).unwrap().len(), 0);
    }

    #[test]
    fn every_scope_is_described() {
        for scope in SCOPES {
            assert!(!describe(*scope).is_empty(), "{scope}");
        }
    }
}
