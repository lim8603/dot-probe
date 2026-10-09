# ADR-085 D11 — 충전 PIO 직접 경로 설계 메모 (Pulse #270)

> 상태: **초안 · Master 답 대기**. 근거 = ADR-085 §#268 보강(D11 결정) · ADR-079 Am.5(충전 컨택터) · TASK-199_S10_design.md §D11 · 마이그레이션 0042 「프로브 표준 충전기」.
> 이 메모는 로봇 쪽 직접 경로를 세우기 전에 정할 것을 모은다. 관제 중계 계약은 메인 몫이라 다루지 않는다.

## 1. 지금 있는 것

| 자리 | 지금 | 직접 경로에 필요한 것 |
|---|---|---|
| 관제 충전 흐름 (`fleet_core.rs` `charge_nav_spec` · `charge_task_spec` · `apply_charge_event`) | 충전기 앞 노드까지 `navigate` → 빈 `charge` 태스크(칸 없음) → 관제가 `ChargerPort::set_desired(Charge)` 로 충전기를 직접 켬 → 충전은 끝나지 않고, 관제가 그만두기로 하면 `CancelTask` 로 끝냄 | `charge` 디스패치에 **충전기 포트 단계**(포트 · 고정된 규약 본문 · `comm_id` · 도킹 자세 · 허용 오차)가 실려야 로봇이 규약을 돌릴 수 있다 — `EquipmentStep` 과 같은 모양(방향만 없음) |
| 규약 본문 | 「프로브 표준 충전기」 = **버전 1**(7 단계 · 신호 `role` 없음 · 단계 `action` 없음 · 0099 가 이재 · 적재만 v2 로 올림) | 로봇이 언제 도킹 · 컨택터 붙임 · 뗌 · 이탈하는지 본문이 말해야 한다(이재의 `action: dock / transfer / transfer_done / undock` 과 같은 자리) |
| 실행기 (`probe-handshake`) | 이재 중심: 짐 방향(`Direction`)으로 갈래 고름 · 자재 센서 · `transfer` 동작 · 「이재 중」 판정 | 짐 없는 규약(방향 없음) · 충전 동작 표지 · 충전 컨택터 명령을 내는 출력 |
| 충전 컨택터 | 포트에 `ContactorId::Charge` · `set_desired_state` 있음 · 런타임은 **주 컨택터 차단 요청만** 명령(`contactor_binding.rs`) · 「붙은 채 주행 금지」 인터록 있음(`INTERLOCK_CHARGE_CONTACTOR_CONDUCTING`) | 충전 순서가 장치 스레드에 붙임 · 뗌을 요청하는 길(브레이크 · 주 컨택터처럼 장치 스레드가 명령) |
| 가상 장치 | 가상 BMS 는 「충전 중이면 오른다」를 갖췄으나 아무도 충전시키지 않음 · 가상 컨택터 뱅크 · 가상 PIO 세계는 이재 규약만 흉내 | 가상 충전기(규약의 설비 쪽 · 출력) · 충전 컨택터가 붙고 충전기가 출력하면 가상 BMS 가 오름 |
| 취소 | #270 결정 = 핸드셰이크 도중 취소는 끝날 때까지 거절 | 충전은 「충전 중」 단계가 최대 3600 s 라 이 규칙을 그대로 쓰면 관제가 충전을 멈출 수 없다 → **충전은 예외가 필요**(Q3) |

## 2. 표준 충전기 초안을 읽은 대로 (확인 대상)

```text
단계  이름        로봇 출력            기다리는 설비 입력   시한
0     초기화      -                    -                   10 s
1     도킹·개시   VALID DOCKED         -                   60 s
2     충전 요청   VALID CHG_REQ        READY               30 s
3     충전 중     VALID CHG_REQ        CHARGING            3600 s
4     충전 완료   VALID CHG_REQ        CHG_DONE            60 s
5     분리        VALID COMPT          HO_AVBL             30 s
6     종료        -                    -                   10 s
```

흐름(제 해석) = Mermaid: §5.

- `DOCKED`(STATE_MIRROR) = 로봇이 충전 자리에 정지했음을 비춘다.
- `READY` = 충전기 쪽 접점(액추에이터)이 로봇에 닿아 확인됨 → ADR-079 Am.5 「충전기 쪽 접점 확인 → 붙임」의 그 신호.
- `CHARGING`(STATE_MIRROR) = 충전기가 출력 중.
- `CHG_DONE` = 충전기가 끝냈다고 판단(만충 등).
- `COMPT` = 로봇이 분리를 요청 · `HO_AVBL` = 충전기 접점이 물러나 로봇이 떠나도 됨.

## 3. Master 께 여쭐 것 (현장 절차)

| # | 질문 | 권고 |
|---|---|---|
| Q1 | 로봇 충전 컨택터를 **붙이는 때** | `READY` 를 본 뒤, `CHG_REQ` 를 올리기 **직전**(충전기가 출력하기 전에 닫혀 있어야 아크 없이 연결) |
| Q2 | 컨택터를 **떼는 때** | ① 정상: `CHG_DONE` 을 보고 충전기 출력(`CHARGING`)이 내려간 뒤, `COMPT` 를 올리기 전 ② 관제 중단 · 실패 · 비상정지: 즉시 `CHG_REQ` 를 내리고 `CHARGING` 이 내려가면(또는 짧은 시한 뒤) 뗌 |
| Q3 | **충전을 끝내는 주체** — 충전기의 `CHG_DONE` 만인가, 관제의 중단(배터리 문턱 · 조기 종료 · 다른 일)도인가 | 둘 다. 관제 중단은 #270 「핸드셰이크 중 취소 거절」의 **예외** — 충전 태스크의 취소 = 정상 분리 절차(`CHG_REQ` 내림 → 출력 꺼짐 → 컨택터 뗌 → `COMPT` → `HO_AVBL` → 이탈) 뒤 「취소」로 끝냄 |
| Q4 | 충전기 신호표 · 순서가 초안과 다른 현장 | 다르면 규약 본문을 고쳐 쓰는 것으로 흡수(로봇 실행기는 본문대로) — 초안의 7 단계를 표준으로 둔다 |
| Q5 | 도킹 방식 — 로봇이 충전 접점 위로 정밀 정지하고 충전기 액추에이터가 나오는가, 로봇 쪽 접점이 나가는가 | 앞쪽(충전기 액추에이터)으로 가정. 로봇 쪽 액추에이터가 있는 모델이면 동작 표지 하나(`connect`)가 더 필요 |

## 4. 계약 · 메인 몫 (Master 답 뒤 메인에 넘김)

1. **`charge` 디스패치에 충전기 포트 단계** — `EquipmentStep` 재사용(방향 없음을 허용) 또는 `ChargeStep` 신설. 관제는 충전 포트의 신호 경로가 「직접 PIO」일 때 이 단계를 싣고 `ChargerPort::set_desired(Charge)` 는 보내지 않는다(충전기는 PIO 로 켜진다). 「관제 중계」 포트는 지금처럼 + 중계 계약(메인).
2. **충전기 규약 v2** — 신호 `role`(예: `CHARGING` = charging · `CHG_DONE` = done) · 단계 `action`: 1 `dock` · 2 `charge_connect`(컨택터 붙임 뒤 출력) · 4 `charge_disconnect`(출력 꺼짐 확인 뒤 뗌) · 6 `undock`. 새 동작 둘은 ADR-085 D13 의 동작 목록 확장(편집기 칸 · 검증 · 도움말).
3. **관제의 충전 종료** — 충전 태스크의 `CancelTask` 를 로봇이 「분리 절차 뒤 취소」로 끝내므로, 관제는 취소 응답(수락) 뒤 로봇의 종료 보고까지 충전기를 놓지 않는다(지금은 `TaskFailed` 를 보면 `Idle` + 배정 해제 — 이 순서는 맞다).

## 5. 로봇 쪽 구현 (답과 계약 뒤 · Pulse)

```mermaid
sequenceDiagram
    participant F as 관제
    participant R as 로봇(실행기)
    participant K as 충전 컨택터(장치 스레드)
    participant C as 충전기(PIO)
    F->>R: charge + 충전기 포트 단계
    R->>R: 접점 노드 → 도킹(action dock)
    R->>C: VALID DOCKED
    C->>R: READY (액추에이터 접촉)
    R->>K: 붙임 (Q1)
    R->>C: CHG_REQ
    C->>R: CHARGING (출력)
    Note over R,C: 충전 중 (≤ 3600 s) · BMS 가 오름
    alt 충전기가 끝냄
        C->>R: CHG_DONE
    else 관제가 멈춤 (Q3)
        F->>R: CancelTask (수락)
        R->>C: CHG_REQ 내림
    end
    C->>R: CHARGING 내려감
    R->>K: 뗌 (Q2)
    R->>C: COMPT
    C->>R: HO_AVBL (액추에이터 물러남)
    R->>R: 이탈(action undock) → 접점 노드
    R->>F: 완료 또는 취소
```

- 실행기: 방향 없는 규약 · `charge_connect` / `charge_disconnect` 동작 · 「충전 중」 판정(이재 중과 같은 자리 — 신호 끊김 · 시한 초과면 컨택터 뗌 + 실패 보고, 짐이 없으므로 비상정지는 아님: Q2 ②와 함께 확인).
- 런타임: 충전 컨택터 명령 길(장치 스레드 · 주 컨택터 차단 요청과 같은 모양) · 붙어 있는 동안 주행 금지 인터록은 그대로.
- 가상: 가상 PIO 세계에 충전기 포트(설비 쪽 규약 + 출력 플래그) · 가상 BMS 가 「충전 컨택터 붙음 + 충전기 출력」일 때 오름.
- 링크: `charge` 거절을 걷고, 충전기 포트 단계가 있는 `charge` 를 받음 · 취소 = 분리 절차 뒤 `cancelled`.
- 시험: 실제 `robot-serve` + 관제 어댑터로 충전 왕복(충전기 끝냄 / 관제 중단 / 충전기 무응답) · 컨택터가 붙은 채 주행하지 않음.
