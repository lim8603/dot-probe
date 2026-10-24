-- The system rows by their English names, as seeded labels are kept (ADR-076
-- D4): the console shows each in the viewer's language by that name, and the
-- stored name where it has none. A standard protocol's stage and branch names
-- change with it, so each protocol moves to its next version; the versions
-- before keep the names they were saved with.

UPDATE public.protocols
   SET name = 'Probe standard door IR', version = 3, updated_at = now(), body = $j${
  "stages": [
    {
      "name": "Init",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "Robot start",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "Open request",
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
      "name": "Open confirmed",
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
      "name": "Pass",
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
      "name": "Close request",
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
      "name": "Close confirmed",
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
      "name": "End",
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
 WHERE name = '프로브 표준 도어 IR' AND is_system;

INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = 'Probe standard door IR'), 3, 'Probe standard door IR', 'IR', false, $j${
  "stages": [
    {
      "name": "Init",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "Robot start",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "Open request",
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
      "name": "Open confirmed",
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
      "name": "Pass",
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
      "name": "Close request",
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
      "name": "Close confirmed",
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
      "name": "End",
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

UPDATE public.protocols
   SET name = 'Probe standard door RF', version = 2, updated_at = now(), body = $j${
  "stages": [
    {
      "name": "Init",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "Robot start",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "Open request",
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
      "name": "Open confirmed",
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
      "name": "Pass",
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
      "name": "Close request",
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
      "name": "Close confirmed",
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
      "name": "End",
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
 WHERE name = '프로브 표준 도어 RF' AND is_system;

INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = 'Probe standard door RF'), 2, 'Probe standard door RF', 'RF', false, $j${
  "stages": [
    {
      "name": "Init",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "Robot start",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "Open request",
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
      "name": "Open confirmed",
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
      "name": "Pass",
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
      "name": "Close request",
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
      "name": "Close confirmed",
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
      "name": "End",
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

UPDATE public.protocols
   SET name = 'Probe standard charger', version = 4, updated_at = now(), body = $j${
  "stages": [
    {
      "name": "Init",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "Dock and start",
      "action": "dock",
      "expect": [],
      "output": [
        "VALID",
        "DOCKED"
      ],
      "timeout_s": 60
    },
    {
      "name": "Charge request",
      "action": "charge_connect",
      "expect": [
        "READY"
      ],
      "output": [
        "VALID",
        "CHG_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "Charging",
      "expect": [
        "CHARGING"
      ],
      "output": [
        "VALID",
        "CHG_REQ"
      ],
      "timeout_s": 3600
    },
    {
      "name": "Charge done",
      "action": "charge_disconnect",
      "expect": [
        "CHG_DONE"
      ],
      "output": [
        "VALID",
        "CHG_REQ"
      ],
      "timeout_s": 60
    },
    {
      "name": "Disconnect",
      "expect": [
        "HO_AVBL"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 30
    },
    {
      "name": "End",
      "action": "undock",
      "expect": [],
      "output": [],
      "timeout_s": 60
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
        "name": "CHARGING",
        "role": "charging",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 2,
        "name": "CHG_DONE",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "HO_AVBL",
        "behavior": "LEVEL_HOLD"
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
        "name": "DOCKED",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 2,
        "name": "CHG_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      }
    ]
  }
}$j$
 WHERE name = '프로브 표준 충전기' AND is_system;

INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = 'Probe standard charger'), 4, 'Probe standard charger', 'IR', false, $j${
  "stages": [
    {
      "name": "Init",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "Dock and start",
      "action": "dock",
      "expect": [],
      "output": [
        "VALID",
        "DOCKED"
      ],
      "timeout_s": 60
    },
    {
      "name": "Charge request",
      "action": "charge_connect",
      "expect": [
        "READY"
      ],
      "output": [
        "VALID",
        "CHG_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "Charging",
      "expect": [
        "CHARGING"
      ],
      "output": [
        "VALID",
        "CHG_REQ"
      ],
      "timeout_s": 3600
    },
    {
      "name": "Charge done",
      "action": "charge_disconnect",
      "expect": [
        "CHG_DONE"
      ],
      "output": [
        "VALID",
        "CHG_REQ"
      ],
      "timeout_s": 60
    },
    {
      "name": "Disconnect",
      "expect": [
        "HO_AVBL"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 30
    },
    {
      "name": "End",
      "action": "undock",
      "expect": [],
      "output": [],
      "timeout_s": 60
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
        "name": "CHARGING",
        "role": "charging",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 2,
        "name": "CHG_DONE",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "HO_AVBL",
        "behavior": "LEVEL_HOLD"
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
        "name": "DOCKED",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 2,
        "name": "CHG_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      }
    ]
  }
}$j$, NULL, NULL);

UPDATE public.protocols
   SET name = 'Probe standard signal-less transfer', version = 2, updated_at = now(), body = $j${
  "stages": [
    {
      "name": "Robot dock",
      "action": "dock",
      "expect": [],
      "output": [],
      "timeout_s": 300
    },
    {
      "name": "Robot transfer",
      "action": "transfer",
      "expect": [],
      "output": [],
      "timeout_s": 60
    },
    {
      "name": "Robot transfer done",
      "action": "transfer_done",
      "expect": [],
      "output": [],
      "timeout_s": 60
    },
    {
      "name": "Robot undock",
      "action": "undock",
      "expect": [],
      "output": [],
      "timeout_s": 300
    }
  ],
  "signals": {
    "equipment_to_robot": [],
    "robot_to_equipment": []
  }
}$j$
 WHERE name = '프로브 표준 신호 없는 이재' AND is_system;

INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = 'Probe standard signal-less transfer'), 2, 'Probe standard signal-less transfer', 'NONE', false, $j${
  "stages": [
    {
      "name": "Robot dock",
      "action": "dock",
      "expect": [],
      "output": [],
      "timeout_s": 300
    },
    {
      "name": "Robot transfer",
      "action": "transfer",
      "expect": [],
      "output": [],
      "timeout_s": 60
    },
    {
      "name": "Robot transfer done",
      "action": "transfer_done",
      "expect": [],
      "output": [],
      "timeout_s": 60
    },
    {
      "name": "Robot undock",
      "action": "undock",
      "expect": [],
      "output": [],
      "timeout_s": 300
    }
  ],
  "signals": {
    "equipment_to_robot": [],
    "robot_to_equipment": []
  }
}$j$, NULL, NULL);

UPDATE public.protocols
   SET name = 'Probe standard bidirectional IR', version = 3, updated_at = now(), body = $j${
  "stages": [
    {
      "name": "Init",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "Robot ready",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  },
  "branches": [
    {
      "key": "load",
      "name": "Load",
      "when": [
        "L_REQ"
      ],
      "stages": [
        {
          "name": "Equipment ready",
          "expect": [
            "L_REQ"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 180,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Robot dock",
          "action": "dock",
          "expect": [
            "L_REQ"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Equipment ready to receive",
          "expect": [
            "L_REQ",
            "RCV"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Robot drop",
          "action": "transfer",
          "expect": [
            "L_REQ",
            "RCV"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "SEND"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Equipment receive done",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "SEND"
          ],
          "timeout_s": 300
        },
        {
          "name": "Robot drop done",
          "action": "transfer_done",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 60
        },
        {
          "name": "Robot undock",
          "action": "undock",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 300
        },
        {
          "name": "Equipment end",
          "expect": [
            "MAT"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 10
        },
        {
          "name": "Robot end",
          "expect": [],
          "output": [],
          "timeout_s": 10
        }
      ]
    },
    {
      "key": "transfer",
      "name": "Transfer",
      "when": [
        "U_REQ"
      ],
      "stages": [
        {
          "name": "Equipment ready",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 180
        },
        {
          "name": "Robot dock",
          "action": "dock",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 300
        },
        {
          "name": "Robot ready to receive",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 60
        },
        {
          "name": "Equipment send",
          "action": "transfer",
          "expect": [
            "U_REQ",
            "MAT",
            "SEND"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 60
        },
        {
          "name": "Equipment send done",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Robot receive done",
          "action": "transfer_done",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Robot undock",
          "action": "undock",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Equipment end",
          "expect": [],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 10,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Robot end",
          "expect": [],
          "output": [],
          "timeout_s": 10,
          "expect_off": [
            "MAT"
          ]
        }
      ]
    }
  ]
}$j$
 WHERE name = '프로브 표준 양방향 IR' AND is_system;

INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = 'Probe standard bidirectional IR'), 3, 'Probe standard bidirectional IR', 'IR', false, $j${
  "stages": [
    {
      "name": "Init",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "Robot ready",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  },
  "branches": [
    {
      "key": "load",
      "name": "Load",
      "when": [
        "L_REQ"
      ],
      "stages": [
        {
          "name": "Equipment ready",
          "expect": [
            "L_REQ"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 180,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Robot dock",
          "action": "dock",
          "expect": [
            "L_REQ"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Equipment ready to receive",
          "expect": [
            "L_REQ",
            "RCV"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Robot drop",
          "action": "transfer",
          "expect": [
            "L_REQ",
            "RCV"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "SEND"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Equipment receive done",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "SEND"
          ],
          "timeout_s": 300
        },
        {
          "name": "Robot drop done",
          "action": "transfer_done",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 60
        },
        {
          "name": "Robot undock",
          "action": "undock",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 300
        },
        {
          "name": "Equipment end",
          "expect": [
            "MAT"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 10
        },
        {
          "name": "Robot end",
          "expect": [],
          "output": [],
          "timeout_s": 10
        }
      ]
    },
    {
      "key": "transfer",
      "name": "Transfer",
      "when": [
        "U_REQ"
      ],
      "stages": [
        {
          "name": "Equipment ready",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 180
        },
        {
          "name": "Robot dock",
          "action": "dock",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 300
        },
        {
          "name": "Robot ready to receive",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 60
        },
        {
          "name": "Equipment send",
          "action": "transfer",
          "expect": [
            "U_REQ",
            "MAT",
            "SEND"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 60
        },
        {
          "name": "Equipment send done",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Robot receive done",
          "action": "transfer_done",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Robot undock",
          "action": "undock",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Equipment end",
          "expect": [],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 10,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Robot end",
          "expect": [],
          "output": [],
          "timeout_s": 10,
          "expect_off": [
            "MAT"
          ]
        }
      ]
    }
  ]
}$j$, NULL, NULL);

UPDATE public.protocols
   SET name = 'Probe standard bidirectional RF', version = 3, updated_at = now(), body = $j${
  "stages": [
    {
      "name": "Init",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "Robot ready",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  },
  "branches": [
    {
      "key": "load",
      "name": "Load",
      "when": [
        "L_REQ"
      ],
      "stages": [
        {
          "name": "Equipment ready",
          "expect": [
            "L_REQ"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 180,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Robot dock",
          "action": "dock",
          "expect": [
            "L_REQ"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Equipment ready to receive",
          "expect": [
            "L_REQ",
            "RCV"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Robot drop",
          "action": "transfer",
          "expect": [
            "L_REQ",
            "RCV"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "SEND"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Equipment receive done",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "SEND"
          ],
          "timeout_s": 300
        },
        {
          "name": "Robot drop done",
          "action": "transfer_done",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 60
        },
        {
          "name": "Robot undock",
          "action": "undock",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 300
        },
        {
          "name": "Equipment end",
          "expect": [
            "MAT"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 10
        },
        {
          "name": "Robot end",
          "expect": [],
          "output": [],
          "timeout_s": 10
        }
      ]
    },
    {
      "key": "transfer",
      "name": "Transfer",
      "when": [
        "U_REQ"
      ],
      "stages": [
        {
          "name": "Equipment ready",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 180
        },
        {
          "name": "Robot dock",
          "action": "dock",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 300
        },
        {
          "name": "Robot ready to receive",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 60
        },
        {
          "name": "Equipment send",
          "action": "transfer",
          "expect": [
            "U_REQ",
            "MAT",
            "SEND"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 60
        },
        {
          "name": "Equipment send done",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Robot receive done",
          "action": "transfer_done",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Robot undock",
          "action": "undock",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Equipment end",
          "expect": [],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 10,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Robot end",
          "expect": [],
          "output": [],
          "timeout_s": 10,
          "expect_off": [
            "MAT"
          ]
        }
      ]
    }
  ]
}$j$
 WHERE name = '프로브 표준 양방향 RF' AND is_system;

INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = 'Probe standard bidirectional RF'), 3, 'Probe standard bidirectional RF', 'RF', false, $j${
  "stages": [
    {
      "name": "Init",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "Robot ready",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  },
  "branches": [
    {
      "key": "load",
      "name": "Load",
      "when": [
        "L_REQ"
      ],
      "stages": [
        {
          "name": "Equipment ready",
          "expect": [
            "L_REQ"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 180,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Robot dock",
          "action": "dock",
          "expect": [
            "L_REQ"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Equipment ready to receive",
          "expect": [
            "L_REQ",
            "RCV"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Robot drop",
          "action": "transfer",
          "expect": [
            "L_REQ",
            "RCV"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "SEND"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Equipment receive done",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "SEND"
          ],
          "timeout_s": 300
        },
        {
          "name": "Robot drop done",
          "action": "transfer_done",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 60
        },
        {
          "name": "Robot undock",
          "action": "undock",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 300
        },
        {
          "name": "Equipment end",
          "expect": [
            "MAT"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 10
        },
        {
          "name": "Robot end",
          "expect": [],
          "output": [],
          "timeout_s": 10
        }
      ]
    },
    {
      "key": "transfer",
      "name": "Transfer",
      "when": [
        "U_REQ"
      ],
      "stages": [
        {
          "name": "Equipment ready",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 180
        },
        {
          "name": "Robot dock",
          "action": "dock",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 300
        },
        {
          "name": "Robot ready to receive",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 60
        },
        {
          "name": "Equipment send",
          "action": "transfer",
          "expect": [
            "U_REQ",
            "MAT",
            "SEND"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 60
        },
        {
          "name": "Equipment send done",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Robot receive done",
          "action": "transfer_done",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Robot undock",
          "action": "undock",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Equipment end",
          "expect": [],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 10,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "Robot end",
          "expect": [],
          "output": [],
          "timeout_s": 10,
          "expect_off": [
            "MAT"
          ]
        }
      ]
    }
  ]
}$j$, NULL, NULL);

UPDATE public.protocols
   SET name = 'Probe standard transfer IR', version = 3, updated_at = now(), body = $j${
  "stages": [
    {
      "name": "Init",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "Robot ready",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "Equipment ready",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 180
    },
    {
      "name": "Robot dock",
      "action": "dock",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 300
    },
    {
      "name": "Robot ready to receive",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 60
    },
    {
      "name": "Equipment send",
      "action": "transfer",
      "expect": [
        "U_REQ",
        "MAT",
        "SEND"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 60
    },
    {
      "name": "Equipment send done",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Robot receive done",
      "action": "transfer_done",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Robot undock",
      "action": "undock",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Equipment end",
      "expect": [],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 10,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Robot end",
      "expect": [],
      "output": [],
      "timeout_s": 10,
      "expect_off": [
        "MAT"
      ]
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  }
}$j$
 WHERE name = '프로브 표준 이재 IR' AND is_system;

INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = 'Probe standard transfer IR'), 3, 'Probe standard transfer IR', 'IR', false, $j${
  "stages": [
    {
      "name": "Init",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "Robot ready",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "Equipment ready",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 180
    },
    {
      "name": "Robot dock",
      "action": "dock",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 300
    },
    {
      "name": "Robot ready to receive",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 60
    },
    {
      "name": "Equipment send",
      "action": "transfer",
      "expect": [
        "U_REQ",
        "MAT",
        "SEND"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 60
    },
    {
      "name": "Equipment send done",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Robot receive done",
      "action": "transfer_done",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Robot undock",
      "action": "undock",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Equipment end",
      "expect": [],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 10,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Robot end",
      "expect": [],
      "output": [],
      "timeout_s": 10,
      "expect_off": [
        "MAT"
      ]
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  }
}$j$, NULL, NULL);

UPDATE public.protocols
   SET name = 'Probe standard transfer RF', version = 3, updated_at = now(), body = $j${
  "stages": [
    {
      "name": "Init",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "Robot ready",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "Equipment ready",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 180
    },
    {
      "name": "Robot dock",
      "action": "dock",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 300
    },
    {
      "name": "Robot ready to receive",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 60
    },
    {
      "name": "Equipment send",
      "action": "transfer",
      "expect": [
        "U_REQ",
        "MAT",
        "SEND"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 60
    },
    {
      "name": "Equipment send done",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Robot receive done",
      "action": "transfer_done",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Robot undock",
      "action": "undock",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Equipment end",
      "expect": [],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 10,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Robot end",
      "expect": [],
      "output": [],
      "timeout_s": 10,
      "expect_off": [
        "MAT"
      ]
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  }
}$j$
 WHERE name = '프로브 표준 이재 RF' AND is_system;

INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = 'Probe standard transfer RF'), 3, 'Probe standard transfer RF', 'RF', false, $j${
  "stages": [
    {
      "name": "Init",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "Robot ready",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "Equipment ready",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 180
    },
    {
      "name": "Robot dock",
      "action": "dock",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 300
    },
    {
      "name": "Robot ready to receive",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 60
    },
    {
      "name": "Equipment send",
      "action": "transfer",
      "expect": [
        "U_REQ",
        "MAT",
        "SEND"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 60
    },
    {
      "name": "Equipment send done",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Robot receive done",
      "action": "transfer_done",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Robot undock",
      "action": "undock",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Equipment end",
      "expect": [],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 10,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Robot end",
      "expect": [],
      "output": [],
      "timeout_s": 10,
      "expect_off": [
        "MAT"
      ]
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  }
}$j$, NULL, NULL);

UPDATE public.protocols
   SET name = 'Probe standard load IR', version = 3, updated_at = now(), body = $j${
  "stages": [
    {
      "name": "Init",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "Robot ready",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "Equipment ready",
      "expect": [
        "L_REQ"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 180,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Robot dock",
      "action": "dock",
      "expect": [
        "L_REQ"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Equipment ready to receive",
      "expect": [
        "L_REQ",
        "RCV"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Robot drop",
      "action": "transfer",
      "expect": [
        "L_REQ",
        "RCV"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "SEND"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Equipment receive done",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "SEND"
      ],
      "timeout_s": 300
    },
    {
      "name": "Robot drop done",
      "action": "transfer_done",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "Robot undock",
      "action": "undock",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 300
    },
    {
      "name": "Equipment end",
      "expect": [
        "MAT"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 10
    },
    {
      "name": "Robot end",
      "expect": [],
      "output": [],
      "timeout_s": 10
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  }
}$j$
 WHERE name = '프로브 표준 적재 IR' AND is_system;

INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = 'Probe standard load IR'), 3, 'Probe standard load IR', 'IR', false, $j${
  "stages": [
    {
      "name": "Init",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "Robot ready",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "Equipment ready",
      "expect": [
        "L_REQ"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 180,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Robot dock",
      "action": "dock",
      "expect": [
        "L_REQ"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Equipment ready to receive",
      "expect": [
        "L_REQ",
        "RCV"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Robot drop",
      "action": "transfer",
      "expect": [
        "L_REQ",
        "RCV"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "SEND"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Equipment receive done",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "SEND"
      ],
      "timeout_s": 300
    },
    {
      "name": "Robot drop done",
      "action": "transfer_done",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "Robot undock",
      "action": "undock",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 300
    },
    {
      "name": "Equipment end",
      "expect": [
        "MAT"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 10
    },
    {
      "name": "Robot end",
      "expect": [],
      "output": [],
      "timeout_s": 10
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  }
}$j$, NULL, NULL);

UPDATE public.protocols
   SET name = 'Probe standard load RF', version = 3, updated_at = now(), body = $j${
  "stages": [
    {
      "name": "Init",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "Robot ready",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "Equipment ready",
      "expect": [
        "L_REQ"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 180,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Robot dock",
      "action": "dock",
      "expect": [
        "L_REQ"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Equipment ready to receive",
      "expect": [
        "L_REQ",
        "RCV"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Robot drop",
      "action": "transfer",
      "expect": [
        "L_REQ",
        "RCV"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "SEND"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Equipment receive done",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "SEND"
      ],
      "timeout_s": 300
    },
    {
      "name": "Robot drop done",
      "action": "transfer_done",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "Robot undock",
      "action": "undock",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 300
    },
    {
      "name": "Equipment end",
      "expect": [
        "MAT"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 10
    },
    {
      "name": "Robot end",
      "expect": [],
      "output": [],
      "timeout_s": 10
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  }
}$j$
 WHERE name = '프로브 표준 적재 RF' AND is_system;

INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = 'Probe standard load RF'), 3, 'Probe standard load RF', 'RF', false, $j${
  "stages": [
    {
      "name": "Init",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "Robot ready",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "Equipment ready",
      "expect": [
        "L_REQ"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 180,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Robot dock",
      "action": "dock",
      "expect": [
        "L_REQ"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Equipment ready to receive",
      "expect": [
        "L_REQ",
        "RCV"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Robot drop",
      "action": "transfer",
      "expect": [
        "L_REQ",
        "RCV"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "SEND"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "Equipment receive done",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "SEND"
      ],
      "timeout_s": 300
    },
    {
      "name": "Robot drop done",
      "action": "transfer_done",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "Robot undock",
      "action": "undock",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 300
    },
    {
      "name": "Equipment end",
      "expect": [
        "MAT"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 10
    },
    {
      "name": "Robot end",
      "expect": [],
      "output": [],
      "timeout_s": 10
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  }
}$j$, NULL, NULL);

UPDATE public.robot_models SET name = 'Generic forklift' WHERE name = '범용 지게차' AND is_system;
UPDATE public.robot_models SET name = 'Generic cobot' WHERE name = '범용 협동로봇' AND is_system;
UPDATE public.robot_models SET name = 'Generic humanoid' WHERE name = '범용 휴머노이드' AND is_system;
UPDATE public.robot_models SET name = 'Generic manipulator' WHERE name = '범용 매니퓰레이터' AND is_system;
UPDATE public.robot_models SET name = 'Generic quadruped' WHERE name = '범용 4족보행' AND is_system;
UPDATE public.robot_models SET name = 'Generic AGV' WHERE name = '범용 AGV' AND is_system;
UPDATE public.robot_models SET name = 'Generic AMR' WHERE name = '범용 AMR' AND is_system;

UPDATE public.payloads SET name = 'Generic payload (tracked)' WHERE name = '범용 운반물 (개체 추적)' AND is_system;
UPDATE public.payloads SET name = 'Generic payload (untracked)' WHERE name = '범용 운반물 (추적 안 함)' AND is_system;
