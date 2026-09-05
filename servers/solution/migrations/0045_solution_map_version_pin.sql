-- 0045 — a solution pins the background **version** it is built on
-- (ADR-020 §4 핀 통일 · domain_model `MapPin`; Master #187 「권고대로」).
--
-- ADR-028 realised `map_versions` (the immutable publish unit: source +
-- layer mapping + CRS + tiles) but left the solution side unwired: the
-- editor and the fleet view read the map's *newest* version — exactly the
-- "moving latest reference" ADR-020 forbids, and a silent propagation the
-- moment v(n+1) is published. This column is the pin. `NULL` only for a
-- background that has no published version yet (the editor then falls back
-- to its placeholder extent); a pinned version cannot be deleted (409).
--
-- `world_pack_hash` stays as it is: the compiled-IR pin is a separate axis,
-- to be realigned as the promotion output ADR-020 §4 describes (follow-up ADR).

ALTER TABLE solutions
    ADD COLUMN map_version_id UUID REFERENCES map_versions (id) ON DELETE SET NULL;

CREATE INDEX idx_solutions_map_version ON solutions (map_version_id);

-- Existing solutions were built on whatever was newest — pin exactly that.
UPDATE solutions s
   SET map_version_id = (
        SELECT v.id FROM map_versions v
         WHERE v.map_id = s.map_id
         ORDER BY v.version_no DESC
         LIMIT 1)
 WHERE s.map_version_id IS NULL;
