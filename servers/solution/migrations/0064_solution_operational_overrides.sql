-- 0064 — the operational override layer (ADR-068, TASK-179 S0).
--
-- `enabled` is the one attribute a live solution changes without a promotion,
-- and it lives in two layers: the **design value** (overlay → frozen into the
-- world pack at promotion, changed in the editor, effective from the next
-- promotion) and this **operational override** (attached to the live solution,
-- changed from the fleet map, effective at once). The effective value is the
-- override when one exists and the design value otherwise, so deleting a row
-- here is how you go back to the design.
--
-- Why a table and not JSONB on `solutions`: every row carries who, when and why
-- (BR: 매니저 이상 + 감사), and the fleet map lists them ("지금 꺼진 것 n"). A
-- JSONB blob would make the list a scan and the audit trail a parse.
--
-- The six kinds are the six objects ADR-068 결정 3 names. Five of them have a
-- design layer in the overlay; `robot` does not — robots reach a solution by
-- assignment, not by layout, so an override is the only layer they have.
--
-- Object ids are the overlay's own ids (the editor mints UUIDs) or, for robots,
-- the robot instance id. They are stored as text because the port id is a
-- composite (`{item}-{port}`) rather than a UUID.
--
-- Carrying across a promotion (ADR-068 결정 5ⓐ): the rows **move to the new
-- live solution** when the live one is switched out — see `switch_live`. A
-- repair that is not finished is still not finished after a re-promotion, and
-- that is true whichever solution now runs the site.

CREATE TABLE solution_overrides (
    solution_id UUID         NOT NULL REFERENCES solutions (id) ON DELETE CASCADE,
    kind        VARCHAR(20)  NOT NULL,
    object_id   VARCHAR(200) NOT NULL,
    -- The overriding value itself. Usually `false` (turn something off), but a
    -- design value of `false` can be overridden back on, so both are stored —
    -- "an override exists" and "it is off" are different questions.
    enabled     BOOLEAN      NOT NULL,
    reason      TEXT,
    -- Who last set it. `SET NULL` on user deletion: the row's operational
    -- meaning outlives the account, and the audit log keeps the name.
    changed_by  UUID         REFERENCES users (id) ON DELETE SET NULL,
    changed_at  TIMESTAMPTZ  NOT NULL DEFAULT now(),
    PRIMARY KEY (solution_id, kind, object_id),
    CONSTRAINT solution_overrides_kind_known CHECK (
        kind IN ('zone', 'node', 'link', 'port', 'equipment', 'robot')
    )
);

COMMENT ON TABLE solution_overrides IS
    'ADR-068: the live layer of `enabled`. Effective value = this row if present, else the design value from the world pack. Deleting a row returns the object to its design value.';
COMMENT ON COLUMN solution_overrides.object_id IS
    'Overlay object id (editor-minted UUID), composite port id (`{item}-{port}`), or robot instance id.';
