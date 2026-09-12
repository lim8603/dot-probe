-- 0060 — the generic rows the swap axis needs (ADR-069, TASK-180 S8 보류분).
--
-- 0057 put `is_system` on `robot_models` and `payloads` but seeded nothing: the
-- values are site knowledge, so they waited on a decision (HC-2026-09-12-001,
-- Master #197).
--
-- Decision: **one generic robot model per kind** and **one generic payload type
-- on each side of the tracking split**.
--
-- Why per kind: a swap only holds within a kind (ADR-069 결정 1). With a single
-- generic model, six of the seven kinds could not start a simulation-first run
-- at all — there would be nothing of their kind to swap away from.
--
-- Why two payloads: `instance_tracking` is what decides whether a payload
-- *can* be swapped (an untracked one has no instance to move, so the swap API
-- refuses it). A generic on only one side leaves the other half unable to start.
--
-- What is deliberately left empty: dimensions, weight, payload capacity,
-- battery, comm. A generic row stands for "not decided yet", and a plausible
-- number is worse than a blank — it survives into a plan nobody revisits and
-- then reads as a measurement. The swap fills them in from the real model.

-- The drive is the one property some kinds *do* decide: a humanoid walks and a
-- quadruped walks on four. The mobile three (agv · amr · forklift) accept
-- differential/steering/mecanum/omni, and picking one for them would be
-- exactly the plausible-number mistake above — so they stay NULL, as do the
-- fixed kinds, which 0056 says have no drive at all.
INSERT INTO robot_models (name, robot_kind, drive, multi_load, is_system) VALUES
    ('범용 AGV',        'agv',         NULL,           false, true),
    ('범용 AMR',        'amr',         NULL,           false, true),
    ('범용 지게차',      'forklift',    NULL,           false, true),
    ('범용 협동로봇',    'cobot',       NULL,           false, true),
    ('범용 매니퓰레이터', 'manipulator', NULL,           false, true),
    ('범용 휴머노이드',   'humanoid',    'bipedal',      false, true),
    ('범용 4족보행',     'quadruped',   'quadrupedal',  false, true);

-- One slot, not zero: a model with no slot cannot carry anything, and a
-- simulation that cannot move a payload is not a rehearsal of the site. One is
-- also what `multi_load = false` means (0056), so the two agree by construction.
-- The cell id follows the default naming `CellArray` generates (row letter +
-- column number, no `-L` suffix at one level) so an operator editing this model
-- sees the same vocabulary the editor would have produced.
UPDATE robot_models
SET payload_slots = '{"rows": 1, "cols": 1, "levels": 1,
                      "cells": [{"id": "A1", "row": 0, "col": 0, "level": 0}]}'::jsonb
WHERE is_system;

INSERT INTO payloads (name, instance_tracking, is_system) VALUES
    ('범용 운반물 (개체 추적)',    true,  true),
    ('범용 운반물 (추적 안 함)',   false, true);
