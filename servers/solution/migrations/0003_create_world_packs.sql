-- data_model.md §2.3 — world_packs
-- BR-SOL-07: World Pack is immutable; an IR edit issues a new hash as a new row.
CREATE TABLE world_packs (
    id              UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    layout_id       UUID        NOT NULL REFERENCES layouts (id),
    world_pack_hash VARCHAR(64) NOT NULL,
    manifest        JSONB       NOT NULL,
    world_ir        JSONB       NOT NULL,
    meta_mapping    JSONB,
    pack_data       BYTEA,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX idx_world_packs_hash ON world_packs (world_pack_hash);
CREATE INDEX idx_world_packs_layout ON world_packs (layout_id);
