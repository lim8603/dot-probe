-- 0099 — standard templates, version 2: the protocol body learns what the
-- robot's executor needs (ADR-085).
--
-- Version 1 of every standard template could not say which signal is the
-- equipment's payload sensor, pause or error, what the robot does in a stage,
-- or that a stage expects the payload sensor off. Version 2 adds exactly that,
-- and nothing else changes:
--   - `role`: equipment MAT = material, PAUSE = pause, ERROR = error; the
--     robot's ERROR = error.
--   - `action` (stages numbered from 0, a branch's numbered on from the shared
--     stages): 3 dock, 5 transfer, 7 transfer_done, 8 undock.
--   - `expect_off: ["MAT"]`: transfer stages 6-10 (stage 6 = the equipment
--     declares completion with MAT off), load stages 2-5 (the equipment's place
--     is empty).
--
-- Version 1 stays as it was in `protocol_versions`, so a solution that pinned
-- it still resolves the same body; only the head moves on. Door and charger
-- are unchanged. The IR twins take their RF body again, as in 0042 and 0061.

UPDATE protocols
   SET version = 2, updated_at = now(), body = $j${
  "signals": {
    "robot_to_equipment": [
      {"bit": 0, "name": "PORT", "behavior": "DONT_CARE"},
      {"bit": 1, "name": "VALID", "behavior": "LEVEL_HOLD"},
      {"bit": 2, "name": "TR_REQ", "behavior": "LEVEL_HOLD"},
      {"bit": 3, "name": "SEND", "behavior": "LEVEL_HOLD"},
      {"bit": 4, "name": "RCV", "behavior": "LEVEL_HOLD"},
      {"bit": 5, "name": "COMPT", "behavior": "LEVEL_HOLD"},
      {"bit": 6, "name": "PAUSE", "behavior": "FAULT"},
      {"bit": 7, "name": "ERROR", "behavior": "FAULT", "role": "error"}
    ],
    "equipment_to_robot": [
      {"bit": 0, "name": "L_REQ", "behavior": "REQ"},
      {"bit": 1, "name": "U_REQ", "behavior": "REQ"},
      {"bit": 2, "name": "SEND", "behavior": "LEVEL_HOLD"},
      {"bit": 3, "name": "RCV", "behavior": "LEVEL_HOLD"},
      {"bit": 4, "name": "MAT", "behavior": "STATE_MIRROR", "role": "material"},
      {"bit": 5, "name": "PAUSE", "behavior": "FAULT", "role": "pause"},
      {"bit": 6, "name": "ERROR", "behavior": "FAULT", "role": "error"}
    ]
  },
  "stages": [
    {"name": "초기화", "expect": [], "output": [], "timeout_s": 10},
    {"name": "로봇 준비", "expect": [], "output": ["VALID"], "timeout_s": 60},
    {"name": "설비 준비", "expect": ["U_REQ", "MAT"], "output": ["VALID"], "timeout_s": 180},
    {"name": "로봇 도킹", "expect": ["U_REQ", "MAT"], "output": ["VALID", "TR_REQ"], "timeout_s": 300, "action": "dock"},
    {"name": "로봇 받기 준비", "expect": ["U_REQ", "MAT"], "output": ["VALID", "TR_REQ", "RCV"], "timeout_s": 60},
    {"name": "설비 보내기", "expect": ["U_REQ", "MAT", "SEND"], "output": ["VALID", "TR_REQ", "RCV"], "timeout_s": 60, "action": "transfer"},
    {"name": "설비 보내기 완료", "expect": ["U_REQ"], "expect_off": ["MAT"], "output": ["VALID", "TR_REQ", "RCV"], "timeout_s": 300},
    {"name": "로봇 받기 완료", "expect": ["U_REQ"], "expect_off": ["MAT"], "output": ["VALID"], "timeout_s": 60, "action": "transfer_done"},
    {"name": "로봇 언도킹", "expect": ["U_REQ"], "expect_off": ["MAT"], "output": ["VALID", "COMPT"], "timeout_s": 300, "action": "undock"},
    {"name": "설비 종료", "expect": [], "expect_off": ["MAT"], "output": ["VALID", "COMPT"], "timeout_s": 10},
    {"name": "로봇 종료", "expect": [], "expect_off": ["MAT"], "output": [], "timeout_s": 10}
  ]
}$j$
 WHERE is_system AND name = '프로브 표준 이재 RF' AND version = 1;

UPDATE protocols
   SET version = 2, updated_at = now(), body = $j${
  "signals": {
    "robot_to_equipment": [
      {"bit": 0, "name": "PORT", "behavior": "DONT_CARE"},
      {"bit": 1, "name": "VALID", "behavior": "LEVEL_HOLD"},
      {"bit": 2, "name": "TR_REQ", "behavior": "LEVEL_HOLD"},
      {"bit": 3, "name": "SEND", "behavior": "LEVEL_HOLD"},
      {"bit": 4, "name": "RCV", "behavior": "LEVEL_HOLD"},
      {"bit": 5, "name": "COMPT", "behavior": "LEVEL_HOLD"},
      {"bit": 6, "name": "PAUSE", "behavior": "FAULT"},
      {"bit": 7, "name": "ERROR", "behavior": "FAULT", "role": "error"}
    ],
    "equipment_to_robot": [
      {"bit": 0, "name": "L_REQ", "behavior": "REQ"},
      {"bit": 1, "name": "U_REQ", "behavior": "REQ"},
      {"bit": 2, "name": "SEND", "behavior": "LEVEL_HOLD"},
      {"bit": 3, "name": "RCV", "behavior": "LEVEL_HOLD"},
      {"bit": 4, "name": "MAT", "behavior": "STATE_MIRROR", "role": "material"},
      {"bit": 5, "name": "PAUSE", "behavior": "FAULT", "role": "pause"},
      {"bit": 6, "name": "ERROR", "behavior": "FAULT", "role": "error"}
    ]
  },
  "stages": [
    {"name": "초기화", "expect": [], "output": [], "timeout_s": 10},
    {"name": "로봇 준비", "expect": [], "output": ["VALID"], "timeout_s": 60},
    {"name": "설비 준비", "expect": ["L_REQ"], "expect_off": ["MAT"], "output": ["VALID"], "timeout_s": 180},
    {"name": "로봇 도킹", "expect": ["L_REQ"], "expect_off": ["MAT"], "output": ["VALID", "TR_REQ"], "timeout_s": 300, "action": "dock"},
    {"name": "설비 받기 준비", "expect": ["L_REQ", "RCV"], "expect_off": ["MAT"], "output": ["VALID", "TR_REQ"], "timeout_s": 60},
    {"name": "로봇 놓기", "expect": ["L_REQ", "RCV"], "expect_off": ["MAT"], "output": ["VALID", "TR_REQ", "SEND"], "timeout_s": 60, "action": "transfer"},
    {"name": "설비 받기 완료", "expect": ["L_REQ", "MAT"], "output": ["VALID", "TR_REQ", "SEND"], "timeout_s": 300},
    {"name": "로봇 놓기 완료", "expect": ["L_REQ", "MAT"], "output": ["VALID"], "timeout_s": 60, "action": "transfer_done"},
    {"name": "로봇 언도킹", "expect": ["L_REQ", "MAT"], "output": ["VALID", "COMPT"], "timeout_s": 300, "action": "undock"},
    {"name": "설비 종료", "expect": ["MAT"], "output": ["VALID", "COMPT"], "timeout_s": 10},
    {"name": "로봇 종료", "expect": [], "output": [], "timeout_s": 10}
  ]
}$j$
 WHERE is_system AND name = '프로브 표준 적재 RF' AND version = 1;

UPDATE protocols
   SET version = 2, updated_at = now(), body = $j${
  "signals": {
    "robot_to_equipment": [
      {"bit": 0, "name": "PORT", "behavior": "DONT_CARE"},
      {"bit": 1, "name": "VALID", "behavior": "LEVEL_HOLD"},
      {"bit": 2, "name": "TR_REQ", "behavior": "LEVEL_HOLD"},
      {"bit": 3, "name": "SEND", "behavior": "LEVEL_HOLD"},
      {"bit": 4, "name": "RCV", "behavior": "LEVEL_HOLD"},
      {"bit": 5, "name": "COMPT", "behavior": "LEVEL_HOLD"},
      {"bit": 6, "name": "PAUSE", "behavior": "FAULT"},
      {"bit": 7, "name": "ERROR", "behavior": "FAULT", "role": "error"}
    ],
    "equipment_to_robot": [
      {"bit": 0, "name": "L_REQ", "behavior": "REQ"},
      {"bit": 1, "name": "U_REQ", "behavior": "REQ"},
      {"bit": 2, "name": "SEND", "behavior": "LEVEL_HOLD"},
      {"bit": 3, "name": "RCV", "behavior": "LEVEL_HOLD"},
      {"bit": 4, "name": "MAT", "behavior": "STATE_MIRROR", "role": "material"},
      {"bit": 5, "name": "PAUSE", "behavior": "FAULT", "role": "pause"},
      {"bit": 6, "name": "ERROR", "behavior": "FAULT", "role": "error"}
    ]
  },
  "stages": [
    {"name": "초기화", "expect": [], "output": [], "timeout_s": 10},
    {"name": "로봇 준비", "expect": [], "output": ["VALID"], "timeout_s": 60}
  ],
  "branches": [
    {
      "key": "load", "name": "적재", "when": ["L_REQ"],
      "stages": [
        {"name": "설비 준비", "expect": ["L_REQ"], "expect_off": ["MAT"], "output": ["VALID"], "timeout_s": 180},
        {"name": "로봇 도킹", "expect": ["L_REQ"], "expect_off": ["MAT"], "output": ["VALID", "TR_REQ"], "timeout_s": 300, "action": "dock"},
        {"name": "설비 받기 준비", "expect": ["L_REQ", "RCV"], "expect_off": ["MAT"], "output": ["VALID", "TR_REQ"], "timeout_s": 60},
        {"name": "로봇 놓기", "expect": ["L_REQ", "RCV"], "expect_off": ["MAT"], "output": ["VALID", "TR_REQ", "SEND"], "timeout_s": 60, "action": "transfer"},
        {"name": "설비 받기 완료", "expect": ["L_REQ", "MAT"], "output": ["VALID", "TR_REQ", "SEND"], "timeout_s": 300},
        {"name": "로봇 놓기 완료", "expect": ["L_REQ", "MAT"], "output": ["VALID"], "timeout_s": 60, "action": "transfer_done"},
        {"name": "로봇 언도킹", "expect": ["L_REQ", "MAT"], "output": ["VALID", "COMPT"], "timeout_s": 300, "action": "undock"},
        {"name": "설비 종료", "expect": ["MAT"], "output": ["VALID", "COMPT"], "timeout_s": 10},
        {"name": "로봇 종료", "expect": [], "output": [], "timeout_s": 10}
      ]
    },
    {
      "key": "transfer", "name": "이재", "when": ["U_REQ"],
      "stages": [
        {"name": "설비 준비", "expect": ["U_REQ", "MAT"], "output": ["VALID"], "timeout_s": 180},
        {"name": "로봇 도킹", "expect": ["U_REQ", "MAT"], "output": ["VALID", "TR_REQ"], "timeout_s": 300, "action": "dock"},
        {"name": "로봇 받기 준비", "expect": ["U_REQ", "MAT"], "output": ["VALID", "TR_REQ", "RCV"], "timeout_s": 60},
        {"name": "설비 보내기", "expect": ["U_REQ", "MAT", "SEND"], "output": ["VALID", "TR_REQ", "RCV"], "timeout_s": 60, "action": "transfer"},
        {"name": "설비 보내기 완료", "expect": ["U_REQ"], "expect_off": ["MAT"], "output": ["VALID", "TR_REQ", "RCV"], "timeout_s": 300},
        {"name": "로봇 받기 완료", "expect": ["U_REQ"], "expect_off": ["MAT"], "output": ["VALID"], "timeout_s": 60, "action": "transfer_done"},
        {"name": "로봇 언도킹", "expect": ["U_REQ"], "expect_off": ["MAT"], "output": ["VALID", "COMPT"], "timeout_s": 300, "action": "undock"},
        {"name": "설비 종료", "expect": [], "expect_off": ["MAT"], "output": ["VALID", "COMPT"], "timeout_s": 10},
        {"name": "로봇 종료", "expect": [], "expect_off": ["MAT"], "output": [], "timeout_s": 10}
      ]
    }
  ]
}$j$
 WHERE is_system AND name = '프로브 표준 양방향 RF' AND version = 1;

UPDATE protocols
   SET version = 2, updated_at = now(),
       body = (SELECT body FROM protocols WHERE is_system AND name = '프로브 표준 이재 RF')
 WHERE is_system AND name = '프로브 표준 이재 IR' AND version = 1;
UPDATE protocols
   SET version = 2, updated_at = now(),
       body = (SELECT body FROM protocols WHERE is_system AND name = '프로브 표준 적재 RF')
 WHERE is_system AND name = '프로브 표준 적재 IR' AND version = 1;
UPDATE protocols
   SET version = 2, updated_at = now(),
       body = (SELECT body FROM protocols WHERE is_system AND name = '프로브 표준 양방향 RF')
 WHERE is_system AND name = '프로브 표준 양방향 IR' AND version = 1;

-- Version 2 snapshot of the six heads.
INSERT INTO protocol_versions (protocol_id, version, name, medium, active_low, body)
SELECT id, version, name, medium, active_low, body
FROM protocols WHERE is_system AND version = 2;
