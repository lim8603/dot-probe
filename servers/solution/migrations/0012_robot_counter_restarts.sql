-- Each restart of a robot's counters chain Solution saw: another controller
-- than the one the held chain came from began its own chain (ADR-091). The
-- restores asked while it is open are bound to it (their audit records name
-- it), and it ends when a restored row going on from one of their copies is
-- taken in, or when that copy turns out stale. At most one is open per robot;
-- a controller of another identity seen meanwhile ends it and opens its own.
--
-- `new_chain_id`: the new controller's identity, once a row of it carried one.
-- `first_row_seen`: its row 1 was seen. `first_row_identified`: that row
-- carried an identity, so the robot tells a copy by identity. `by_identity`:
-- a row of it carried another identity than the held chain's.
CREATE TABLE public.robot_counter_restarts (
    id bigserial PRIMARY KEY,
    robot_instance_id uuid NOT NULL REFERENCES public.robot_instances(id) ON DELETE CASCADE,
    new_chain_id text,
    first_row_seen boolean NOT NULL DEFAULT false,
    first_row_identified boolean NOT NULL DEFAULT false,
    by_identity boolean NOT NULL DEFAULT false,
    opened_at timestamptz NOT NULL DEFAULT now(),
    ended_at timestamptz
);

CREATE UNIQUE INDEX idx_robot_counter_restarts_open
    ON public.robot_counter_restarts (robot_instance_id)
    WHERE ended_at IS NULL;

-- Whether the held chain's identity has been looked for in the rows kept
-- before identities were stored; done once per robot.
ALTER TABLE public.robot_counters ADD COLUMN identity_read boolean NOT NULL DEFAULT false;

-- A chain held as restarted when this ran gets its restart from the rows it
-- refused as the new controller's.
INSERT INTO public.robot_counter_restarts
       (robot_instance_id, new_chain_id, first_row_seen, first_row_identified, by_identity)
SELECT c.robot_instance_id,
       (SELECT r.chain_id FROM public.robot_counter_rows r
         WHERE r.robot_instance_id = c.robot_instance_id AND r.reason = 'chain_restarted'
           AND r.chain_id IS NOT NULL
         ORDER BY r.id DESC LIMIT 1),
       EXISTS (SELECT 1 FROM public.robot_counter_rows r
                WHERE r.robot_instance_id = c.robot_instance_id AND r.seq = 1
                  AND r.reason = 'chain_restarted'),
       EXISTS (SELECT 1 FROM public.robot_counter_rows r
                WHERE r.robot_instance_id = c.robot_instance_id AND r.seq = 1
                  AND r.reason = 'chain_restarted' AND r.chain_id IS NOT NULL),
       EXISTS (SELECT 1 FROM public.robot_counter_rows r
                WHERE r.robot_instance_id = c.robot_instance_id AND r.reason = 'chain_restarted'
                  AND r.chain_id IS NOT NULL AND r.chain_id <> c.chain_id)
  FROM public.robot_counters c
 WHERE c.chain = 'mismatch' AND c.mismatch_reason = 'chain_restarted';
