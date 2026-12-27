-- The witness records that a fleet drives without the lease beside the one that holds it, for
-- the holder to raise. See ADR-081.

ALTER TABLE public.fleet_pair_events
    DROP CONSTRAINT fleet_pair_events_kind_check,
    ADD CONSTRAINT fleet_pair_events_kind_check
        CHECK (kind IN ('rejoin', 'unexplained', 'diverged', 'both_drive'));

COMMENT ON COLUMN public.sw_instances.fleet_pair_left IS 'The pair this fleet install was last in and that was undone, with where its lease stood: {pair_id, ha, ha_db, holder, generation, standby_db, lease_db, lease_timeline}; holder = the install with the last records: whose host held the lease last, or that a person had go on in the place of the other one since; none with a generation = nobody can tell. {started: true} = this fleet drove since without the lease. {asked: true} = a person had it go on in the place of the other one. The pair goes on from it when it is made again.';
