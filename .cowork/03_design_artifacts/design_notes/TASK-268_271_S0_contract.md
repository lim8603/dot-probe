# TASK-271 S0 · TASK-268 S0 — 초기 위치와 비상정지의 계약

> #645 에 정함. 화면이 먼저 필요한 칸을 말하고(Lux #644 의 초안) 거기에 맞춰 정했다. 규칙 = [TASK-271](../../04_implementation/tasks/TASK-271.md) §1 · [TASK-268](../../04_implementation/tasks/TASK-268.md) §1. 원칙 = P19: 받을지, 언제 움직일지는 로봇이 정한다. 관제는 보내고, 답을 보이고, 기록한다.

## 1. 초기 위치를 로봇에 보내기

### 1.1 관제 ↔ 우리 로봇 (conduit)

- `InterruptKind::SET_POSE = 8`. `InterruptRequest` 에 `optional double pose_x_m = 10` · `pose_y_m = 11` · `pose_theta_rad = 12` · `string pose_map = 13`(배치의 지도 이름).
- 답 = 있는 `InterruptAck`. 거절의 까닭 `reason` 은 코드 하나이고, `optional uint32 pose_off_mm = 4` 와 `pose_off_mrad = 5` 로 측정한 자리와의 거리와 방향의 차이를 함께 말한다.

| 거절 코드 | 뜻 |
|---|---|
| `pose_too_far` | 자기 자리를 아는데 찍은 자리가 너무 멀거나 방향이 너무 다름. 얼마부터인지는 로봇의 값(우리 로봇 = 1.0 m · 45°) |
| `pose_other_map` | 로봇이 쓰는 지도가 아님 |
| `pose_while_driving` | 달리는 중 |
| `pose_not_supported` | 이 로봇의 측위가 밖에서 주는 자리를 쓰지 않음 |
| `pose_invalid` | 네 칸 가운데 빠진 것이 있거나 수가 아님 |

- 「받음」은 자리를 찾았다는 뜻이 아니다. 찾았는지는 상태 프레임의 `localized` 가 말한다. 모르는 종류를 거절하는 규칙이 이미 있으므로, 이 명령을 모르는 옛 로봇의 거절은 `pose_not_supported` 로 읽는다.

### 1.2 관제 ↔ VDA5050 로봇

- 즉시 동작 `initializePosition`(x · y · theta · mapId · lastNodeId). `lastNodeId` = 찍은 자리가 노드의 도착 반경 안이면 그 노드, 아니면 빈 글.
- factsheet 의 동작 목록에 없으면 보내지 않고 `pose_not_supported`. 동작 상태 `FINISHED` = 받음, `FAILED` = 거절. 까닭은 동작 상태가 아니라 `errors` 로 온다(표준 3.0.1 의 `actionState` 에는 결과의 글 `actionResult` 만 있다): `errorReferences` 의 `actionId` 가 이 동작인 오류의 `errorDescription` 을 그대로 보임, 그 앞의 상태 = 진행 중.

### 1.3 콘솔 ↔ 관제

- `POST /robots/{id}/pose` · 본문 `{ x, y, theta }`(m · rad · 지금 켠 배치의 지도) · 답 202 `{ request_id }`. 역할 = 회로 차단 해제(`/robots/{id}/breaker/release`)와 같음. 로봇마다 진행 중인 요청은 하나이고, 새로 보내면 앞의 것을 대신한다.
- 로봇 프레임의 `pose_request`(없으면 보낸 적 없음 · 다른 콘솔에서도 보임):

| 칸 | 뜻 |
|---|---|
| `request_id` · `x` · `y` · `theta` | 무엇을 보냈는가 |
| `by` · `sent_ms` · `answered_ms` | 누가 · 언제 |
| `state` | `sent`(답을 기다림) · `working`(로봇이 잡는 중 · VDA5050 만) · `taken`(받음) · `refused` · `no_answer`(10 초 안에 답이 없음 · `working` 이면 60 초) |
| `refusal` · `off_mm` · `off_mrad` · `robot_text` | 거절의 코드 · 거리 · 방향의 차이 · 로봇이 적은 글 |

- 로봇 프레임의 `pose_blocked`: 지금 보낼 수 없는 까닭 하나(`pose_not_supported` · `offline`) · 없으면 보낼 수 있음. 달리는 중인지는 로봇이 판정하므로 관제가 막지 않는다. 화면은 달리는 로봇에 미리 알릴 수 있다.
- 받은 뒤 찾았는지 = 있는 `localized`. 되찾은 자리는 ADR-103 D11 대로 안정된 뒤에 믿고, 쥔 일이 있으면 로봇이 `awaits_route` 로 말해 새 길을 받는다(TASK-269).
- **로봇마다 다른 점(#648)**: 자기 자리를 모르는 VDA5050 로봇은 틀린 자리에 `FAILED` 로 답한다. 우리 로봇은 받고, 찾지 못하면 `localized = false` 로 남는다. 우리 로봇의 상태에 실린 자리는 찍은 자리로 곧바로 바뀌므로, **`localized = false` 인 동안의 자리로는 노드를 잡거나 놓지 않는다.** 모르는 동안 `awaits_route` 는 false 다.
- 저장해 둔 초기 위치(`robot_instances.seed_pose`)는 그대로 두고 로봇에 보내지 않는다.
- 운영 이력에 `robot_pose_sent` · `robot_pose_answered`(사람 · 자리 · 결과).

## 2. 비상정지의 주체와 두 단계

### 2.1 정지 한 건의 기록

`ledger.estop_latch` 의 줄을 넓힌다(마이그레이션 하나 · 옛 줄의 빈칸은 「모름」).

| 칸 | 값 |
|---|---|
| `id` · `scope` | `fleet` · `robot` + `robot_id` |
| `by` | `{ kind: person · robot · equipment · unknown, sub, role }` |
| `cause` | 있는 `immediate_stop`(솔루션) · `robot_emergency_stop`(옛 줄) · 새 `robot_stopped_by_person` |
| `since_ms` · `released_by` · `released_ms` · `resumed_by` · `resumed_ms` | 때와 사람 |

- Solution → 관제의 `ShutdownFleetRequest` 에 `Actor requested_by = 4`(`sub` · `role`)를 더해 누른 사람을 싣는다.
- 로봇 한 대의 비상정지는 그 로봇에만 걸린다(P17 · ADR-015). 다른 로봇의 배차와 재개를 막지 않는다. 다시 켜진 로봇에는 다시 보낸다.

### 2.2 두 단계

1. **해제** `POST /estop/release` · 본문 `{ stop_id }`(비우면 모두) · 관리자. 로봇에 `InterruptKind::RELEASE_STOP = 9` 를 보낸다. 뜻 = 「소프트웨어 요청(`ESTOP_REQUESTED`)으로 선 비상정지를 내려놓고, 선 채로 있는다」. 다른 원인(배선된 입력 · HW 프로텍션 · 고장)이 남은 로봇은 거절하고 까닭을 말한다. **아무도 움직이지 않는다.** 거절의 코드 = `estop_input` · `hw_protective` · `fault`. 선 채로 있음은 `PAUSE` 와 같은 잡아 둠이고 로봇은 `paused = true` 로 말한다. 건 정지가 없는 로봇도 받고 선다. **해제와 재개 사이에 다시 접속한 로봇에는 `RejoinAck.paused = true` 를 실어야 한다**: 로봇은 접속할 때 그 값으로 잡아 둠을 바꾼다.
2. **전체 재개** `POST /estop/resume` · 관리자. 자동 모드이고 관제가 건 정지만 남은 로봇에 `RESUME`(VDA5050 = `stopPause`)을 보낸다. 조건이 나중에 풀린 로봇에는 그때 보낸다. 언제 움직일지는 로봇이 정한다(보호 필드 · 출발 경고).
   - 전체의 정지가 걸려 있거나 푼 정지가 없으면 409. 한 대의 정지가 남아 있으면 그 로봇만 빼고 재개한다(P17 · ADR-015). 그 로봇은 자기 정지를 풀고 다시 재개할 때 간다.
   - 빼는 로봇 = 자동이 아닌 로봇 · 누가 건 정지인지 모르는 VDA5050 로봇 · 사람이 로봇에서 건 정지. 로봇에서 푼다.
- 한 대의 비상정지 `POST /robots/{id}/estop` · 역할 = 회로 차단 해제와 같음(멈추는 쪽은 넓게).
- 해제와 재개 사이, 재개를 보내는 중에 관제가 꺼져도 같은 자리에서 잇는다: 단계는 기록의 줄에서 읽는다. 로봇이 등록되기 전에 재개했으면, 그 정지로 서 있는 로봇이 뒤에 등록될 때 해제와 재개를 보낸다. 그 로봇이 가는 것을 보거나 새 정지가 걸리면 끝난다(#666).
- 옛 로봇이 `RELEASE_STOP` 을 모르면 거절하고, 화면은 「로봇에서 풀 것」을 보인다.

### 2.3 콘솔이 읽는 것 (프레임의 `estop`)

| 칸 | 뜻 |
|---|---|
| `phase` | `none` · `engaged`(전체의 정지가 걸림 · 또는 한 대의 정지만 있음) · `released`(푼 정지가 재개를 기다림 · **재개는 이 단계에서만 받는다**) · `resuming`(아직 선 로봇이 있음) |
| `stops` | 걸린 정지의 목록(2.1). 단계와 상관없이 싣는다: 한 대의 정지는 전체의 해제와 재개 뒤에도 남는다 |
| `released_by` · `released_ms` · `resumed_by` · `resumed_ms` | 마지막 해제와 재개 |
| `standing` | 아직 선 로봇마다 `{ robot_id, reason }`. 정지가 걸려 있는 동안(`engaged` 포함)에는 섰는지 모르는 로봇도 싣는다(#666) |

| `reason` | 할 일 |
|---|---|
| `not_automatic` · `paused_at_robot` · `estop_input` · `hw_protective` · `fault` · `release_refused` | 로봇으로 가야 함 |
| `field_occupied` · `traffic` · `start_warning` | 저절로 재개됨 |
| `offline` | 연결되면 다시 판정 |
| `stop_not_taken`(보고는 하는데 5 초 안에 섰다고 하지 않음) · `stop_unconfirmed`(정지 뒤로 듣지 못함) | 로봇에서 직접 세워야 함. 우리 로봇의 앞의 것은 알람 `robot_estop_not_taken`(Danger)으로도 섬. 관제는 그 로봇의 허가를 늘리지 않음(#666) |

- `resuming` 은 선 로봇이 「로봇으로 가야 함」과 `offline` 만 남으면 끝난다(`none`). 그 로봇의 까닭은 로봇마다의 알람이 계속 말한다.
- 운영 이력에 `estop_engaged` · `estop_released` · `estop_resumed`(사람 · 범위 · 까닭).

### 2.4 시각과 운영 이력의 칸 (#649)

- **이 문서의 `…_ms` 는 모두 벽시계**(Unix epoch ms · 관제 호스트의 시계)다. 정지와 요청은 관제를 다시 켜도 이어지고 시뮬레이션 시각은 그때 처음부터 다시 세기 때문이다(지금의 정지 기록도 벽시계). 화면이 지난 시간을 셀 때는 브라우저의 시계가 아니라 같은 프레임의 `wall_time_ms` 에서 뺀다.
- 운영 이력의 줄은 있는 `TimelineRow` 를 쓴다. 이름(`kind`)은 다른 사건처럼 `ProbeEvent` 의 이름이고, 값은 `params`(글자의 짝)에 싣는다. 없는 값은 칸을 뺀다.

| `kind` | `category` | `robot_id` | `params` |
|---|---|---|---|
| `RobotPoseSent` | `Robot` | 받는 로봇 | `request_id` · `by`(사용자 id) · `role` · `x` · `y`(m) · `theta`(rad) |
| `RobotPoseAnswered` | `Robot` | 답한 로봇 | `request_id` · `state`(`taken` · `refused` · `no_answer`) · `refusal` · `off_mm` · `off_mrad` · 로봇이 적은 글은 `detail` |
| `EstopEngaged` | `Alarm`(등급 `Emergency`) | `scope` 가 `robot` 일 때만 | `stop_id` · `scope` · `cause` · `actor`(`person` · `robot` · `equipment` · `unknown`) · `by` · `role` |
| `EstopReleased` | `Alarm`(등급 없음) | 위와 같음 | `stop_id` · `scope` · `by` · `role` |
| `EstopResumed` | `Alarm`(등급 없음) | 없음 | `by` · `role` |

- 해제는 정지 한 건마다 한 줄이다. 로봇마다의 재개는 적지 않는다: 아직 선 로봇의 까닭은 로봇마다의 알람이 말한다.

## 3. 만드는 차례

1. conduit 과 포트의 칸(Forge) → 로봇(Pulse)과 화면(Lux)이 나란히.
2. 관제: 초기 위치 → 비상정지. TASK-269 의 관제 고침이 합쳐진 뒤 같은 파일을 고친다.
3. 화면은 이 문서의 모양으로 흉내 응답을 만들고, 관제가 끝나면 생성된 타입으로 바꾼다.

## 4. 바뀌는 결정

- ADR-011 Amendment(#645): 밖에서 준 자리를 받을지는 로봇이 정한다.
- ADR-088 D6 Amendment(#645): 관제가 건 비상정지는 관제에서 로봇까지 푼다. 해제와 재개는 다른 조작이다.
