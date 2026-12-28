-- The standard door, version 2 (ADR-102): what a robot needs to run it on its
-- route. Stage 4 drives through (`pass`): the stages before it run in front of
-- the door, the ones after it past the door. The door's open and closed
-- signals carry their roles, each side has an error line, and READY stays
-- expected while the door is in use. The door takes its medium in its name, as
-- the other standard protocols with an IR and an RF twin do, and the RF twin
-- starts at its first version with this body.

UPDATE public.protocols
   SET name = '프로브 표준 도어 IR', version = 2, updated_at = now(), body = $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 개시",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "개방 요청",
      "expect": [
        "READY"
      ],
      "output": [
        "VALID",
        "OPEN_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "개방 확인",
      "expect": [
        "READY",
        "OPENED"
      ],
      "output": [
        "VALID",
        "OPEN_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "통과",
      "expect": [
        "READY",
        "OPENED"
      ],
      "output": [
        "VALID",
        "HOLD"
      ],
      "timeout_s": 300,
      "action": "pass"
    },
    {
      "name": "폐쇄 요청",
      "expect": [
        "READY",
        "OPENED"
      ],
      "output": [
        "VALID",
        "CLOSE_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "폐쇄 확인",
      "expect": [
        "READY",
        "CLOSED"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 30
    },
    {
      "name": "종료",
      "expect": [],
      "output": [],
      "timeout_s": 10
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "READY",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 1,
        "name": "OPENED",
        "behavior": "STATE_MIRROR",
        "role": "door_open"
      },
      {
        "bit": 2,
        "name": "CLOSED",
        "behavior": "STATE_MIRROR",
        "role": "door_closed"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "behavior": "FAULT",
        "role": "error"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 1,
        "name": "OPEN_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "HOLD",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "CLOSE_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "behavior": "FAULT",
        "role": "error"
      }
    ]
  }
}$j$
 WHERE name = '프로브 표준 도어' AND is_system;

INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = '프로브 표준 도어 IR'), 2, '프로브 표준 도어 IR', 'IR', false, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 개시",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "개방 요청",
      "expect": [
        "READY"
      ],
      "output": [
        "VALID",
        "OPEN_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "개방 확인",
      "expect": [
        "READY",
        "OPENED"
      ],
      "output": [
        "VALID",
        "OPEN_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "통과",
      "expect": [
        "READY",
        "OPENED"
      ],
      "output": [
        "VALID",
        "HOLD"
      ],
      "timeout_s": 300,
      "action": "pass"
    },
    {
      "name": "폐쇄 요청",
      "expect": [
        "READY",
        "OPENED"
      ],
      "output": [
        "VALID",
        "CLOSE_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "폐쇄 확인",
      "expect": [
        "READY",
        "CLOSED"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 30
    },
    {
      "name": "종료",
      "expect": [],
      "output": [],
      "timeout_s": 10
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "READY",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 1,
        "name": "OPENED",
        "behavior": "STATE_MIRROR",
        "role": "door_open"
      },
      {
        "bit": 2,
        "name": "CLOSED",
        "behavior": "STATE_MIRROR",
        "role": "door_closed"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "behavior": "FAULT",
        "role": "error"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 1,
        "name": "OPEN_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "HOLD",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "CLOSE_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "behavior": "FAULT",
        "role": "error"
      }
    ]
  }
}$j$, NULL, NULL);

INSERT INTO public.protocols (name, organization_id, is_system, medium, template, direction, active_low, version, body) VALUES
  ('프로브 표준 도어 RF', NULL, true, 'RF', 'door', NULL, false, 1, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 개시",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "개방 요청",
      "expect": [
        "READY"
      ],
      "output": [
        "VALID",
        "OPEN_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "개방 확인",
      "expect": [
        "READY",
        "OPENED"
      ],
      "output": [
        "VALID",
        "OPEN_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "통과",
      "expect": [
        "READY",
        "OPENED"
      ],
      "output": [
        "VALID",
        "HOLD"
      ],
      "timeout_s": 300,
      "action": "pass"
    },
    {
      "name": "폐쇄 요청",
      "expect": [
        "READY",
        "OPENED"
      ],
      "output": [
        "VALID",
        "CLOSE_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "폐쇄 확인",
      "expect": [
        "READY",
        "CLOSED"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 30
    },
    {
      "name": "종료",
      "expect": [],
      "output": [],
      "timeout_s": 10
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "READY",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 1,
        "name": "OPENED",
        "behavior": "STATE_MIRROR",
        "role": "door_open"
      },
      {
        "bit": 2,
        "name": "CLOSED",
        "behavior": "STATE_MIRROR",
        "role": "door_closed"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "behavior": "FAULT",
        "role": "error"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 1,
        "name": "OPEN_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "HOLD",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "CLOSE_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "behavior": "FAULT",
        "role": "error"
      }
    ]
  }
}$j$);

INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = '프로브 표준 도어 RF'), 1, '프로브 표준 도어 RF', 'RF', false, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 개시",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "개방 요청",
      "expect": [
        "READY"
      ],
      "output": [
        "VALID",
        "OPEN_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "개방 확인",
      "expect": [
        "READY",
        "OPENED"
      ],
      "output": [
        "VALID",
        "OPEN_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "통과",
      "expect": [
        "READY",
        "OPENED"
      ],
      "output": [
        "VALID",
        "HOLD"
      ],
      "timeout_s": 300,
      "action": "pass"
    },
    {
      "name": "폐쇄 요청",
      "expect": [
        "READY",
        "OPENED"
      ],
      "output": [
        "VALID",
        "CLOSE_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "폐쇄 확인",
      "expect": [
        "READY",
        "CLOSED"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 30
    },
    {
      "name": "종료",
      "expect": [],
      "output": [],
      "timeout_s": 10
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "READY",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 1,
        "name": "OPENED",
        "behavior": "STATE_MIRROR",
        "role": "door_open"
      },
      {
        "bit": 2,
        "name": "CLOSED",
        "behavior": "STATE_MIRROR",
        "role": "door_closed"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "behavior": "FAULT",
        "role": "error"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 1,
        "name": "OPEN_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "HOLD",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "CLOSE_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "behavior": "FAULT",
        "role": "error"
      }
    ]
  }
}$j$, NULL, NULL);
