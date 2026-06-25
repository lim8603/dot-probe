-- data_model.md §2.2 — layouts
CREATE TABLE layouts (
    id                  UUID         PRIMARY KEY DEFAULT gen_random_uuid(),
    name                VARCHAR(200) NOT NULL,
    description         TEXT,
    cad_source_type     VARCHAR(10),
    cad_source_filename VARCHAR(500),
    created_by          UUID         REFERENCES users (id),
    created_at          TIMESTAMPTZ  NOT NULL DEFAULT now(),
    updated_at          TIMESTAMPTZ  NOT NULL DEFAULT now(),
    version             INT          NOT NULL DEFAULT 1
);
