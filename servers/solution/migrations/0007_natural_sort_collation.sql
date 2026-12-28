-- The order list pages sort text in: digits by their value, so RL-2 comes
-- before RL-10 and BATT-50 before BATT-100, across page boundaries, as people
-- read names. ICU root locale with numeric ordering; letters keep the root
-- order, case only breaks ties.

CREATE COLLATION IF NOT EXISTS public.probe_natural (provider = icu, locale = 'und-u-kn');
