-- What is needed to answer a host agent that asks whether a fleet of a redundant pair may be
-- started after its host booted. See ADR-081.

ALTER TABLE public.sw_instances
    ADD COLUMN heard_running boolean;

COMMENT ON COLUMN public.sw_instances.heard_running IS 'Whether the program ran when it was last known: by its agent''s report, by a start from here, or by a person who saw it stopped. Unlike state it outlives the contact with the agent. NULL = never known.';

-- Whether install `install` is or was one of a redundant pair, told from either side: one that
-- left its pair may still be judged against its former partner.
CREATE FUNCTION public.fleet_knows_a_pair(install uuid) RETURNS boolean
    LANGUAGE sql STABLE
    AS $$
    SELECT EXISTS (SELECT 1 FROM public.fleet_pairs p
                    WHERE install IN (p.main_install_id, p.backup_install_id))
        OR EXISTS (SELECT 1 FROM public.sw_instances si
                    WHERE si.id = install AND si.fleet_pair_sent IS NOT NULL)
        OR EXISTS (SELECT 1 FROM public.sw_instances o
                    WHERE o.fleet_pair_sent->>'other' = install::text)
$$;
