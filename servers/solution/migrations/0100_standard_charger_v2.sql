-- 0100 — the standard charger, version 2: the body says what the robot does at
-- the charger, so a robot that works the charger over its own PIO can run it
-- (ADR-085).
--
-- Version 1 could not say when the robot docks, closes and opens its charge
-- contactor, or leaves, nor which signal is the charger's output. Version 2
-- adds exactly that, and nothing else changes:
--   - `role`: the charger's CHARGING = charging (the contactor opens only once
--     it is off).
--   - `action` (stages numbered from 0): 1 dock, 2 charge_connect (the
--     contactor closes on READY, before CHG_REQ asks for power), 4
--     charge_disconnect (it opens once CHARGING is off, before COMPT), 6 undock.
--
-- Version 1 stays as it was in `protocol_versions`, so a solution that pinned
-- it still resolves the same body; only the head moves on.

UPDATE protocols
   SET version = 2, updated_at = now(), body = $j${
  "signals": {
    "robot_to_equipment": [
      {"bit": 0, "name": "VALID",   "behavior": "LEVEL_HOLD"},
      {"bit": 1, "name": "DOCKED",  "behavior": "STATE_MIRROR"},
      {"bit": 2, "name": "CHG_REQ", "behavior": "LEVEL_HOLD"},
      {"bit": 3, "name": "COMPT",   "behavior": "LEVEL_HOLD"}
    ],
    "equipment_to_robot": [
      {"bit": 0, "name": "READY",    "behavior": "LEVEL_HOLD"},
      {"bit": 1, "name": "CHARGING", "behavior": "STATE_MIRROR", "role": "charging"},
      {"bit": 2, "name": "CHG_DONE", "behavior": "LEVEL_HOLD"},
      {"bit": 3, "name": "HO_AVBL",  "behavior": "LEVEL_HOLD"}
    ]
  },
  "stages": [
    {"name": "초기화",    "expect": [],           "output": [],                   "timeout_s": 10},
    {"name": "도킹·개시", "expect": [],           "output": ["VALID", "DOCKED"],  "timeout_s": 60,   "action": "dock"},
    {"name": "충전 요청", "expect": ["READY"],    "output": ["VALID", "CHG_REQ"], "timeout_s": 30,   "action": "charge_connect"},
    {"name": "충전 중",   "expect": ["CHARGING"], "output": ["VALID", "CHG_REQ"], "timeout_s": 3600},
    {"name": "충전 완료", "expect": ["CHG_DONE"], "output": ["VALID", "CHG_REQ"], "timeout_s": 60,   "action": "charge_disconnect"},
    {"name": "분리",      "expect": ["HO_AVBL"],  "output": ["VALID", "COMPT"],   "timeout_s": 30},
    {"name": "종료",      "expect": [],           "output": [],                   "timeout_s": 10,   "action": "undock"}
  ]
}$j$
 WHERE is_system AND name = '프로브 표준 충전기' AND version = 1;

INSERT INTO protocol_versions (protocol_id, version, name, medium, active_low, body)
SELECT id, version, name, medium, active_low, body
FROM protocols WHERE is_system AND name = '프로브 표준 충전기' AND version = 2;
