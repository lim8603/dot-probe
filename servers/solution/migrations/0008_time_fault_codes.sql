-- Why a host has not taken its time role, and why a host failed a sync-all,
-- as a fixed code a screen can word in its own language; the text beside it
-- stays as the detail. NULL = no fault, or a fault recorded before the code.

ALTER TABLE public.sw_instances ADD COLUMN time_role_error_code text;
ALTER TABLE public.clock_sync_results ADD COLUMN reason_code text;
