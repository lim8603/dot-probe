-- data_model.md §2.2 / domain_model.md §3.7 `MapVersion` — ADR-028.
--
-- A MapVersion is the *publish unit* of a background: source file + layer
-- semantic mapping + CRS + derived extent + rendered tile pyramid + content
-- hash. It is immutable once published (ADR-020 축 5, same discipline as
-- world_packs/BR-SOL-07): a re-import or a CRS change publishes v(n+1) instead
-- of mutating a row, so a solution that pinned v(n) keeps seeing exactly what
-- it pinned.
--
-- `maps.version` is a *different axis* — an optimistic-lock counter for the
-- catalog row's editable metadata. `map_versions.version_no` is the published
-- lineage number shown to operators (`v4 @a1b2c3d4`).
CREATE TABLE map_versions (
    id                UUID         PRIMARY KEY DEFAULT gen_random_uuid(),
    map_id            UUID         NOT NULL REFERENCES maps (id) ON DELETE CASCADE,
    version_no        INT          NOT NULL,
    content_hash      VARCHAR(64)  NOT NULL,
    source_format     VARCHAR(10)  NOT NULL,
    source_filename   VARCHAR(500) NOT NULL,
    source_size_bytes BIGINT       NOT NULL,
    -- Asset directory for this version (source copy + tiles). ADR-028 축 B:
    -- binaries live on the filesystem, the DB keeps the pointer (sw_packages
    -- storage_path idiom).
    storage_path      VARCHAR(500) NOT NULL,
    -- [{ layer, semantic, entity_count }] — semantic ∈ structure|drawing|excluded.
    layer_mapping     JSONB        NOT NULL,
    -- { unit_scale, origin_x, origin_y, y_axis_down } — fixed to this version.
    crs               JSONB        NOT NULL,
    -- { min_x, min_y, max_x, max_y } in metres — derived from CRS + drawing
    -- bounds, never client-supplied.
    extent            JSONB        NOT NULL,
    tile_min_zoom     INT          NOT NULL,
    tile_max_zoom     INT          NOT NULL,
    -- Rendered (non-empty) tiles only — the pyramid is sparse by design.
    tile_count        INT          NOT NULL,
    created_by        UUID         REFERENCES users (id),
    created_at        TIMESTAMPTZ  NOT NULL DEFAULT now()
);

-- Content addressing, scoped to the lineage: identical source + mapping + CRS
-- yields the identical hash, so re-publishing it into the *same* background
-- conflicts instead of forking that lineage. It is deliberately NOT globally
-- unique — two backgrounds may legitimately be built from the same drawing
-- (an identical hall at another site, or re-importing under a new background),
-- and a global index would reject the second with a baffling 409.
CREATE UNIQUE INDEX idx_map_versions_map_content ON map_versions (map_id, content_hash);
CREATE INDEX idx_map_versions_content_hash ON map_versions (content_hash);
CREATE UNIQUE INDEX idx_map_versions_map_no ON map_versions (map_id, version_no);
CREATE INDEX idx_map_versions_map ON map_versions (map_id);
