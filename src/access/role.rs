//! Roles in the database: what each grants and who holds it.
//!
//! Guest is held by everyone and Member by every signed-in Member; neither is
//! ever stored in `member_roles`. Contributor, Admin and Roles made on the
//! Roles screen are given to Members one by one.

use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::{
    engine::Grant,
    permission::{Permission, ROLES_MANAGE},
    rule::Rule,
};

pub const GUEST: &str = "guest";
pub const MEMBER: &str = "member";
pub const CONTRIBUTOR: &str = "contributor";
pub const ADMIN: &str = "admin";

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Role {
    pub id: Uuid,
    /// Set on the four built-in Roles.
    pub key: Option<String>,
    pub name: String,
    pub description: String,
    /// How many Permissions it grants.
    pub grant_count: i64,
}

impl Role {
    /// Guest and Member: held without being given, so never given or taken.
    pub fn is_implicit(&self) -> bool {
        matches!(self.key.as_deref(), Some(GUEST | MEMBER))
    }

    /// Who holds the Role, in words.
    pub fn held_by(&self) -> &str {
        match self.key.as_deref() {
            Some(GUEST) => "held by everyone, signed in or not",
            Some(MEMBER) => "given to every signed-in person",
            _ => "given to Members by an Admin",
        }
    }
}

/// A grant as the Roles screen shows it. `permission` is the stored name, so
/// a grant of a Permission this build no longer knows still shows (and can be
/// removed).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredGrant {
    pub permission: String,
    pub rules: Vec<Rule>,
}

impl StoredGrant {
    pub fn parsed(&self) -> Option<Permission> {
        Permission::parse(&self.permission)
    }
}

const ROLE_COLUMNS: &str = "r.id, r.key, r.name, r.description,
    (SELECT count(*) FROM role_grants g WHERE g.role_id = r.id) AS grant_count";

/// Every Role, built-in ones first.
pub async fn list(pool: &PgPool) -> sqlx::Result<Vec<Role>> {
    sqlx::query_as(&format!(
        "SELECT {ROLE_COLUMNS} FROM roles r ORDER BY r.position, lower(r.name)"
    ))
    .fetch_all(pool)
    .await
}

pub async fn find(pool: &PgPool, id: Uuid) -> sqlx::Result<Option<Role>> {
    sqlx::query_as(&format!(
        "SELECT {ROLE_COLUMNS} FROM roles r WHERE r.id = $1"
    ))
    .bind(id)
    .fetch_optional(pool)
    .await
}

pub async fn by_key(pool: &PgPool, key: &str) -> sqlx::Result<Option<Role>> {
    sqlx::query_as(&format!(
        "SELECT {ROLE_COLUMNS} FROM roles r WHERE r.key = $1"
    ))
    .bind(key)
    .fetch_optional(pool)
    .await
}

/// What one Role grants, in catalog order (unknown names last).
pub async fn grants_of(pool: &PgPool, role_id: Uuid) -> sqlx::Result<Vec<StoredGrant>> {
    let rows: Vec<(String, Vec<String>)> =
        sqlx::query_as("SELECT permission, rules FROM role_grants WHERE role_id = $1")
            .bind(role_id)
            .fetch_all(pool)
            .await?;
    let mut grants: Vec<StoredGrant> = rows
        .into_iter()
        .map(|(permission, rules)| {
            let mut rules: Vec<Rule> = rules.iter().map(|key| Rule::parse(key)).collect();
            rules.sort();
            StoredGrant { permission, rules }
        })
        .collect();
    grants.sort_by_key(|grant| catalog_position(&grant.permission));
    Ok(grants)
}

fn catalog_position(name: &str) -> (usize, String) {
    let position = super::permission::CATALOG
        .iter()
        .position(|p| p.to_string() == name)
        .unwrap_or(usize::MAX);
    (position, name.to_owned())
}

/// The flattened grants of everything `member` holds: Guest always, Member
/// and their given Roles once signed in.
pub async fn grants_for(pool: &PgPool, member: Option<Uuid>) -> sqlx::Result<Vec<Grant>> {
    let rows: Vec<(String, Vec<String>)> = sqlx::query_as(
        "SELECT g.permission, g.rules
         FROM role_grants g JOIN roles r ON r.id = g.role_id
         WHERE r.key = 'guest'
            OR ($1::uuid IS NOT NULL AND (
                   r.key = 'member'
                OR r.id IN (SELECT role_id FROM member_roles WHERE member_id = $1)))",
    )
    .bind(member)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(name, rules)| {
            let Some(permission) = Permission::parse(&name) else {
                tracing::warn!(permission = %name, "ignored a grant of an unknown Permission");
                return None;
            };
            Some(Grant::new(
                permission,
                rules.iter().map(|key| Rule::parse(key)),
            ))
        })
        .collect())
}

/// Why a change on the Roles screen was refused. The message is shown.
#[derive(Debug, PartialEq, Eq)]
pub enum RoleError {
    BlankName,
    NameTaken,
    NoSuchRole,
    Implicit,
    /// Removing `roles.manage` from Admin would lock everyone out.
    LastWayIn,
}

impl std::fmt::Display for RoleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::BlankName => "Give the role a name.",
            Self::NameTaken => "A role with that name exists already.",
            Self::NoSuchRole => "That role no longer exists.",
            Self::Implicit => "Guest and Member are held by everyone they describe.",
            Self::LastWayIn => "Admin keeps roles.manage, or nobody could manage roles.",
        })
    }
}

impl std::error::Error for RoleError {}

/// Either a refusal to show, or a database failure.
#[derive(Debug)]
pub enum ChangeError {
    Refused(RoleError),
    Database(sqlx::Error),
}

impl From<sqlx::Error> for ChangeError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

impl From<RoleError> for ChangeError {
    fn from(error: RoleError) -> Self {
        Self::Refused(error)
    }
}

/// Makes a Role that grants nothing yet.
pub async fn create(pool: &PgPool, name: &str, description: &str) -> Result<Role, ChangeError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(RoleError::BlankName.into());
    }
    let id: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO roles (name, description) VALUES ($1, $2)
         ON CONFLICT ((lower(name))) DO NOTHING RETURNING id",
    )
    .bind(name)
    .bind(description.trim())
    .fetch_optional(pool)
    .await?;
    let id = id.ok_or(RoleError::NameTaken)?;
    Ok(find(pool, id).await?.ok_or(RoleError::NoSuchRole)?)
}

/// Grants `permission` through `role` with `rules`, replacing the Rules of
/// an earlier grant of the same Permission.
pub async fn set_grant(
    pool: &PgPool,
    role: Uuid,
    permission: Permission,
    rules: &[Rule],
) -> Result<(), ChangeError> {
    let mut rules = rules.to_vec();
    rules.sort();
    rules.dedup();
    let keys: Vec<&str> = rules.iter().map(Rule::key).collect();
    let done = sqlx::query(
        "INSERT INTO role_grants (role_id, permission, rules)
         SELECT id, $2, $3 FROM roles WHERE id = $1
         ON CONFLICT (role_id, permission) DO UPDATE SET rules = EXCLUDED.rules",
    )
    .bind(role)
    .bind(permission.name())
    .bind(&keys)
    .execute(pool)
    .await?;
    if done.rows_affected() == 0 {
        return Err(RoleError::NoSuchRole.into());
    }
    Ok(())
}

/// Stops `role` granting the Permission called `permission`.
pub async fn remove_grant(pool: &PgPool, role: Uuid, permission: &str) -> Result<(), ChangeError> {
    let target = find(pool, role).await?.ok_or(RoleError::NoSuchRole)?;
    if target.key.as_deref() == Some(ADMIN) && permission == ROLES_MANAGE.name() {
        return Err(RoleError::LastWayIn.into());
    }
    sqlx::query("DELETE FROM role_grants WHERE role_id = $1 AND permission = $2")
        .bind(role)
        .bind(permission)
        .execute(pool)
        .await?;
    Ok(())
}

/// Gives `role` to `member`. Giving it twice is harmless.
pub async fn assign(pool: &PgPool, member: Uuid, role: Uuid) -> Result<(), ChangeError> {
    let target = find(pool, role).await?.ok_or(RoleError::NoSuchRole)?;
    if target.is_implicit() {
        return Err(RoleError::Implicit.into());
    }
    sqlx::query(
        "INSERT INTO member_roles (member_id, role_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(member)
    .bind(role)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn unassign(pool: &PgPool, member: Uuid, role: Uuid) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM member_roles WHERE member_id = $1 AND role_id = $2")
        .bind(member)
        .bind(role)
        .execute(pool)
        .await?;
    Ok(())
}

/// Gives Admin to every Member whose email address is in `emails`
/// (lowercase). Returns how many Members newly became Admins. The hub's first
/// Admins come from `ADMIN_EMAILS`; it never takes Admin away.
pub async fn bootstrap_admins(pool: &PgPool, emails: &[String]) -> sqlx::Result<u64> {
    if emails.is_empty() {
        return Ok(0);
    }
    let done = sqlx::query(
        "INSERT INTO member_roles (member_id, role_id)
         SELECT m.id, r.id FROM members m, roles r
         WHERE r.key = 'admin' AND m.deleted_at IS NULL AND lower(m.email) = ANY($1)
         ON CONFLICT DO NOTHING",
    )
    .bind(emails)
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

/// A Member as the Roles screen lists them.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct MemberRoles {
    pub id: Uuid,
    pub username: String,
    pub image_url: Option<String>,
    pub joined: chrono::DateTime<chrono::Utc>,
    /// The Roles given to them, as `(id, name)`, by Role order.
    #[sqlx(skip)]
    pub roles: Vec<(Uuid, String)>,
}

/// Up to `limit` Members whose username contains `query` (any case), those
/// with given Roles first, then by username.
pub async fn members(pool: &PgPool, query: &str, limit: i64) -> sqlx::Result<Vec<MemberRoles>> {
    let pattern = format!(
        "%{}%",
        query
            .trim()
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    );
    let mut members: Vec<MemberRoles> = sqlx::query_as(
        "SELECT m.id, m.username, m.image_url, m.created_at AS joined
         FROM members m
         WHERE m.deleted_at IS NULL AND m.username IS NOT NULL AND m.username ILIKE $1
         ORDER BY EXISTS (SELECT 1 FROM member_roles mr WHERE mr.member_id = m.id) DESC,
                  lower(m.username)
         LIMIT $2",
    )
    .bind(&pattern)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    let ids: Vec<Uuid> = members.iter().map(|m| m.id).collect();
    let held: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT mr.member_id, r.id, r.name
         FROM member_roles mr JOIN roles r ON r.id = mr.role_id
         WHERE mr.member_id = ANY($1)
         ORDER BY r.position, lower(r.name)",
    )
    .bind(&ids)
    .fetch_all(pool)
    .await?;
    for member in &mut members {
        member.roles = held
            .iter()
            .filter(|(owner, _, _)| *owner == member.id)
            .map(|(_, id, name)| (*id, name.clone()))
            .collect();
    }
    Ok(members)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        access::permission::{PROJECT, SUGGESTION},
        auth::backend::ClerkUser,
        member,
    };

    async fn member_with(pool: &PgPool, name: &str, email: &str) -> Uuid {
        member::upsert(
            pool,
            &ClerkUser {
                id: format!("user_{name}"),
                username: Some(name.into()),
                email: Some(email.into()),
                image_url: None,
                updated_at: 1,
            },
        )
        .await
        .unwrap()
        .id
    }

    async fn role(pool: &PgPool, key: &str) -> Role {
        by_key(pool, key).await.unwrap().unwrap()
    }

    fn has(grants: &[Grant], permission: Permission) -> bool {
        grants.iter().any(|grant| grant.permission == permission)
    }

    #[sqlx::test]
    async fn the_four_roles_are_seeded(pool: PgPool) {
        let names: Vec<String> = list(&pool)
            .await
            .unwrap()
            .into_iter()
            .map(|r| r.name)
            .collect();
        assert_eq!(names, ["Guest", "Member", "Contributor", "Admin"]);
        let member = role(&pool, MEMBER).await;
        let grants = grants_of(&pool, member.id).await.unwrap();
        let delete = grants
            .iter()
            .find(|g| g.permission == "suggestion.delete")
            .unwrap();
        assert_eq!(delete.rules, [Rule::Own, Rule::OpenWithoutComments]);
    }

    #[sqlx::test]
    async fn every_seeded_grant_names_a_known_permission_and_rule(pool: PgPool) {
        for role in list(&pool).await.unwrap() {
            for grant in grants_of(&pool, role.id).await.unwrap() {
                assert!(grant.parsed().is_some(), "{} is unknown", grant.permission);
                for rule in &grant.rules {
                    assert!(!matches!(rule, Rule::Unknown(_)), "{rule:?} is unknown");
                }
            }
        }
    }

    #[sqlx::test]
    async fn a_guest_gets_only_guest_grants(pool: PgPool) {
        let grants = grants_for(&pool, None).await.unwrap();
        assert!(has(&grants, SUGGESTION.read()));
        assert!(!has(&grants, SUGGESTION.create()));
    }

    #[sqlx::test]
    async fn a_member_gets_guest_and_member_grants(pool: PgPool) {
        let id = member_with(&pool, "mk", "mk@mail.example").await;
        let grants = grants_for(&pool, Some(id)).await.unwrap();
        assert!(has(&grants, SUGGESTION.read()));
        assert!(has(&grants, SUGGESTION.create()));
        assert!(!has(&grants, ROLES_MANAGE));
    }

    #[sqlx::test]
    async fn given_roles_add_their_grants_and_taking_them_removes_them(pool: PgPool) {
        let id = member_with(&pool, "mk", "mk@mail.example").await;
        let admin = role(&pool, ADMIN).await;
        assign(&pool, id, admin.id).await.unwrap();
        assign(&pool, id, admin.id).await.unwrap();
        assert!(has(
            &grants_for(&pool, Some(id)).await.unwrap(),
            ROLES_MANAGE
        ));
        unassign(&pool, id, admin.id).await.unwrap();
        assert!(!has(
            &grants_for(&pool, Some(id)).await.unwrap(),
            ROLES_MANAGE
        ));
    }

    #[sqlx::test]
    async fn guest_and_member_cannot_be_given(pool: PgPool) {
        let id = member_with(&pool, "mk", "mk@mail.example").await;
        let guest = role(&pool, GUEST).await;
        assert!(matches!(
            assign(&pool, id, guest.id).await,
            Err(ChangeError::Refused(RoleError::Implicit))
        ));
    }

    #[sqlx::test]
    async fn admin_keeps_roles_manage(pool: PgPool) {
        let admin = role(&pool, ADMIN).await;
        assert!(matches!(
            remove_grant(&pool, admin.id, "roles.manage").await,
            Err(ChangeError::Refused(RoleError::LastWayIn))
        ));
        remove_grant(&pool, admin.id, "project.delete")
            .await
            .unwrap();
        let left = grants_of(&pool, admin.id).await.unwrap();
        assert!(!left.iter().any(|g| g.permission == "project.delete"));
    }

    #[sqlx::test]
    async fn a_new_role_grants_what_it_is_given(pool: PgPool) {
        let editor = create(&pool, " Editor ", "Edits projects").await.unwrap();
        assert_eq!(editor.name, "Editor");
        assert_eq!(editor.grant_count, 0);
        assert!(matches!(
            create(&pool, "editor", "").await,
            Err(ChangeError::Refused(RoleError::NameTaken))
        ));
        assert!(matches!(
            create(&pool, "  ", "").await,
            Err(ChangeError::Refused(RoleError::BlankName))
        ));

        set_grant(&pool, editor.id, PROJECT.update(), &[Rule::Own])
            .await
            .unwrap();
        set_grant(&pool, editor.id, PROJECT.update(), &[])
            .await
            .unwrap();
        let grants = grants_of(&pool, editor.id).await.unwrap();
        assert_eq!(
            grants,
            [StoredGrant {
                permission: "project.update".into(),
                rules: vec![]
            }]
        );

        let id = member_with(&pool, "mk", "mk@mail.example").await;
        assign(&pool, id, editor.id).await.unwrap();
        assert!(has(
            &grants_for(&pool, Some(id)).await.unwrap(),
            PROJECT.update()
        ));
    }

    #[sqlx::test]
    async fn granting_through_a_missing_role_is_refused(pool: PgPool) {
        assert!(matches!(
            set_grant(&pool, Uuid::nil(), PROJECT.read(), &[]).await,
            Err(ChangeError::Refused(RoleError::NoSuchRole))
        ));
    }

    #[sqlx::test]
    async fn admin_emails_make_admins_once(pool: PgPool) {
        let boss = member_with(&pool, "boss", "Boss@Mail.Example").await;
        let other = member_with(&pool, "other", "other@mail.example").await;
        let emails = vec!["boss@mail.example".to_owned()];
        assert_eq!(bootstrap_admins(&pool, &emails).await.unwrap(), 1);
        assert_eq!(bootstrap_admins(&pool, &emails).await.unwrap(), 0);
        assert!(has(
            &grants_for(&pool, Some(boss)).await.unwrap(),
            ROLES_MANAGE
        ));
        assert!(!has(
            &grants_for(&pool, Some(other)).await.unwrap(),
            ROLES_MANAGE
        ));
        assert_eq!(bootstrap_admins(&pool, &[]).await.unwrap(), 0);
    }

    #[sqlx::test]
    async fn unknown_grants_are_skipped(pool: PgPool) {
        let guest = role(&pool, GUEST).await;
        let before = grants_for(&pool, None).await.unwrap().len();
        sqlx::query("INSERT INTO role_grants (role_id, permission) VALUES ($1, 'moon.land')")
            .bind(guest.id)
            .execute(&pool)
            .await
            .unwrap();
        let grants = grants_for(&pool, None).await.unwrap();
        assert_eq!(grants.len(), before);
    }

    #[sqlx::test]
    async fn members_are_found_by_username_with_their_roles(pool: PgPool) {
        let mk = member_with(&pool, "mkalinowska", "mk@mail.example").await;
        member_with(&pool, "jules_r", "j@mail.example").await;
        member_with(&pool, "ostap", "o@mail.example").await;
        let contributor = role(&pool, CONTRIBUTOR).await;
        assign(&pool, mk, contributor.id).await.unwrap();

        let all = members(&pool, "", 50).await.unwrap();
        assert_eq!(
            all[0].username, "mkalinowska",
            "Members with Roles come first"
        );
        assert_eq!(all[0].roles, [(contributor.id, "Contributor".to_owned())]);
        assert_eq!(all.len(), 3);

        let found = members(&pool, "JULES", 50).await.unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].username, "jules_r");
        // `_` is a literal, not a wildcard.
        assert_eq!(members(&pool, "o_t", 50).await.unwrap().len(), 0);
    }
}
