-- data_model.md §2.13 — promotion_gates
-- BR-SOL-03: force_approved requires force_reason.
CREATE TABLE promotion_gates (
    id                   UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    solution_id          UUID        NOT NULL REFERENCES solutions (id),
    replay_passed        BOOLEAN     NOT NULL DEFAULT false,
    benchmark_passed     BOOLEAN     NOT NULL DEFAULT false,
    contract_test_passed BOOLEAN     NOT NULL DEFAULT false,
    compatibility_passed BOOLEAN     NOT NULL DEFAULT false,
    force_approved       BOOLEAN     NOT NULL DEFAULT false,
    force_reason         TEXT,
    approved_by          UUID        REFERENCES users (id),
    approved_at          TIMESTAMPTZ,
    created_at           TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_promotion_gates_solution ON promotion_gates (solution_id);
