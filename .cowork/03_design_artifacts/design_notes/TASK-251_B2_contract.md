# TASK-251 B2 — conduit 계약 판 6 모양 (위험 3 + ADR-110 D1) · 초안

> Pulse #459 · 2026-11-18 · 상태 = **메인 동의(#458)** — 한 군데 고침: 재전송 · 실패 · 접속 변경은 차분이 아니라 부팅 이후 누적값(`uint64`) · 관제가 차를 계산(빠지는 프레임이 바로 약전계 구간이라 차분이면 음영 지역의 재전송이 적게 잡힌다) = ADR-110 Am.1. 코드는 200t 측정 창 뒤 · 순서 B1 → B2.
> 근거 = [network_link_loss_audit.md](network_link_loss_audit.md) 위험 3 · [ADR-110](../adrs/ADR-110_Robots_Report_Their_Link_And_The_Fleet_Maps_Dead_Spots.md) D1 · [TASK-251](../../04_implementation/tasks/TASK-251.md) §2 「계약 판은 한 번만」.

## 1. 판

- `ports/probe-fleet-interface/src/handover.rs` 에 `LINK_CONTRACT: u32 = 6` · `ACCEPTED_CONTRACTS` = `2..=LINK_CONTRACT` · 로봇 서버가 알리는 판 = 6.
- 판 5 이하 로봇: 두 칸이 없다 → 관제는 지금처럼(실패는 `TaskFailed` 이벤트로만 · 링크 = 미보고). 판 6 관제는 판 5 로봇을 그대로 받는다.

## 2. `RobotState` 에 더하는 칸

```proto
  // The robot's last task end that was not a completion, carried in every frame
  // from the moment the task ends until the robot takes its next dispatch. A
  // TaskFailed published while the link was already down is lost with the
  // session; this copy reaches the fleet with the first frame that does. The
  // fleet reads it as it reads TaskFailed, once per (task_id, attempt).
  // Absent when no task has ended that way since the last dispatch.
  TaskFailed last_failure = 30;
  // The robot's wireless link as last read (ADR-110). Absent when the robot
  // does not read its link; an absent field inside it is a value not read.
  LinkReport link = 31;
```

## 3. 새 메시지

```proto
message LinkReport {
  LinkMedium medium = 1;
  // Wi-Fi: RSSI. Cellular: RSRP. dBm.
  optional sint32 signal_dbm = 2;
  // Wi-Fi: SNR. Cellular: SINR. dB.
  optional sint32 quality_db = 3;
  // Cellular only: RSRQ, dB.
  optional sint32 rsrq_db = 4;
  // Wi-Fi: the BSSID. Cellular: the cell id. Empty when not read.
  string attach_id = 5;
  // Wi-Fi: the channel ("ch36"). Cellular: the band ("n78"). Empty when not read.
  string band = 6;
  // Totals since this boot (the frame's boot_id). The fleet takes the
  // difference between the samples it gets, so frames lost in a weak spot
  // still count there; a new boot_id starts the totals again.
  optional uint64 retries = 7;
  optional uint64 failures = 8;
  optional uint64 attach_changes = 9;
}

enum LinkMedium {
  LINK_MEDIUM_UNSPECIFIED = 0;
  LINK_MEDIUM_WIFI = 1;
  LINK_MEDIUM_CELLULAR = 2;
}
```

## 4. 판단 근거

- **확인 메시지를 새로 두지 않는다.** 「끝난 실패」는 다음 디스패치를 받을 때까지 매 프레임 실린다. 관제는 로봇이 일 없음(`executing_task` 비어 있음)을 보는 같은 프레임에서 그 사유를 함께 본다 — 사유 없이 「일 없음」만 보는 틈이 없다. 관제는 그 로봇에 새 일을 주기 전에 이 프레임을 이미 읽었으므로 다음 디스패치가 곧 확인이 된다. 관제 → 로봇 방향 계약은 바뀌지 않는다.
- **하나만 싣는다(`repeated` 아님).** 로봇은 한 번에 한 작업만 하고, 디스패치 사이에 실패로 끝나는 작업은 하나다.
- **재부팅이면 사라진다.** 메모리에만 둔다 — 재부팅 뒤는 인계(ADR-088 · 부팅 id)와 짐 센서(`load`)가 맡는 지금 규칙 그대로.
- **링크 값은 박동 칸이다.** `changed()` 에서 빼서 1 s 박동에만 실린다(배터리와 같은 관용구 · ADR-110 D1) · 정수 dB(장비 해상도가 1 dB 안팎).
- **관제 쪽 몫(메인)**: `last_failure` 를 `TaskFailed` 처리로 넘기되 멱등으로 받는다 — 이미 끝난 작업의 실패는 무시(관제 전환 뒤 중복 기록이 없어도 되게) · `link` 를 포트 상태 → 스냅숏으로 · 누적값의 차를 관제가 계산(부팅 id 가 바뀌면 다시 시작 · ADR-110 D4).

## 5. 확인 (B2 끝 조건)

- 계약 대조 시험(판 5 로봇 · 판 6 로봇을 같은 관제가 받음) · 실패 이벤트를 버린 채 프레임만으로 관제가 실패 사유 · 핸드셰이크 정보를 받는 시험 · robot-sim 단위 · fmt · clippy `-D warnings` · 생성 TS(`generated*.ts`)가 바뀌면 메인에 알림.
