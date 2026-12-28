-- The witness records that a fleet drives without the lease beside the one that holds it, for
-- the holder to raise. See ADR-081.

ALTER TABLE public.fleet_pair_events
    DROP CONSTRAINT fleet_pair_events_kind_check,
    ADD CONSTRAINT fleet_pair_events_kind_check
        CHECK (kind IN ('rejoin', 'unexplained', 'diverged', 'both_drive'));

ALTER TABLE public.sw_instances ADD COLUMN last_ran_at timestamp with time zone;
UPDATE public.sw_instances SET last_ran_at = heard_running_at;

COMMENT ON COLUMN public.sw_instances.last_ran_at IS 'When the program''s agent last said that it runs. Unlike heard_running_at it is not set by a start from here, which may come to nothing, and outlives a stop. NULL = never.';

COMMENT ON COLUMN public.sw_instances.fleet_pair_left IS 'The pair this fleet install was last in and that was undone, with where its lease stood: {pair_id, ha, ha_db, holder, generation, standby_db, lease_db, lease_timeline}; holder = the install with the last records: whose host held the lease last, or that a person had go on in the place of the other one since; none with a generation = nobody can tell. {started: true} = this fleet drove since without the lease. {asked: true} = a person had it go on in the place of the other one, or start beside it while that one ran. The pair goes on from it when it is made again.';
