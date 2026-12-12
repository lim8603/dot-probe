-- Restores name the controller they are meant for and the identity the
-- restored chain goes on under (ADR-091).

-- Each restore asked of a robot, one per request id, in the order Solution
-- asked them (`id`), with every input fixed when it was first recorded: each
-- attempt under the request id sends these, never the state of the moment.
-- `target_*`: the controller it is meant for, as that controller announced
-- itself when the request was made. `continue_chain_id`: a fresh identity per
-- request, so every row of the restored chain names the restore it comes from.
-- `copy_*`: the row it goes on from and the identity of that row's chain.
-- `unknown_before`: the earlier restores whose outcome was unknown when this
-- one was made, whose controllers' counts this one's copy lacks.
--
-- `outcome`: `sent` until the target settles it, `applied` once its restored
-- row is taken in, `refused` when the target refused it. Only the target can
-- carry it out, so another controller's WRONG_CONTROLLER settles nothing:
-- `wrong_controller_at` only records that one was seen.
--
-- A restore recorded only in the audit log, asked before this table, has no
-- row here: it is never sent again and wakes no fill.
CREATE TABLE public.robot_counter_restores (
    request_id uuid PRIMARY KEY,
    id bigserial NOT NULL UNIQUE,
    robot_instance_id uuid NOT NULL REFERENCES public.robot_instances(id) ON DELETE CASCADE,
    restart_id bigint REFERENCES public.robot_counter_restarts(id) ON DELETE SET NULL,
    target_chain_id text NOT NULL,
    target_host_id text NOT NULL,
    continue_chain_id text NOT NULL UNIQUE,
    copy_seq bigint NOT NULL,
    copy_hash bytea NOT NULL,
    copy_chain_id text NOT NULL,
    first_hash bytea,
    unknown_before uuid[] NOT NULL DEFAULT '{}',
    outcome text NOT NULL DEFAULT 'sent' CHECK (outcome IN ('sent', 'applied', 'refused')),
    wrong_controller_at timestamptz,
    asked_at timestamptz NOT NULL DEFAULT now(),
    settled_at timestamptz
);

CREATE INDEX idx_robot_counter_restores_robot
    ON public.robot_counter_restores (robot_instance_id, id);

-- The controller each robot is connected with now, as its fleet last relayed
-- its announce: what a restore is aimed at. `connected` false = the fleet did
-- not list the robot on the last read.
CREATE TABLE public.robot_counter_links (
    robot_instance_id uuid PRIMARY KEY REFERENCES public.robot_instances(id) ON DELETE CASCADE,
    connected boolean NOT NULL,
    chain_id text NOT NULL DEFAULT '',
    host_id text NOT NULL DEFAULT '',
    restore_target boolean NOT NULL DEFAULT false,
    seen_at timestamptz NOT NULL DEFAULT now()
);

-- The hardware value of the PC that wrote each row, as its body carries it.
ALTER TABLE public.robot_counter_rows ADD COLUMN host_id text;

-- `held`: a row of a restored chain kept apart from the held chain, while its
-- restore is not yet confirmed or after a later restore took the chain over.
ALTER TABLE public.robot_counter_rows DROP CONSTRAINT robot_counter_rows_verdict_check;
ALTER TABLE public.robot_counter_rows ADD CONSTRAINT robot_counter_rows_verdict_check
    CHECK (verdict IN ('verified', 'unverified', 'mismatch', 'held'));

-- A restart per controller identity: another controller seen meanwhile no
-- longer ends one, and one that ended is never opened again. Every row names
-- its chain, so a restart without an identity is not kept, nor is what was
-- recorded to tell such a restart apart. `forked`: two rows of its identity
-- share a number with different hashes, as a cloned disk makes them, so no
-- restore can tell which controller it would be meant for.
DELETE FROM public.robot_counter_restarts WHERE new_chain_id IS NULL;
ALTER TABLE public.robot_counter_restarts
    ALTER COLUMN new_chain_id SET NOT NULL,
    DROP COLUMN first_row_seen,
    DROP COLUMN first_row_identified,
    DROP COLUMN by_identity,
    ADD COLUMN forked boolean NOT NULL DEFAULT false;
DROP INDEX public.idx_robot_counter_restarts_open;
CREATE UNIQUE INDEX idx_robot_counter_restarts_open
    ON public.robot_counter_restarts (robot_instance_id, new_chain_id)
    WHERE ended_at IS NULL;

-- Every row names its chain, so the held chain's identity is never looked for
-- in rows kept before.
ALTER TABLE public.robot_counters DROP COLUMN identity_read;
