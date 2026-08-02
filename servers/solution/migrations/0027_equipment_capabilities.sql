-- 0027 — equipment capabilities (ADR-038).
--
-- Same shape as `robot_models.capabilities`: judgement is per (robot ×
-- equipment) pair (ADR-035), so the two sides must be comparable.
--
-- DEFAULT '[]' NOT NULL — "declares nothing" is a complete answer, and NULL
-- would add a third state ("nobody has said") no reader could act on.
ALTER TABLE equipments
    ADD COLUMN capabilities JSONB NOT NULL DEFAULT '[]';
