-- data_model.md §2.10 — instruction_steps
CREATE TABLE instruction_steps (
    id         UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    pack_id    UUID        NOT NULL REFERENCES work_instruction_packs (id),
    sequence   INT         NOT NULL,
    step_type  VARCHAR(30) NOT NULL,
    parameters JSONB       NOT NULL
);

CREATE UNIQUE INDEX idx_instruction_steps_pack_seq ON instruction_steps (pack_id, sequence);
