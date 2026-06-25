-- data_model.md §2.9 — work_instruction_packs
-- BR-SOL-08: only Approved packs are usable; approval deactivates prior versions.
-- BR-ROB-06: never execute on hash mismatch.
CREATE TABLE work_instruction_packs (
    id             UUID         PRIMARY KEY DEFAULT gen_random_uuid(),
    name           VARCHAR(200) NOT NULL,
    pack_hash      VARCHAR(64)  NOT NULL,
    approval_state VARCHAR(20)  NOT NULL DEFAULT 'Draft',
    zone_binding   JSONB,
    pack_data      BYTEA,
    approved_by    UUID         REFERENCES users (id),
    approved_at    TIMESTAMPTZ,
    created_at     TIMESTAMPTZ  NOT NULL DEFAULT now(),
    updated_at     TIMESTAMPTZ  NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX idx_work_instruction_packs_hash ON work_instruction_packs (pack_hash);
