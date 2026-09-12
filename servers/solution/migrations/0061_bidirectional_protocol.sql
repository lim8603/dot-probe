-- 0061 — 양방향 규약 (ADR-063 Amendment 1 결정 12·13, #197 Master 지시)
--
-- A port's direction has been one of three (inbound, outbound, both) since
-- ADR-060, but a protocol's has been one of two — so a two-way port had no
-- protocol to point at. `both` closes that, and `bidirectional` joins the
-- template list beside `transfer` and `load`.
--
-- How a two-way exchange is written down (Master #197): the robot speaks
-- first, so the opening is shared; the equipment's answer is the fork. The
-- body therefore keeps `stages` for that shared opening and adds `branches`,
-- each carrying `when` (the equipment→robot signals that pick it) and its own
-- stages. The branch stages are the existing one-way sequences copied in, not
-- referenced: a manifest pin is one protocol (ADR-063 결정 6).

ALTER TABLE protocols DROP CONSTRAINT IF EXISTS protocols_template_check;
ALTER TABLE protocols
    ADD CONSTRAINT protocols_template_check
    CHECK (template IN ('transfer', 'load', 'bidirectional', 'door', 'charger', 'custom'));

ALTER TABLE protocols DROP CONSTRAINT IF EXISTS protocols_direction_check;
ALTER TABLE protocols
    ADD CONSTRAINT protocols_direction_check
    CHECK (direction IN ('equipment_to_robot', 'robot_to_equipment', 'both'));

-- ── 프로브 표준 양방향 RF ──────────────────────────────────────────────
--
-- Signal map is the one 이재 · 적재 share — both already carry L_REQ and
-- U_REQ, which is precisely why the fork can be read off the answer.
-- Stage 2 is where the robot raises VALID; the equipment then raises L_REQ
-- (it wants to be loaded → 적재) or U_REQ with MAT (it has material to hand
-- over → 이재). Each branch is that protocol's stages 3..11 verbatim.

INSERT INTO protocols (name, is_system, medium, template, direction, body) VALUES
('프로브 표준 양방향 RF', true, 'RF', 'bidirectional', 'both', $j${
  "signals": {
    "robot_to_equipment": [
      {"bit": 0, "name": "PORT",   "behavior": "DONT_CARE"},
      {"bit": 1, "name": "VALID",  "behavior": "LEVEL_HOLD"},
      {"bit": 2, "name": "TR_REQ", "behavior": "LEVEL_HOLD"},
      {"bit": 3, "name": "SEND",   "behavior": "LEVEL_HOLD"},
      {"bit": 4, "name": "RCV",    "behavior": "LEVEL_HOLD"},
      {"bit": 5, "name": "COMPT",  "behavior": "LEVEL_HOLD"},
      {"bit": 6, "name": "PAUSE",  "behavior": "FAULT"},
      {"bit": 7, "name": "ERROR",  "behavior": "FAULT"}
    ],
    "equipment_to_robot": [
      {"bit": 0, "name": "L_REQ", "behavior": "REQ"},
      {"bit": 1, "name": "U_REQ", "behavior": "REQ"},
      {"bit": 2, "name": "SEND",  "behavior": "LEVEL_HOLD"},
      {"bit": 3, "name": "RCV",   "behavior": "LEVEL_HOLD"},
      {"bit": 4, "name": "MAT",   "behavior": "STATE_MIRROR"},
      {"bit": 5, "name": "PAUSE", "behavior": "FAULT"},
      {"bit": 6, "name": "ERROR", "behavior": "FAULT"}
    ]
  },
  "stages": [
    {"name": "초기화",    "expect": [], "output": [],        "timeout_s": 10},
    {"name": "로봇 준비", "expect": [], "output": ["VALID"], "timeout_s": 60}
  ],
  "branches": [
    {
      "key": "load", "name": "적재", "when": ["L_REQ"],
      "stages": [
        {"name": "설비 준비",      "expect": ["L_REQ"],        "output": ["VALID"],                   "timeout_s": 180},
        {"name": "로봇 도킹",      "expect": ["L_REQ"],        "output": ["VALID", "TR_REQ"],         "timeout_s": 300},
        {"name": "설비 받기 준비", "expect": ["L_REQ", "RCV"], "output": ["VALID", "TR_REQ"],         "timeout_s": 60},
        {"name": "로봇 놓기",      "expect": ["L_REQ", "RCV"], "output": ["VALID", "TR_REQ", "SEND"], "timeout_s": 60},
        {"name": "설비 받기 완료", "expect": ["L_REQ", "MAT"], "output": ["VALID", "TR_REQ", "SEND"], "timeout_s": 300},
        {"name": "로봇 놓기 완료", "expect": ["L_REQ", "MAT"], "output": ["VALID"],                   "timeout_s": 60},
        {"name": "로봇 언도킹",    "expect": ["L_REQ", "MAT"], "output": ["VALID", "COMPT"],          "timeout_s": 300},
        {"name": "설비 종료",      "expect": ["MAT"],          "output": ["VALID", "COMPT"],          "timeout_s": 10},
        {"name": "로봇 종료",      "expect": [],               "output": [],                          "timeout_s": 10}
      ]
    },
    {
      "key": "transfer", "name": "이재", "when": ["U_REQ"],
      "stages": [
        {"name": "설비 준비",        "expect": ["U_REQ", "MAT"],         "output": ["VALID"],                 "timeout_s": 180},
        {"name": "로봇 도킹",        "expect": ["U_REQ", "MAT"],         "output": ["VALID", "TR_REQ"],       "timeout_s": 300},
        {"name": "로봇 받기 준비",   "expect": ["U_REQ", "MAT"],         "output": ["VALID", "TR_REQ", "RCV"], "timeout_s": 60},
        {"name": "설비 보내기",      "expect": ["U_REQ", "MAT", "SEND"], "output": ["VALID", "TR_REQ", "RCV"], "timeout_s": 60},
        {"name": "설비 보내기 완료", "expect": ["U_REQ"],                "output": ["VALID", "TR_REQ", "RCV"], "timeout_s": 300},
        {"name": "로봇 받기 완료",   "expect": ["U_REQ"],                "output": ["VALID"],                 "timeout_s": 60},
        {"name": "로봇 언도킹",      "expect": ["U_REQ"],                "output": ["VALID", "COMPT"],        "timeout_s": 300},
        {"name": "설비 종료",        "expect": [],                       "output": ["VALID", "COMPT"],        "timeout_s": 10},
        {"name": "로봇 종료",        "expect": [],                       "output": [],                        "timeout_s": 10}
      ]
    }
  ]
}$j$);

-- The IR twin shares the RF body verbatim, as the one-way pairs do (0042).
INSERT INTO protocols (name, is_system, medium, template, direction, body)
SELECT '프로브 표준 양방향 IR', true, 'IR', template, direction, body
FROM protocols WHERE name = '프로브 표준 양방향 RF';

-- Version 1 snapshot, the same as every other seeded row carries.
INSERT INTO protocol_versions (protocol_id, version, name, medium, active_low, body)
SELECT id, version, name, medium, active_low, body
FROM protocols WHERE name IN ('프로브 표준 양방향 RF', '프로브 표준 양방향 IR');
