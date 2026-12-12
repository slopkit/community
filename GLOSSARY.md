# Glossary

The language of Mob, the SlopKit feature request hub.

## People and access

**Member**
A person signed in to the hub. Anyone can become one by signing up. When a Member deletes their account, what they wrote and the Votes they gave stay, shown as from a deleted Member.

**Guest**
Anyone using the hub, signed in or not. Guest is also a Role, held by everyone, that grants reading.

**Role**
A named bundle of Permissions given to Members. A Role only ever grants; it never takes a Permission away. The hub starts with four Roles: Guest (everyone), Member (every signed-in person), Contributor and Admin.

**Contributor**
A Member who may write any number of Suggestions. An Admin grants it.

**Permission**
The right to perform one Operation. Either an entity Permission (create, read, update or delete one kind of thing) or a named Permission for anything else (for example, changing a Suggestion's Status). A Permission may carry Rules.

**Rule**
A condition on a Permission that the thing being acted on must meet, such as "the Member wrote it" or "it is Open and has no Comments". The same Operation can be granted with a Rule to one Role and without it to another.

**Operation**
Anything a person can try to do in the hub. Each Operation requires exactly one Permission, and is denied unless the person's Roles grant it.

**API key**
A Member's signed token for the JSON API, made and revoked on their account. Its scopes name the Permissions it may use; it can do only what its Member may do and its scopes allow. Shown once when made.

## Suggestions

**Project**
A SlopKit product (Rig, Pot, Hurl, Clown, …), or "Other" for anything outside them. Admins manage the list of Projects.

**Phase**
Where a Project sits in the pipeline: Build, Review, Test, Ship or Monitor, as slopkit.dev groups its products. The Projects page lists Projects by Phase; those without one ("Other" among them) come last.

**Suggestion**
A Member's proposal for a change to one or more Projects. It has a title, a description, a Status and Votes. A Member who is not a Contributor may write at most three Suggestions in total, counting ones since deleted.

**Vote**
A Member's support for a Suggestion. A Member gives at most one Vote per Suggestion and may revoke it while voting is open. There is no limit on how many Suggestions a Member votes for. Voting closes when a Suggestion becomes Shipped, Duplicate or Rejected. A Vote given to a Duplicate counts toward its original, and the Member can revoke it there.

**Comment Vote**
A Member's up or down judgement of a Comment, at most one per Comment, which they may change or revoke.

**Status**
Where a Suggestion stands. An Admin may set any Status at any time.
- **Open**: proposed, not yet decided.
- **On roadmap**: accepted and planned.
- **Shipped**: released, in a stated version.
- **Duplicate**: the same as another Suggestion in the hub, its original. The Duplicate's Votes count toward the original (a Member who voted for both counts once) and return to it if an Admin unmarks it.
- **Rejected**: will not be done, with a stated reason.

**Upload**
An image a Member adds to a Suggestion or Comment. Pictures in the hub are always Uploads, never images from elsewhere.

**Revision**
An earlier version of a Suggestion or Comment, kept on every edit by anyone, with who edited it and when. Only Admins see Revisions.

**Comment**
A Member's message in the discussion under a Suggestion, either on the Suggestion itself or in reply to another Comment. Comments stay open whatever the Suggestion's Status.

**My suggestions**
A Member's own view of the Suggestions they wrote and the Suggestions they voted for. A Vote given to a Duplicate also shows its original there.

## Elsewhere

**Changelog**
A Project's record of released changes, published by the Project itself. The hub shows Changelogs alongside the Shipped Suggestions of each Project.

**Chat**
The SlopKit community Matrix rooms: shown read-only in the hub, and open to Members for writing through the web chat, signed in with their hub account.
