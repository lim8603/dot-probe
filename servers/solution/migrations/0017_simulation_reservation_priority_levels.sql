-- A reservation's priority is one of the four levels an order can ask for: 0 low,
-- 1 normal, 2 high, 3 urgent. 0 used to be what a reservation that named none got,
-- so those rows become normal, which is what naming none means now. See ADR-114.

UPDATE public.simulation_reservations SET priority = 1 WHERE priority = 0;
UPDATE public.simulation_reservations SET priority = 3 WHERE priority > 3;

ALTER TABLE public.simulation_reservations
    ALTER COLUMN priority SET DEFAULT 1,
    DROP CONSTRAINT simulation_reservations_priority_non_negative,
    ADD CONSTRAINT simulation_reservations_priority_level
        CHECK (priority >= 0 AND priority <= 3);
