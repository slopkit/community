# Grant-only access control with Rules on Permissions

Every Operation requires exactly one Permission and is denied by default. Roles are bundles of Permissions that only grant, never deny; a request is allowed when the actor's flattened Permission list (from all their Roles, including the Guest Role everyone holds) contains the Operation's Permission. Permissions come from two factories: an entity factory (create, read, update, delete for one kind of thing) and a named factory for anything else (such as changing a Suggestion's Status).

A Permission may carry Rules, conditions on the thing acted on ("the actor wrote it", "it is Open and has no Comments"). The same Operation is granted with a Rule to one Role and without it to another, so "authors edit their own Suggestion" and "Admins edit any Suggestion" are two grants of one Permission rather than two Permissions or an ownership check outside the model.

## Considered Options

- Plain role checks in handlers (`if admin`): rejected, because ownership and state conditions would leak into every handler.
- Scoped Permission names (`suggestion.update.own` / `.any`): rejected, because each new condition doubles the Permission names. Rules keep the name set small.
- Deny rules in Roles: rejected, because with deny you must order and reason about overlapping Roles; grant-only means adding a Role can never break access.
