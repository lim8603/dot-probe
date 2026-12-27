-- Which fleet of a redundant pair a person had go on while automatic failover is off, so that
-- the pair's lease is given to it without the other host. See ADR-081.

ALTER TABLE public.fleet_pairs
    ADD COLUMN alone_install_id uuid;

ALTER TABLE ONLY public.fleet_pairs
    ADD CONSTRAINT fleet_pairs_alone_install_id_fkey
        FOREIGN KEY (alone_install_id) REFERENCES public.sw_instances(id) ON DELETE SET NULL;

COMMENT ON COLUMN public.fleet_pairs.alone_install_id IS 'The fleet install a person last started to go on alone while automatic failover was off; its host is given the lease whatever is known of the other one. NULL = none, or the other one has driven or was started without the lease since.';

COMMENT ON COLUMN public.sw_instances.fleet_pair_left IS 'The pair this fleet install was last in and that was undone, with where its lease stood: {pair_id, ha, ha_db, holder, generation, standby_db, lease_db, lease_timeline}; holder = the install whose host held it last. With {started: true} once the fleet was started since. The pair goes on from it when it is made again.';
