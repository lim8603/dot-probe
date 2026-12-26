-- The settings a redundant pair's two fleets start on, saved from the console: automatic
-- failover, where the pair keeps its ledger and how long its lease lasts. NULL, all three
-- together, = never saved: each fleet starts on what its host's agent holds, as before.
-- `lease_ttl_ms` beside them is another value: what the holder last said it runs on. See
-- ADR-081.

ALTER TABLE public.fleet_pairs
    ADD COLUMN ha character varying(16),
    ADD COLUMN ha_db character varying(16),
    ADD COLUMN lease_ttl_secs integer,
    ADD CONSTRAINT fleet_pairs_ha_check
        CHECK (ha IN ('off', 'external', 'builtin')),
    ADD CONSTRAINT fleet_pairs_ha_db_check
        CHECK (ha_db IN ('shared', 'replicated')),
    ADD CONSTRAINT fleet_pairs_lease_ttl_secs_check
        CHECK (lease_ttl_secs > 0),
    ADD CONSTRAINT fleet_pairs_settings_together
        CHECK ((ha IS NULL) = (ha_db IS NULL) AND (ha IS NULL) = (lease_ttl_secs IS NULL));

COMMENT ON COLUMN public.fleet_pairs.ha IS 'Automatic failover the two fleets are to start on: off, external or builtin. NULL = never saved.';
COMMENT ON COLUMN public.fleet_pairs.ha_db IS 'Where the pair keeps its ledger: shared or replicated. NULL = never saved.';
COMMENT ON COLUMN public.fleet_pairs.lease_ttl_secs IS 'How long the pair''s lease lasts after a renewal, seconds. NULL = never saved.';

-- What the last install of a fleet that was seen through carried of them. It outlives the
-- pair, so that an install that leaves one is told to run as a single fleet again.
ALTER TABLE public.sw_instances
    ADD COLUMN fleet_pair_sent jsonb;

COMMENT ON COLUMN public.sw_instances.fleet_pair_sent IS 'The redundancy settings the last completed install carried to this fleet: {ha, ha_db, lease_ttl_secs}. NULL = none ever.';
