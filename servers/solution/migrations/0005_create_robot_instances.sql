-- data_model.md §2.5 — robot_instances
CREATE TABLE robot_instances (
    id                         UUID         PRIMARY KEY DEFAULT gen_random_uuid(),
    model_id                   UUID         NOT NULL REFERENCES robot_models (id),
    serial_number              VARCHAR(100) NOT NULL,
    capabilities_override      JSONB,
    capability_params_override JSONB,
    created_at                 TIMESTAMPTZ  NOT NULL DEFAULT now(),
    updated_at                 TIMESTAMPTZ  NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX idx_robot_instances_serial ON robot_instances (serial_number);
CREATE INDEX idx_robot_instances_model ON robot_instances (model_id);
