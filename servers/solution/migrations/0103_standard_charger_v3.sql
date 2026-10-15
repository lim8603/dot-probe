-- 0103 — the standard charger, version 3: leaving the charger may take a minute.
--
-- Version 2 gave the robot's undock stage 10 s. Leaving a charge dock includes
-- the start warning and the precise slow-down over the way out to the entry
-- node, about 8 s for 0.6 m, so a way out of a metre or more ran past it and
-- failed as a lost signal. Version 3 gives it 60 s, as long as the docking
-- stage, and changes nothing else (ADR-094).
--
-- Version 2 stays as it was in `protocol_versions`, so a solution that pinned
-- it still resolves the same body; only the head moves on.

UPDATE protocols
   SET version = 3, updated_at = now(), body = $j${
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
    {"name": "종료",      "expect": [],           "output": [],                   "timeout_s": 60,   "action": "undock"}
  ]
}$j$
 WHERE is_system AND name = '프로브 표준 충전기' AND version = 2;

INSERT INTO protocol_versions (protocol_id, version, name, medium, active_low, body)
SELECT id, version, name, medium, active_low, body
FROM protocols WHERE is_system AND name = '프로브 표준 충전기' AND version = 3;
