-- What is needed to tell which of a redundant pair's two fleets drove last, after both hosts
-- went down and after the pair was undone and made again. See ADR-081 and ADR-082.

ALTER TABLE public.sw_instances
    ADD COLUMN heard_running_at timestamp with time zone,
    ADD COLUMN fleet_pair_left jsonb;

COMMENT ON COLUMN public.sw_instances.heard_running_at IS 'When the program was last heard running. It outlives a report that it does not run, as after its host booted. NULL = never, or a person has stopped it since.';
COMMENT ON COLUMN public.sw_instances.fleet_pair_left IS 'The pair this fleet install was last in and that was undone, with where its lease stood: {pair_id, ha, ha_db, holder, generation, standby_db, lease_db, lease_timeline}; holder = the install whose host held it last. The pair goes on from it when it is made again.';
