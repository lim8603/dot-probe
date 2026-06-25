-- data_model.md §2.4 — robot_models
CREATE TABLE robot_models (
    id                    UUID         PRIMARY KEY DEFAULT gen_random_uuid(),
    name                  VARCHAR(200) NOT NULL,
    manufacturer          VARCHAR(200) NOT NULL,
    robot_type            VARCHAR(30)  NOT NULL,
    capabilities          JSONB        NOT NULL DEFAULT '[]',
    capability_params     JSONB        NOT NULL DEFAULT '{}',
    kinematics_model      VARCHAR(30),
    localization_strategy VARCHAR(30),
    created_at            TIMESTAMPTZ  NOT NULL DEFAULT now(),
    updated_at            TIMESTAMPTZ  NOT NULL DEFAULT now()
);
