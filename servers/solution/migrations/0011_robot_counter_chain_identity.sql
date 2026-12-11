-- The identity of the chain each counters row belongs to, as its body carries
-- it (ADR-091): a row of another identity is another controller's chain, never
-- the held one's. NULL = the row carries none (a robot older than identities),
-- told by number and hash alone.
ALTER TABLE public.robot_counter_rows ADD COLUMN chain_id text;

-- The held chain's identity: that of the newest row taken into it that carries
-- one. NULL while none has.
ALTER TABLE public.robot_counters ADD COLUMN chain_id text;

-- Each controller's chain apart: the rows refused as another chain's are read
-- by identity when a restore is offered.
CREATE INDEX idx_robot_counter_rows_chain
    ON public.robot_counter_rows (robot_instance_id, chain_id)
    WHERE chain_id IS NOT NULL;
