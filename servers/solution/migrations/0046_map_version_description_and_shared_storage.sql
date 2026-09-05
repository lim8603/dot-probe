-- 0046 — background versions carry a description, and a lineage may hold two
-- versions with the same content (ADR-064 결정 1 · ADR-065 결정 5, #188).
--
-- `description` is the release note the editor requires on publish (design
-- contract ⑥). Existing rows stay NULL — the client shows 「설명 없음」.
--
-- The per-lineage content-hash unique index goes: "restore v2" publishes a
-- v4 with v2's exact content, and the two rows share one asset directory
-- (`storage_path` is keyed by content hash already). The wizard's "identical
-- drawing" 409 stays as an application pre-check — it is about an operator
-- re-submitting the same import, not about the schema.

ALTER TABLE map_versions ADD COLUMN description TEXT;

DROP INDEX IF EXISTS idx_map_versions_map_content;
CREATE INDEX idx_map_versions_map_content ON map_versions (map_id, content_hash);
