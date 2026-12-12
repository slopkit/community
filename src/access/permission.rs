//! Permissions and the two factories that make them (ADR 0001).
//!
//! An entity Permission is one of create, read, update or delete on one kind
//! of thing: `SUGGESTION.update()` is `suggestion.update`. A named Permission
//! covers anything else: `Permission::named("suggestion.status")`. Every
//! Permission the hub knows is listed in [`CATALOG`], which is what the Roles
//! screen offers and what stored grants are parsed against.

use std::fmt;

/// One of the four things an entity Permission allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Action {
    Create,
    Read,
    Update,
    Delete,
}

impl Action {
    pub const ALL: [Self; 4] = [Self::Create, Self::Read, Self::Update, Self::Delete];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Read => "read",
            Self::Update => "update",
            Self::Delete => "delete",
        }
    }
}

/// The right to perform one Operation. Compare and store it by [`name`](Self::name).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Permission {
    /// `<entity>.<action>`, made by [`Entity`].
    Entity(&'static str, Action),
    /// Anything else, such as `roles.manage`.
    Named(&'static str),
}

impl Permission {
    /// The named-Permission factory. `name` is `<thing>.<verb>`.
    pub const fn named(name: &'static str) -> Self {
        Self::Named(name)
    }

    /// The stored and displayed name, such as `suggestion.update`.
    pub fn name(self) -> String {
        self.to_string()
    }

    /// The Permission called `name`, if the hub knows it.
    pub fn parse(name: &str) -> Option<Self> {
        CATALOG.iter().copied().find(|p| p.to_string() == name)
    }
}

impl fmt::Display for Permission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Entity(entity, action) => write!(f, "{entity}.{}", action.as_str()),
            Self::Named(name) => f.write_str(name),
        }
    }
}

/// The entity-Permission factory: one kind of thing, four Permissions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entity(&'static str);

impl Entity {
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }

    pub const fn name(self) -> &'static str {
        self.0
    }

    pub const fn create(self) -> Permission {
        Permission::Entity(self.0, Action::Create)
    }

    pub const fn read(self) -> Permission {
        Permission::Entity(self.0, Action::Read)
    }

    pub const fn update(self) -> Permission {
        Permission::Entity(self.0, Action::Update)
    }

    pub const fn delete(self) -> Permission {
        Permission::Entity(self.0, Action::Delete)
    }

    /// All four, in create, read, update, delete order.
    pub const fn all(self) -> [Permission; 4] {
        [self.create(), self.read(), self.update(), self.delete()]
    }
}

pub const SUGGESTION: Entity = Entity::new("suggestion");
pub const COMMENT: Entity = Entity::new("comment");
pub const VOTE: Entity = Entity::new("vote");
pub const COMMENT_VOTE: Entity = Entity::new("comment_vote");
pub const PROJECT: Entity = Entity::new("project");
pub const UPLOAD: Entity = Entity::new("upload");
pub const REVISION: Entity = Entity::new("revision");
pub const CHANGELOG: Entity = Entity::new("changelog");
/// A Member's API keys (`crate::api_key`).
pub const API_KEY: Entity = Entity::new("api_key");

/// Give and take Roles, and change what a Role grants.
pub const ROLES_MANAGE: Permission = Permission::named("roles.manage");
/// Fetch every Changelog again now instead of waiting for the next refresh.
pub const CHANGELOG_REFRESH: Permission = Permission::named("changelog.refresh");
/// Set a Suggestion's Status (with its version, reason or original).
pub const SUGGESTION_STATUS: Permission = Permission::named("suggestion.status");
/// Read the chat rooms on the hub (they are public; writing happens in the
/// web chat).
pub const CHAT_READ: Permission = Permission::named("chat.read");

/// Every Permission the hub knows, in the order the Roles screen lists them.
pub const CATALOG: &[Permission] = &[
    SUGGESTION.create(),
    SUGGESTION.read(),
    SUGGESTION.update(),
    SUGGESTION.delete(),
    SUGGESTION_STATUS,
    VOTE.create(),
    VOTE.delete(),
    COMMENT.create(),
    COMMENT.read(),
    COMMENT.update(),
    COMMENT.delete(),
    COMMENT_VOTE.create(),
    COMMENT_VOTE.delete(),
    UPLOAD.create(),
    REVISION.read(),
    PROJECT.create(),
    PROJECT.read(),
    PROJECT.update(),
    PROJECT.delete(),
    CHANGELOG.read(),
    CHANGELOG_REFRESH,
    CHAT_READ,
    API_KEY.create(),
    API_KEY.read(),
    API_KEY.delete(),
    ROLES_MANAGE,
];

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn the_entity_factory_names_entity_and_action() {
        assert_eq!(SUGGESTION.update().name(), "suggestion.update");
        assert_eq!(COMMENT_VOTE.create().name(), "comment_vote.create");
        assert_eq!(
            PROJECT.all().map(Permission::name),
            [
                "project.create",
                "project.read",
                "project.update",
                "project.delete"
            ]
        );
    }

    #[test]
    fn the_named_factory_keeps_the_name() {
        assert_eq!(ROLES_MANAGE.name(), "roles.manage");
        assert_eq!(Permission::named("x.y").to_string(), "x.y");
    }

    #[test]
    fn known_names_parse_back() {
        for permission in CATALOG {
            assert_eq!(Permission::parse(&permission.name()), Some(*permission));
        }
        assert_eq!(Permission::parse("suggestion.fly"), None);
        assert_eq!(Permission::parse(""), None);
    }

    #[test]
    fn the_catalog_has_no_duplicates() {
        let names: HashSet<String> = CATALOG.iter().map(|p| p.name()).collect();
        assert_eq!(names.len(), CATALOG.len());
    }
}
