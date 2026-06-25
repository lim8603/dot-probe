-- data_model.md §2.7 — payloads
CREATE TABLE payloads (
    id                UUID             PRIMARY KEY DEFAULT gen_random_uuid(),
    name              VARCHAR(200)     NOT NULL,
    weight_kg         DOUBLE PRECISION,
    volume_m3         DOUBLE PRECISION,
    material          VARCHAR(100),
    handling_notes    TEXT,
    instance_tracking BOOLEAN          NOT NULL DEFAULT false,
    created_at        TIMESTAMPTZ      NOT NULL DEFAULT now(),
    updated_at        TIMESTAMPTZ      NOT NULL DEFAULT now()
);
