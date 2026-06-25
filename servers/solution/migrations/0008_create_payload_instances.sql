-- data_model.md §2.8 — payload_instances
-- BR: instances allowed only for payloads with instance_tracking = true;
--     usage_count/last_* fields auto-updated on task-completion events.
CREATE TABLE payload_instances (
    id                 UUID         PRIMARY KEY DEFAULT gen_random_uuid(),
    payload_id         UUID         NOT NULL REFERENCES payloads (id),
    serial_number      VARCHAR(100) NOT NULL,
    state              VARCHAR(20)  NOT NULL DEFAULT 'Active',
    usage_count        INT          NOT NULL DEFAULT 0,
    max_usage          INT,
    last_known_zone_id VARCHAR(100),
    last_robot_id      UUID,
    last_tracked_at    TIMESTAMPTZ,
    created_at         TIMESTAMPTZ  NOT NULL DEFAULT now(),
    updated_at         TIMESTAMPTZ  NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX idx_payload_instances_serial ON payload_instances (serial_number);
CREATE INDEX idx_payload_instances_payload ON payload_instances (payload_id);
CREATE INDEX idx_payload_instances_zone ON payload_instances (last_known_zone_id)
    WHERE last_known_zone_id IS NOT NULL;
