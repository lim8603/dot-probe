-- Two run settings of a simulation scenario. Where the order simulator, standing in for the
-- upstream, has a payload go when the fleet refuses to withdraw its order: NULL = back to
-- where the order took it from. And when each reservation publishes first after a start:
-- NULL = as the simulator itself is set up (ORDER_SIM_START), how every scenario ran
-- before. See ADR-035 and ADR-043.

ALTER TABLE public.simulation_jobs
    ADD COLUMN cancel_destination character varying(200),
    ADD COLUMN first_firing character varying(20),
    ADD CONSTRAINT simulation_jobs_first_firing_check
        CHECK (first_firing IN ('one_period_out', 'spread'));

COMMENT ON COLUMN public.simulation_jobs.cancel_destination IS 'Where a payload goes when the fleet refuses to withdraw its order, named as a reservation''s destination is. NULL = back to the order''s own origin.';
COMMENT ON COLUMN public.simulation_jobs.first_firing IS 'When each reservation publishes first after a start: one_period_out, or spread evenly over its first period. NULL = as the simulator''s ORDER_SIM_START says.';
