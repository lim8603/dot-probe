-- 0052 — background versions carry no human-written note; the machine facts
-- (publisher · origin) do (ADR-064 Amendment 1 · ADR-065 Amendment 1, Master
-- #190 「버전 설명 제거」, TASK-176 background slice #191).
--
-- `map_versions.description` (0046) was a release note nobody reliably writes
-- and nobody can trust. A version row now says who published it (`created_by`,
-- already there) and where it came from: `source_format` (DXF import ·
-- probe-vec editor · blank frame) plus `restored_from` — the version number a
-- restore re-published. The background's own description stays on
-- `maps.description` (a master-data attribute, unrelated to versioning).
--
-- `map_version_rows` joins the publisher's username so the 「버전」 tab can say
-- 「발행자」 without a second query per row; it is the read surface for
-- `MapVersion`.

ALTER TABLE map_versions DROP COLUMN description;
ALTER TABLE map_versions ADD COLUMN restored_from INT
    CHECK (restored_from IS NULL OR restored_from > 0);

CREATE VIEW map_version_rows AS
SELECT v.id,
       v.map_id,
       v.version_no,
       v.content_hash,
       v.source_format,
       v.source_filename,
       v.source_size_bytes,
       v.storage_path,
       v.layer_mapping,
       v.crs,
       v.extent,
       v.tile_min_zoom,
       v.tile_max_zoom,
       v.tile_count,
       v.restored_from,
       v.created_by,
       u.username AS created_by_name,
       v.created_at
FROM map_versions v
LEFT JOIN users u ON u.id = v.created_by;
