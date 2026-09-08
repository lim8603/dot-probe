-- ADR-067 — the world pack is a promotion output, not a chosen input.
--
-- `solutions.world_pack_hash` was NOT NULL since 0012 because a person picked a
-- pack at creation. Nobody can make a pack from a screen (the only producer was
-- `POST /maps/{id}/world-packs`, called by seeds and tests), so the column now
-- reads "the artifact promotion produced" — NULL while a draft has none. The
-- FK to `world_packs` stays: a live solution's hash must still name a real,
-- immutable pack (BR-SOL-07), and a pinned pack still blocks its map's delete.
ALTER TABLE solutions ALTER COLUMN world_pack_hash DROP NOT NULL;

COMMENT ON COLUMN solutions.world_pack_hash IS
    'Promotion output (ADR-067): the immutable world pack assembled from the pinned '
    'background version + this overlay when the solution went live. NULL = draft '
    'that has not been promoted; a clone starts NULL (artifacts are not copied).';
