-- 0042 — protocols: direct-communication profiles as organization-owned
-- master data (ADR-063, TASK-174 slice 1).
--
-- A protocol ("규약") is the equipment↔robot handshake contract: a signal map
-- per direction, a stage sequence and per-stage timeouts (ADR-061 body). It is
-- owned by a customer organization — the unit at which protocols actually
-- differ in the field — and referenced by solutions; the system ships
-- **standard templates** as immutable seed rows (`is_system`, no owner,
-- clone-only), the same idiom as the generic equipment types of 0039.
--
-- Immutability across promotion is a manifest pin `{protocol_id, version}`
-- (SW-pin idiom): editing a protocol whose head version a non-draft solution
-- pins creates a new version, and `protocol_versions` keeps every version's
-- body so an old pin still resolves. The world pack never copies the body.
--
-- Body shape (JSONB, validated by the handler):
--   { "signals": { "robot_to_equipment": [{bit, name, behavior}],
--                  "equipment_to_robot": [{bit, name, behavior}] },
--     "stages":  [{ "name", "expect": [equipment→robot signal names],
--                   "output": [robot→equipment signal names], "timeout_s" }] }
-- Stages name signals rather than carrying bit masks: the map holds the bit,
-- so the mask is derived, and a stage naming an unknown signal is a 422
-- instead of a silently wrong mask.

CREATE TABLE protocols (
    id              UUID         PRIMARY KEY DEFAULT gen_random_uuid(),
    name            VARCHAR(200) NOT NULL,
    -- Owner organization (ADR-030). NULL only for system templates — there is
    -- no global user-authored protocol (ADR-063 결과).
    organization_id UUID         REFERENCES organizations(id) ON DELETE RESTRICT,
    is_system       BOOLEAN      NOT NULL DEFAULT false,
    -- Medium is a property of the protocol (ADR-063 결정 4); a mixed site
    -- keeps two protocols.
    medium          VARCHAR(2)   NOT NULL CHECK (medium IN ('IR', 'RF')),
    -- Which standard template this started from; `custom` = authored from the
    -- skeleton. Informational — the body is the contract.
    template        VARCHAR(20)  NOT NULL
                    CHECK (template IN ('transfer', 'load', 'door', 'charger', 'custom')),
    -- Material flow for transfer/load; NULL for door/charger/custom.
    direction       VARCHAR(20)
                    CHECK (direction IN ('equipment_to_robot', 'robot_to_equipment')),
    -- default is `false` (= Active High).
    active_low      BOOLEAN      NOT NULL DEFAULT false,
    -- Head version. Bumped (never rewritten) when a non-draft solution pins
    -- the current head — see `protocol_versions`.
    version         INT          NOT NULL DEFAULT 1 CHECK (version >= 1),
    body            JSONB        NOT NULL
                    DEFAULT '{"signals":{"robot_to_equipment":[],"equipment_to_robot":[]},"stages":[]}',
    created_at      TIMESTAMPTZ  NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ  NOT NULL DEFAULT now(),
    CONSTRAINT protocols_owner_or_system CHECK (is_system OR organization_id IS NOT NULL),
    -- One name per owner; system templates share the NULL owner and must not
    -- collide with each other either (NULLS NOT DISTINCT — PostgreSQL 15+).
    CONSTRAINT protocols_name_per_owner UNIQUE NULLS NOT DISTINCT (organization_id, name)
);
CREATE INDEX idx_protocols_organization ON protocols (organization_id);
CREATE INDEX idx_protocols_medium       ON protocols (medium);

-- Every version's body, including the head (kept in step by the handler), so
-- a manifest pin `{protocol_id, version}` resolves after the head moved on.
CREATE TABLE protocol_versions (
    protocol_id UUID        NOT NULL REFERENCES protocols(id) ON DELETE CASCADE,
    version     INT         NOT NULL CHECK (version >= 1),
    name        VARCHAR(200) NOT NULL,
    medium      VARCHAR(2)  NOT NULL,
    active_low  BOOLEAN     NOT NULL,
    body        JSONB       NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (protocol_id, version)
);

-- Manifest pins, filled at promotion (slice 4) from the overlay's
-- `Equipment.direct_comm` references: `[{ "protocol_id": "<uuid>", "version": n }]`.
-- Present from this migration so the version rule and the reference count
-- have their source from day one.
ALTER TABLE solutions ADD COLUMN protocol_pins JSONB NOT NULL DEFAULT '[]';
CREATE INDEX idx_solutions_protocol_pins ON solutions USING GIN (protocol_pins);

-- Read model: the master list shows how many solutions pin each protocol.
CREATE VIEW protocol_rows AS
SELECT p.id,
       p.name,
       p.organization_id,
       p.is_system,
       p.medium,
       p.template,
       p.direction,
       p.active_low,
       p.version,
       p.body,
       (SELECT count(*) FROM solutions s
         WHERE s.protocol_pins @> jsonb_build_array(jsonb_build_object('protocol_id', p.id::text)))
           AS referenced_by_count,
       p.created_at,
       p.updated_at
FROM protocols p;

-- ── Standard templates (ADR-063 결정 1 · design_decisions_direct_comm_profile.md
--    §프로브 표준 이재 · 적재) ──────────────────────────────────────────────
--
-- 이재 (equipment → robot, the equipment raises U_REQ) and 적재 (robot →
-- completion-order gap closed: the equipment that owns the material sensor
-- declares completion first (stage 6), the robot lowers its signal after
-- (stage 7). Each ships in both media. Door and charger are **drafts** —
-- E84-shaped guesses to be confirmed on site (carried in project_state).

INSERT INTO protocols (name, is_system, medium, template, direction, body) VALUES
('프로브 표준 이재 RF', true, 'RF', 'transfer', 'equipment_to_robot', $j${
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
    {"name": "초기화",           "expect": [],                       "output": [],                        "timeout_s": 10},
    {"name": "로봇 준비",        "expect": [],                       "output": ["VALID"],                 "timeout_s": 60},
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
}$j$),
('프로브 표준 적재 RF', true, 'RF', 'load', 'robot_to_equipment', $j${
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
    {"name": "초기화",         "expect": [],                "output": [],                          "timeout_s": 10},
    {"name": "로봇 준비",      "expect": [],                "output": ["VALID"],                   "timeout_s": 60},
    {"name": "설비 준비",      "expect": ["L_REQ"],         "output": ["VALID"],                   "timeout_s": 180},
    {"name": "로봇 도킹",      "expect": ["L_REQ"],         "output": ["VALID", "TR_REQ"],         "timeout_s": 300},
    {"name": "설비 받기 준비", "expect": ["L_REQ", "RCV"],  "output": ["VALID", "TR_REQ"],         "timeout_s": 60},
    {"name": "로봇 놓기",      "expect": ["L_REQ", "RCV"],  "output": ["VALID", "TR_REQ", "SEND"], "timeout_s": 60},
    {"name": "설비 받기 완료", "expect": ["L_REQ", "MAT"],  "output": ["VALID", "TR_REQ", "SEND"], "timeout_s": 300},
    {"name": "로봇 놓기 완료", "expect": ["L_REQ", "MAT"],  "output": ["VALID"],                   "timeout_s": 60},
    {"name": "로봇 언도킹",    "expect": ["L_REQ", "MAT"],  "output": ["VALID", "COMPT"],          "timeout_s": 300},
    {"name": "설비 종료",      "expect": ["MAT"],           "output": ["VALID", "COMPT"],          "timeout_s": 10},
    {"name": "로봇 종료",      "expect": [],                "output": [],                          "timeout_s": 10}
  ]
}$j$),
('프로브 표준 도어', true, 'IR', 'door', NULL, $j${
  "signals": {
    "robot_to_equipment": [
      {"bit": 0, "name": "VALID",     "behavior": "LEVEL_HOLD"},
      {"bit": 1, "name": "OPEN_REQ",  "behavior": "LEVEL_HOLD"},
      {"bit": 2, "name": "HOLD",      "behavior": "LEVEL_HOLD"},
      {"bit": 3, "name": "CLOSE_REQ", "behavior": "LEVEL_HOLD"}
    ],
    "equipment_to_robot": [
      {"bit": 0, "name": "READY",  "behavior": "LEVEL_HOLD"},
      {"bit": 1, "name": "OPENED", "behavior": "STATE_MIRROR"},
      {"bit": 2, "name": "CLOSED", "behavior": "STATE_MIRROR"}
    ]
  },
  "stages": [
    {"name": "초기화",    "expect": [],         "output": [],                     "timeout_s": 10},
    {"name": "로봇 개시", "expect": [],         "output": ["VALID"],              "timeout_s": 60},
    {"name": "개방 요청", "expect": ["READY"],  "output": ["VALID", "OPEN_REQ"],  "timeout_s": 30},
    {"name": "개방 확인", "expect": ["OPENED"], "output": ["VALID", "OPEN_REQ"],  "timeout_s": 30},
    {"name": "통과",      "expect": ["OPENED"], "output": ["VALID", "HOLD"],      "timeout_s": 300},
    {"name": "폐쇄 요청", "expect": ["OPENED"], "output": ["VALID", "CLOSE_REQ"], "timeout_s": 30},
    {"name": "폐쇄 확인", "expect": ["CLOSED"], "output": ["VALID"],              "timeout_s": 30},
    {"name": "종료",      "expect": [],         "output": [],                     "timeout_s": 10}
  ]
}$j$),
('프로브 표준 충전기', true, 'IR', 'charger', NULL, $j${
  "signals": {
    "robot_to_equipment": [
      {"bit": 0, "name": "VALID",   "behavior": "LEVEL_HOLD"},
      {"bit": 1, "name": "DOCKED",  "behavior": "STATE_MIRROR"},
      {"bit": 2, "name": "CHG_REQ", "behavior": "LEVEL_HOLD"},
      {"bit": 3, "name": "COMPT",   "behavior": "LEVEL_HOLD"}
    ],
    "equipment_to_robot": [
      {"bit": 0, "name": "READY",    "behavior": "LEVEL_HOLD"},
      {"bit": 1, "name": "CHARGING", "behavior": "STATE_MIRROR"},
      {"bit": 2, "name": "CHG_DONE", "behavior": "LEVEL_HOLD"},
      {"bit": 3, "name": "HO_AVBL",  "behavior": "LEVEL_HOLD"}
    ]
  },
  "stages": [
    {"name": "초기화",      "expect": [],           "output": [],                    "timeout_s": 10},
    {"name": "도킹·개시",   "expect": [],           "output": ["VALID", "DOCKED"],   "timeout_s": 60},
    {"name": "충전 요청",   "expect": ["READY"],    "output": ["VALID", "CHG_REQ"],  "timeout_s": 30},
    {"name": "충전 중",     "expect": ["CHARGING"], "output": ["VALID", "CHG_REQ"],  "timeout_s": 3600},
    {"name": "충전 완료",   "expect": ["CHG_DONE"], "output": ["VALID", "CHG_REQ"],  "timeout_s": 60},
    {"name": "분리",        "expect": ["HO_AVBL"],  "output": ["VALID", "COMPT"],    "timeout_s": 30},
    {"name": "종료",        "expect": [],           "output": [],                    "timeout_s": 10}
  ]
}$j$);

-- The IR twins share the RF bodies verbatim — medium is the only difference.
INSERT INTO protocols (name, is_system, medium, template, direction, body)
SELECT '프로브 표준 이재 IR', true, 'IR', template, direction, body
FROM protocols WHERE name = '프로브 표준 이재 RF';
INSERT INTO protocols (name, is_system, medium, template, direction, body)
SELECT '프로브 표준 적재 IR', true, 'IR', template, direction, body
FROM protocols WHERE name = '프로브 표준 적재 RF';

-- Version 1 snapshot of every seed row.
INSERT INTO protocol_versions (protocol_id, version, name, medium, active_low, body)
SELECT id, version, name, medium, active_low, body FROM protocols WHERE is_system;
