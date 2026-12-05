-- M2: the hub creates each Project's Matrix room and keeps it in step.
-- matrix_room (the alias, from H4) is now written by the hub, not typed.
-- matrix_room_id is what M3 reads messages from; matrix_error says why the
-- last sync failed, for the admin screen, and is cleared on success.
ALTER TABLE projects
    ADD COLUMN matrix_room_id text,
    ADD COLUMN matrix_error text;

-- Aliases typed in by hand before M2 may point anywhere; the first sync
-- sets each Project's own.
UPDATE projects SET matrix_room = NULL;
