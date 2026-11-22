-- A free-text note on a user account, for what the other fields do not hold
-- (who the account is for, a shift, a reminder). Optional; NULL = none.

ALTER TABLE public.users ADD COLUMN note text;
