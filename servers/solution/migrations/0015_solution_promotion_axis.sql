-- ADR-020 promotion axis (TASK-058E): draft -> (gate) -> live <-> (switch) -> retired.
-- Orthogonal to the execution axis (`state`) and the environment profile.
ALTER TABLE solutions
    ADD COLUMN lifecycle VARCHAR(10) NOT NULL DEFAULT 'draft';

-- ADR-020 adds Layout Integrity as the fifth promotion-gate check.
ALTER TABLE promotion_gates
    ADD COLUMN layout_integrity_passed BOOLEAN NOT NULL DEFAULT false;

-- ADR-022: at most one live "관제 연결" per background CAD (= layout), enforced
-- at the database level so a racing promote can never yield two live solutions.
CREATE UNIQUE INDEX uniq_solutions_live_per_layout
    ON solutions (layout_id) WHERE lifecycle = 'live';
