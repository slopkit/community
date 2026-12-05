//! The decision: may this actor perform this Operation on this thing?
//!
//! Grant-only (ADR 0001): an actor's [`Access`] is the flat list of grants
//! from every Role they hold, Guest included. An Operation is allowed when
//! some grant of its Permission has all of its Rules met; there is nothing
//! that takes a Permission away, so adding a Role can never reduce access.

use uuid::Uuid;

use super::{
    permission::Permission,
    rule::{Facts, Rule},
};

/// Anything a person can try to do in the hub. Declare each one as a
/// `const` next to the handler that performs it:
///
/// ```ignore
/// pub const EDIT_SUGGESTION: Operation = Operation::new("Edit a suggestion", SUGGESTION.update());
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Operation {
    /// What the person tries to do, for logs and errors.
    pub name: &'static str,
    /// The one Permission it requires.
    pub permission: Permission,
}

impl Operation {
    pub const fn new(name: &'static str, permission: Permission) -> Self {
        Self { name, permission }
    }
}

/// One Permission granted by one Role, with the Rules it carries (none means
/// unconditionally).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    pub permission: Permission,
    pub rules: Vec<Rule>,
}

impl Grant {
    pub fn new(permission: Permission, rules: impl IntoIterator<Item = Rule>) -> Self {
        Self {
            permission,
            rules: rules.into_iter().collect(),
        }
    }

    /// Whether this grant lets `actor` perform `permission` given `facts`.
    pub fn allows(&self, permission: Permission, actor: Option<Uuid>, facts: &Facts) -> bool {
        self.permission == permission && self.rules.iter().all(|rule| rule.holds(actor, facts))
    }
}

/// Everything one actor's Roles grant, flattened.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Access {
    /// The signed-in Member, or `None` for a signed-out Guest.
    pub actor: Option<Uuid>,
    pub grants: Vec<Grant>,
}

impl Access {
    pub fn new(actor: Option<Uuid>, grants: Vec<Grant>) -> Self {
        Self { actor, grants }
    }

    /// Whether `operation` is allowed on a thing described by `facts`.
    pub fn allows(&self, operation: Operation, facts: &Facts) -> bool {
        self.grants
            .iter()
            .any(|grant| grant.allows(operation.permission, self.actor, facts))
    }

    /// Whether some grant of the Operation's Permission exists, whatever its
    /// Rules. Use it to decide whether to show an entry point (a nav item, a
    /// "Write" button); the Operation itself still checks [`allows`](Self::allows).
    pub fn may_attempt(&self, operation: Operation) -> bool {
        self.grants
            .iter()
            .any(|grant| grant.permission == operation.permission)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::permission::{
        COMMENT, PROJECT, ROLES_MANAGE, SUGGESTION, SUGGESTION_STATUS, VOTE,
    };

    const EDIT: Operation = Operation::new("Edit a suggestion", SUGGESTION.update());
    const DELETE: Operation = Operation::new("Delete a suggestion", SUGGESTION.delete());
    const WRITE: Operation = Operation::new("Write a suggestion", SUGGESTION.create());
    const READ: Operation = Operation::new("Read suggestions", SUGGESTION.read());
    const MANAGE: Operation = Operation::new("Manage roles", ROLES_MANAGE);
    const UNVOTE: Operation = Operation::new("Revoke a vote", VOTE.delete());

    fn me() -> Uuid {
        Uuid::from_u128(1)
    }
    fn someone_else() -> Uuid {
        Uuid::from_u128(2)
    }

    fn guest() -> Vec<Grant> {
        vec![
            Grant::new(SUGGESTION.read(), []),
            Grant::new(COMMENT.read(), []),
            Grant::new(PROJECT.read(), []),
        ]
    }

    fn member() -> Vec<Grant> {
        vec![
            Grant::new(SUGGESTION.create(), [Rule::UnderSuggestionCap]),
            Grant::new(SUGGESTION.update(), [Rule::Own, Rule::OpenWithoutComments]),
            Grant::new(SUGGESTION.delete(), [Rule::Own, Rule::OpenWithoutComments]),
            Grant::new(VOTE.delete(), [Rule::Own, Rule::VotingOpen]),
        ]
    }

    fn contributor() -> Vec<Grant> {
        vec![Grant::new(SUGGESTION.create(), [])]
    }

    fn admin() -> Vec<Grant> {
        vec![
            Grant::new(SUGGESTION.update(), []),
            Grant::new(SUGGESTION.delete(), []),
            Grant::new(SUGGESTION_STATUS, []),
            Grant::new(ROLES_MANAGE, []),
        ]
    }

    fn access(actor: Option<Uuid>, roles: &[fn() -> Vec<Grant>]) -> Access {
        Access::new(actor, roles.iter().flat_map(|role| role()).collect())
    }

    /// My own Open Suggestion with `comments` Comments.
    fn mine(comments: i64) -> Facts {
        Facts {
            owner: Some(me()),
            open: Some(true),
            comments: Some(comments),
            ..Facts::default()
        }
    }

    #[test]
    fn everything_is_denied_without_a_grant() {
        let nobody = Access::default();
        assert!(!nobody.allows(READ, &Facts::default()));
        assert!(!nobody.allows(MANAGE, &Facts::default()));
        assert!(!nobody.may_attempt(READ));
    }

    #[test]
    fn a_guest_reads_and_nothing_else() {
        let guest = access(None, &[guest]);
        assert!(guest.allows(READ, &Facts::default()));
        assert!(!guest.allows(WRITE, &Facts::default()));
        assert!(!guest.allows(EDIT, &mine(0)));
        assert!(!guest.allows(MANAGE, &Facts::default()));
    }

    #[test]
    fn a_member_keeps_what_guest_grants() {
        let member = access(Some(me()), &[guest, member]);
        assert!(member.allows(READ, &Facts::default()));
    }

    #[test]
    fn a_member_deletes_their_own_open_suggestion_without_comments() {
        let member = access(Some(me()), &[guest, member]);
        assert!(member.allows(DELETE, &mine(0)));
    }

    #[test]
    fn a_member_cannot_delete_once_there_is_a_comment() {
        let member = access(Some(me()), &[guest, member]);
        assert!(!member.allows(DELETE, &mine(1)));
    }

    #[test]
    fn a_member_cannot_delete_once_it_left_open() {
        let member = access(Some(me()), &[guest, member]);
        let on_roadmap = Facts {
            open: Some(false),
            ..mine(0)
        };
        assert!(!member.allows(DELETE, &on_roadmap));
        assert!(!member.allows(EDIT, &on_roadmap));
    }

    #[test]
    fn a_member_cannot_edit_or_delete_someone_elses() {
        let member = access(Some(me()), &[guest, member]);
        let theirs = Facts {
            owner: Some(someone_else()),
            ..mine(0)
        };
        assert!(!member.allows(EDIT, &theirs));
        assert!(!member.allows(DELETE, &theirs));
    }

    #[test]
    fn rules_fail_when_the_operation_did_not_gather_the_facts() {
        let member = access(Some(me()), &[guest, member]);
        let owner_only = Facts {
            owner: Some(me()),
            ..Facts::default()
        };
        assert!(!member.allows(DELETE, &owner_only));
        assert!(!member.allows(WRITE, &Facts::default()));
    }

    #[test]
    fn an_admin_edits_and_deletes_anything() {
        let admin = access(Some(me()), &[guest, member, admin]);
        let theirs_with_comments = Facts {
            owner: Some(someone_else()),
            open: Some(false),
            comments: Some(12),
            ..Facts::default()
        };
        assert!(admin.allows(EDIT, &theirs_with_comments));
        assert!(admin.allows(DELETE, &theirs_with_comments));
        // Even with no facts at all: an unconditional grant needs none.
        assert!(admin.allows(DELETE, &Facts::default()));
        assert!(admin.allows(MANAGE, &Facts::default()));
    }

    #[test]
    fn the_cap_stops_a_member_at_three() {
        let member = access(Some(me()), &[guest, member]);
        let written = |n| Facts {
            suggestions_written: Some(n),
            ..Facts::default()
        };
        assert!(member.allows(WRITE, &written(2)));
        assert!(!member.allows(WRITE, &written(3)));
    }

    #[test]
    fn a_contributor_grant_lifts_the_cap() {
        let contributor = access(Some(me()), &[guest, member, contributor]);
        let written = Facts {
            suggestions_written: Some(40),
            ..Facts::default()
        };
        assert!(contributor.allows(WRITE, &written));
    }

    #[test]
    fn adding_a_role_never_takes_access_away() {
        let cases = [
            (EDIT, mine(0)),
            (DELETE, mine(0)),
            (WRITE, Facts::default()),
            (READ, Facts::default()),
            (MANAGE, Facts::default()),
        ];
        let base = access(Some(me()), &[guest, member]);
        let more = access(Some(me()), &[guest, member, contributor, admin]);
        for (operation, facts) in cases {
            if base.allows(operation, &facts) {
                assert!(
                    more.allows(operation, &facts),
                    "{} was lost",
                    operation.name
                );
            }
        }
    }

    #[test]
    fn a_vote_is_revoked_only_by_its_giver_while_voting_is_open() {
        let member = access(Some(me()), &[guest, member]);
        let my_vote = |voting_open| Facts {
            owner: Some(me()),
            voting_open: Some(voting_open),
            ..Facts::default()
        };
        assert!(member.allows(UNVOTE, &my_vote(true)));
        assert!(!member.allows(UNVOTE, &my_vote(false)));
        let their_vote = Facts {
            owner: Some(someone_else()),
            voting_open: Some(true),
            ..Facts::default()
        };
        assert!(!member.allows(UNVOTE, &their_vote));
    }

    #[test]
    fn an_unknown_rule_blocks_only_its_own_grant() {
        let grants = vec![
            Grant::new(SUGGESTION.update(), [Rule::parse("full_moon")]),
            Grant::new(SUGGESTION.update(), [Rule::Own]),
        ];
        let access = Access::new(Some(me()), grants);
        assert!(access.allows(EDIT, &mine(0)), "the Own grant still applies");
        let theirs = Facts {
            owner: Some(someone_else()),
            ..Facts::default()
        };
        assert!(!access.allows(EDIT, &theirs));
    }

    #[test]
    fn a_guest_never_meets_an_ownership_rule() {
        let anyone = Access::new(None, vec![Grant::new(SUGGESTION.update(), [Rule::Own])]);
        let unowned = Facts {
            owner: None,
            ..Facts::default()
        };
        assert!(!anyone.allows(EDIT, &unowned));
    }

    #[test]
    fn may_attempt_ignores_rules() {
        let member = access(Some(me()), &[guest, member]);
        assert!(member.may_attempt(WRITE));
        assert!(member.may_attempt(DELETE));
        assert!(!member.may_attempt(MANAGE));
    }

    #[test]
    fn permissions_do_not_leak_between_entities() {
        let access = Access::new(
            Some(me()),
            vec![
                Grant::new(COMMENT.update(), []),
                Grant::new(PROJECT.read(), []),
            ],
        );
        assert!(!access.allows(EDIT, &mine(0)));
        assert!(!access.allows(READ, &Facts::default()));
    }
}
