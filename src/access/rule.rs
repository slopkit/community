//! Rules: conditions a grant puts on the thing acted on (ADR 0001).
//!
//! A Rule reads [`Facts`] the Operation gathered about its target and the
//! actor. A fact the Operation did not gather is unknown, and a Rule over an
//! unknown fact fails: a grant with Rules never allows more than its caller
//! proved. Rules are stored by [`Rule::key`]; a key this build does not know
//! parses to [`Rule::Unknown`], which never holds.

use uuid::Uuid;

use super::permission::Permission;

/// How many Suggestions a Member who is not a Contributor may write in total,
/// counting ones since deleted (GLOSSARY "Suggestion").
pub const SUGGESTION_CAP: i64 = 3;
/// How many Comments a Member may write in an hour.
pub const COMMENTS_PER_HOUR: i64 = 30;

/// A condition on a grant.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Rule {
    /// The actor wrote the thing (or gave it, for a Vote).
    Own,
    /// The Suggestion is Open and has no Comments.
    OpenWithoutComments,
    /// The Suggestion still takes Votes: not Shipped, Duplicate or Rejected.
    VotingOpen,
    /// The actor has written fewer than [`SUGGESTION_CAP`] Suggestions.
    UnderSuggestionCap,
    /// The actor has written fewer than [`COMMENTS_PER_HOUR`] Comments in
    /// the last hour.
    UnderCommentRate,
    /// A stored key this build does not know. Never holds.
    Unknown(String),
}

/// What an Operation knows about its target and the actor. `None` is
/// unknown, and Rules over unknown facts fail.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// The Member who wrote or gave the thing.
    pub owner: Option<Uuid>,
    /// The Suggestion's Status is Open.
    pub open: Option<bool>,
    /// How many Comments the Suggestion has.
    pub comments: Option<i64>,
    /// The Suggestion still takes Votes.
    pub voting_open: Option<bool>,
    /// How many Suggestions the actor has written, deleted ones included.
    pub suggestions_written: Option<i64>,
    /// How many Comments the actor wrote in the last hour.
    pub comments_last_hour: Option<i64>,
}

impl Rule {
    /// Every Rule a grant can carry, in the order the Roles screen offers them.
    pub const ALL: [Self; 5] = [
        Self::Own,
        Self::OpenWithoutComments,
        Self::VotingOpen,
        Self::UnderSuggestionCap,
        Self::UnderCommentRate,
    ];

    /// The stored name.
    pub fn key(&self) -> &str {
        match self {
            Self::Own => "own",
            Self::OpenWithoutComments => "open_without_comments",
            Self::VotingOpen => "voting_open",
            Self::UnderSuggestionCap => "under_suggestion_cap",
            Self::UnderCommentRate => "under_comment_rate",
            Self::Unknown(key) => key,
        }
    }

    pub fn parse(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|rule| rule.key() == key)
            .unwrap_or_else(|| Self::Unknown(key.to_owned()))
    }

    /// The condition in words, completing "allowed only if …". `permission`
    /// picks the verb for [`Rule::Own`]: a Vote is given, anything else is
    /// written.
    pub fn describe(&self, permission: Permission) -> String {
        match self {
            Self::Own => match permission {
                Permission::Entity("vote" | "comment_vote", _) => "the Member gave it".into(),
                _ => "the Member wrote it".into(),
            },
            Self::OpenWithoutComments => "it is Open and has no Comments".into(),
            Self::VotingOpen => "voting is open".into(),
            Self::UnderSuggestionCap => {
                format!("the Member has written fewer than {SUGGESTION_CAP}, deleted ones included")
            }
            Self::UnderCommentRate => format!("fewer than {COMMENTS_PER_HOUR} in the last hour"),
            Self::Unknown(key) => format!("unknown rule {key}, never met"),
        }
    }

    /// Whether the Rule holds for `actor` (`None` for a signed-out Guest).
    pub fn holds(&self, actor: Option<Uuid>, facts: &Facts) -> bool {
        match self {
            Self::Own => matches!((actor, facts.owner), (Some(a), Some(o)) if a == o),
            Self::OpenWithoutComments => facts.open == Some(true) && facts.comments == Some(0),
            Self::VotingOpen => facts.voting_open == Some(true),
            Self::UnderSuggestionCap => facts
                .suggestions_written
                .is_some_and(|n| n < SUGGESTION_CAP),
            Self::UnderCommentRate => facts
                .comments_last_hour
                .is_some_and(|n| n < COMMENTS_PER_HOUR),
            Self::Unknown(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::permission::{COMMENT, SUGGESTION, VOTE};

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    #[test]
    fn keys_round_trip() {
        for rule in Rule::ALL {
            assert_eq!(Rule::parse(rule.key()), rule);
        }
    }

    #[test]
    fn an_unknown_key_never_holds() {
        let rule = Rule::parse("full_moon");
        assert_eq!(rule, Rule::Unknown("full_moon".into()));
        assert_eq!(rule.key(), "full_moon");
        let everything = Facts {
            owner: Some(id(1)),
            open: Some(true),
            comments: Some(0),
            voting_open: Some(true),
            suggestions_written: Some(0),
            comments_last_hour: Some(0),
        };
        assert!(!rule.holds(Some(id(1)), &everything));
    }

    #[test]
    fn own_needs_the_actor_to_be_the_owner() {
        let facts = Facts {
            owner: Some(id(1)),
            ..Facts::default()
        };
        assert!(Rule::Own.holds(Some(id(1)), &facts));
        assert!(!Rule::Own.holds(Some(id(2)), &facts));
        assert!(!Rule::Own.holds(None, &facts), "a Guest owns nothing");
        assert!(
            !Rule::Own.holds(Some(id(1)), &Facts::default()),
            "unknown owner"
        );
    }

    #[test]
    fn open_without_comments_needs_both() {
        let facts = |open, comments| Facts {
            open,
            comments,
            ..Facts::default()
        };
        let rule = Rule::OpenWithoutComments;
        assert!(rule.holds(None, &facts(Some(true), Some(0))));
        assert!(
            !rule.holds(None, &facts(Some(true), Some(1))),
            "has a Comment"
        );
        assert!(!rule.holds(None, &facts(Some(false), Some(0))), "not Open");
        assert!(!rule.holds(None, &facts(None, Some(0))), "Status unknown");
        assert!(!rule.holds(None, &facts(Some(true), None)), "count unknown");
    }

    #[test]
    fn voting_open_needs_a_known_open_suggestion() {
        let facts = |voting_open| Facts {
            voting_open,
            ..Facts::default()
        };
        assert!(Rule::VotingOpen.holds(None, &facts(Some(true))));
        assert!(!Rule::VotingOpen.holds(None, &facts(Some(false))));
        assert!(!Rule::VotingOpen.holds(None, &facts(None)));
    }

    #[test]
    fn the_suggestion_cap_counts_up_to_three() {
        let facts = |n| Facts {
            suggestions_written: n,
            ..Facts::default()
        };
        let rule = Rule::UnderSuggestionCap;
        assert!(rule.holds(None, &facts(Some(0))));
        assert!(rule.holds(None, &facts(Some(SUGGESTION_CAP - 1))));
        assert!(!rule.holds(None, &facts(Some(SUGGESTION_CAP))));
        assert!(!rule.holds(None, &facts(None)));
    }

    #[test]
    fn the_comment_rate_counts_up_to_thirty() {
        let facts = |n| Facts {
            comments_last_hour: n,
            ..Facts::default()
        };
        let rule = Rule::UnderCommentRate;
        assert!(rule.holds(None, &facts(Some(COMMENTS_PER_HOUR - 1))));
        assert!(!rule.holds(None, &facts(Some(COMMENTS_PER_HOUR))));
        assert!(!rule.holds(None, &facts(None)));
    }

    #[test]
    fn descriptions_read_as_conditions() {
        assert_eq!(
            Rule::Own.describe(SUGGESTION.update()),
            "the Member wrote it"
        );
        assert_eq!(Rule::Own.describe(COMMENT.update()), "the Member wrote it");
        assert_eq!(Rule::Own.describe(VOTE.delete()), "the Member gave it");
        assert_eq!(
            Rule::UnderSuggestionCap.describe(SUGGESTION.create()),
            "the Member has written fewer than 3, deleted ones included"
        );
    }
}
