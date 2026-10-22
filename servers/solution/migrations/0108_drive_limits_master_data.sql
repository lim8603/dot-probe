-- 0108 — the master data a robot's drive limits come from (ADR-099 D2 · D4 · D9).
--
-- A robot drives by the lowest of its hardware, the site's tuning of its empty
-- profile, that profile scaled to the gross mass, and what its load declares.
-- The load side is, first found wins: a (robot model × payload) override, a
-- number pinned on the payload, the lowest preset of the payload's tags. Tags
-- are site-made — none are seeded.
--
-- Limits and vibration bands are stored as the motion kernel's `Declared`
-- shape (`{ limits: { speed_mps, accel_mps2, … }, bands: [ … ] }`); the server
-- checks them with the kernel before writing. Absent axes = no limit.

-- The site's empty profile and the body facts gross mass and tipping need.
ALTER TABLE robot_models
    ADD COLUMN drive_profile      JSONB NOT NULL DEFAULT '{}'::jsonb,
    ADD COLUMN body_mass_kg       DOUBLE PRECISION
        CHECK (body_mass_kg IS NULL OR body_mass_kg > 0),
    ADD COLUMN support_width_mm   INTEGER
        CHECK (support_width_mm IS NULL OR support_width_mm > 0),
    ADD COLUMN deck_height_mm     INTEGER
        CHECK (deck_height_mm IS NULL OR deck_height_mm >= 0),
    ADD COLUMN body_cog_height_mm INTEGER
        CHECK (body_cog_height_mm IS NULL OR body_cog_height_mm > 0);

COMMENT ON COLUMN robot_models.drive_profile IS
    'The site''s tuned empty profile, per axis (ADR-099 D9): a motion-kernel `Axes`. Absent axis = the hardware''s.';
COMMENT ON COLUMN robot_models.body_mass_kg IS
    'Mass without a load, kg. Gross-mass scaling is left out while NULL.';
COMMENT ON COLUMN robot_models.support_width_mm IS
    'Track between the outermost supporting wheels, mm (tipping).';
COMMENT ON COLUMN robot_models.deck_height_mm IS
    'Height of the surface a load sits on, mm (tipping).';
COMMENT ON COLUMN robot_models.body_cog_height_mm IS
    'Height of the empty body''s centre of gravity, mm (tipping).';

DROP VIEW robot_model_rows;
CREATE VIEW robot_model_rows AS
SELECT m.*,
       (SELECT count(*) FROM robot_instances r WHERE r.model_id = m.id) AS instance_count,
       (SELECT count(DISTINCT s.id)
          FROM solutions s, jsonb_array_elements(s.robot_assignments) a
         WHERE a ->> 'model_id' = m.id::text)                              AS solution_count
FROM robot_models m;

COMMENT ON VIEW robot_model_rows IS
    'TASK-188: `robot_models` plus `instance_count` and `solution_count` (rosters naming the model). List, get and the delete refusal read this; writes go to `robot_models`.';

-- What a payload pins for itself, and where its load sits.
ALTER TABLE payloads
    ADD COLUMN drive_limits  JSONB NOT NULL DEFAULT '{}'::jsonb,
    ADD COLUMN cog_height_mm INTEGER
        CHECK (cog_height_mm IS NULL OR cog_height_mm > 0);

COMMENT ON COLUMN payloads.drive_limits IS
    'Limits and bands a person pinned on this payload (ADR-099 D2): a motion-kernel `Declared`. They stand above its tags.';
COMMENT ON COLUMN payloads.cog_height_mm IS
    'Centre of gravity above the payload''s base, mm. NULL = half its height (an evenly filled load).';

-- Site-made tags: presets that apply live to every payload carrying them.
CREATE TABLE payload_tags (
    id           UUID             PRIMARY KEY DEFAULT gen_random_uuid(),
    name         VARCHAR(200)     NOT NULL UNIQUE,
    drive_limits JSONB            NOT NULL DEFAULT '{}'::jsonb,
    -- Static friction between the load and the deck (sliding).
    friction     DOUBLE PRECISION CHECK (friction IS NULL OR friction > 0),
    created_at   TIMESTAMPTZ      NOT NULL DEFAULT now(),
    updated_at   TIMESTAMPTZ      NOT NULL DEFAULT now()
);

COMMENT ON TABLE payload_tags IS
    'Site-made payload tags (ADR-099 D4): name, preset limits and bands, friction. None are seeded.';

-- A tag in use is not deleted from under its payloads: RESTRICT, and the
-- delete answers 409 with the count first.
CREATE TABLE payload_tag_links (
    payload_id UUID NOT NULL REFERENCES payloads (id) ON DELETE CASCADE,
    tag_id     UUID NOT NULL REFERENCES payload_tags (id) ON DELETE RESTRICT,
    PRIMARY KEY (payload_id, tag_id)
);

CREATE INDEX payload_tag_links_tag ON payload_tag_links (tag_id);

CREATE VIEW payload_tag_rows AS
SELECT t.*,
       (SELECT count(*) FROM payload_tag_links l WHERE l.tag_id = t.id) AS payload_count
FROM payload_tags t;

COMMENT ON VIEW payload_tag_rows IS
    '`payload_tags` plus `payload_count` (payloads carrying the tag). Reads and the delete refusal use this; writes go to `payload_tags`.';

DROP VIEW payload_rows;
CREATE VIEW payload_rows AS
SELECT p.*,
       (SELECT count(*) FROM payload_instances i WHERE i.payload_id = p.id) AS instance_count,
       (SELECT count(*) FROM solutions s
         WHERE s.payload_ids @> jsonb_build_array(p.id::text))           AS solution_count,
       ARRAY(SELECT l.tag_id FROM payload_tag_links l
              WHERE l.payload_id = p.id ORDER BY l.tag_id)               AS tag_ids
FROM payloads p;

COMMENT ON VIEW payload_rows IS
    '`payloads` plus `instance_count`, `solution_count` (solutions declaring the type) and `tag_ids`. List, get and the delete refusal read this; writes go to `payloads`.';

-- A (robot model × payload) override: that model's own numbers for this load.
CREATE TABLE robot_model_payload_limits (
    robot_model_id UUID        NOT NULL REFERENCES robot_models (id) ON DELETE CASCADE,
    payload_id     UUID        NOT NULL REFERENCES payloads (id) ON DELETE CASCADE,
    drive_limits   JSONB       NOT NULL,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (robot_model_id, payload_id)
);

CREATE INDEX robot_model_payload_limits_payload ON robot_model_payload_limits (payload_id);

COMMENT ON TABLE robot_model_payload_limits IS
    'A robot model''s own limits and bands for one payload (ADR-099 D2): stand above the payload''s pinned numbers and tags, and replace gross-mass scaling on the axes they set.';
