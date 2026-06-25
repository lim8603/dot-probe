-- data_model.md §2.12 — solutions
-- BR-SOL-01: cannot delete while Running.
-- BR-SOL-02: environment-profile change only in Stopped state.
-- world_pack_hash references the immutable world_packs row by its unique hash.
CREATE TABLE solutions (
    id                  UUID         PRIMARY KEY DEFAULT gen_random_uuid(),
    name                VARCHAR(200) NOT NULL,
    layout_id           UUID         NOT NULL REFERENCES layouts (id),
    world_pack_hash     VARCHAR(64)  NOT NULL REFERENCES world_packs (world_pack_hash),
    robot_assignments   JSONB        NOT NULL,
    policy_json         JSONB,
    sw_package_ids      JSONB,
    state               VARCHAR(30)  NOT NULL DEFAULT 'Created',
    environment_profile VARCHAR(20)  NOT NULL DEFAULT 'SIMULATION',
    created_at          TIMESTAMPTZ  NOT NULL DEFAULT now(),
    updated_at          TIMESTAMPTZ  NOT NULL DEFAULT now(),
    version             INT          NOT NULL DEFAULT 1
);
