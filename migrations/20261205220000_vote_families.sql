-- Votes (H6). A Vote stays on the Suggestion it was given to; where it
-- counts is computed, so marking or unmarking a Duplicate moves nothing.
--
-- suggestion_families lists, for every Suggestion, the Suggestions whose
-- Votes count toward it: itself, its Duplicates, their Duplicates, and so
-- on down the chain. Deleted Duplicates add nothing. A Duplicate's original
-- is never a Duplicate when it is marked (suggestion::check_status), so a
-- chain only forms when an original with Duplicates is marked in turn, and
-- no chain can loop back on itself.
CREATE VIEW suggestion_families (suggestion_id, counted_id) AS
WITH RECURSIVE family (root, member) AS (
    SELECT id, id FROM suggestions
    UNION
    SELECT f.root, d.id
    FROM family f
    JOIN suggestions d ON d.duplicate_of = f.member
                      AND d.status = 'duplicate'
                      AND d.deleted_at IS NULL
)
SELECT root, member FROM family;

-- The count each Suggestion shows and sorts by: the distinct Members who
-- voted for anything in its family, so a Member who voted for both an
-- original and its Duplicate counts once.
CREATE OR REPLACE VIEW suggestion_vote_counts AS
SELECT f.suggestion_id, count(DISTINCT v.member_id) AS votes
FROM suggestion_families f
LEFT JOIN votes v ON v.suggestion_id = f.counted_id
GROUP BY f.suggestion_id;
