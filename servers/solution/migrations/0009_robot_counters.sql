-- Each robot's lifetime counters as its fleet relayed them, and how they check
-- against the chain the robot keeps (ADR-091). Keyed by the robot instance:
-- the robot knows itself by that id, never by its editable serial.

-- Every chain row received, once per (seq, hash), with what checking it found.
-- `verdict`: `verified` = it follows the row before it; `unverified` = rows
-- before it were not seen; `mismatch` = refused, `reason` says why.
CREATE TABLE public.robot_counter_rows (
    id bigserial PRIMARY KEY,
    robot_instance_id uuid NOT NULL REFERENCES public.robot_instances(id) ON DELETE CASCADE,
    seq bigint NOT NULL,
    kind text NOT NULL,
    body bytea NOT NULL,
    hash bytea NOT NULL,
    fleet_received_at timestamptz NOT NULL,
    received_at timestamptz NOT NULL DEFAULT now(),
    verdict text NOT NULL CHECK (verdict IN ('verified', 'unverified', 'mismatch')),
    reason text,
    CHECK ((verdict = 'mismatch') = (reason IS NOT NULL))
);

CREATE UNIQUE INDEX idx_robot_counter_rows_row
    ON public.robot_counter_rows (robot_instance_id, seq, hash);

-- One row per robot that sent anything: the last row taken in, its values, and
-- the chain's state. The row columns are NULL while every row received was
-- refused. `chain` only worsens (verified < unverified < mismatch) until a
-- person acts; `mismatch_reason` is the reason that made it a mismatch.
CREATE TABLE public.robot_counters (
    robot_instance_id uuid PRIMARY KEY REFERENCES public.robot_instances(id) ON DELETE CASCADE,
    seq bigint,
    kind text,
    hash bytea,
    taken_ms bigint,
    robot jsonb NOT NULL DEFAULT '[]'::jsonb,
    parts jsonb NOT NULL DEFAULT '[]'::jsonb,
    fleet_received_at timestamptz,
    received_at timestamptz,
    chain text NOT NULL CHECK (chain IN ('verified', 'unverified', 'mismatch')),
    mismatch_reason text,
    updated_at timestamptz NOT NULL DEFAULT now(),
    CHECK ((chain = 'mismatch') = (mismatch_reason IS NOT NULL))
);
