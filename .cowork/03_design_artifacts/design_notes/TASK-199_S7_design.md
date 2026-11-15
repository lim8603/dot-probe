# TASK-199 S7 설계 — SW 업데이트 실패 (H11)

> #242 · 근거 = [TASK-199.md](../../04_implementation/tasks/TASK-199.md) §2 S7 · 감사 H11 · ADR-048 §2 · §4(에이전트는 실패하면 스스로 롤백한 뒤 보고)
> **Master 결정(#242)**: ① 설치가 실패하면 **사람 대기 + 알람** — 로봇을 서비스 지점에 세워 둔 채 알람을 올리고 사람이 처리한다. ② 결과 시한 = **기본 20분 · 관제 설정에서 변경**. ③ 권한 정리 — **SW 업데이트(설치 · 다시 설치 · 풀기)는 Administrator 이상 · 새 패키지 등록은 Developer 만**. ④ 사람의 길 둘 · 화면 위치(§3 4)는 권고대로.

## 1. 지금의 구멍 (실사 #242)

| 자리 | 지금 | 결과 |
|---|---|---|
| 설치 실패 | Solution 이 `sw_update_signals.status = failed` 로 적기만 한다 · 관제에 알리는 RPC 가 없다 | 관제는 로봇을 영원히 붙든다 · 알람 없음 · 아무도 모른다 |
| 준비 신호 | 관제 → Solution 한 번(fire-and-forget · 태스크 id 로 중복 제거) | 잃으면 설치가 시작되지 않고 로봇은 영원히 선다 |
| 완료 보고 | Solution → 관제 한 번(best-effort) | 잃으면 설치는 끝났는데 로봇은 영원히 선다 |
| Solution 재시작 | 설치 중이던 행 = `failed`(「사람이 보고 다시 신호」) | 다시 신호할 길이 없다 |
| 화면 | `sw_update_signals` 를 보여 주는 곳이 없다 | 실패 사유를 읽을 곳이 없다 |
| 시한 | 없음 | Solution 이 죽거나 설치가 걸려도 알람이 없다 |

## 2. 구조

```mermaid
sequenceDiagram
  participant F as 관제
  participant S as Solution
  participant A as 호스트 에이전트
  participant P as 사람(콘솔)
  F->>S: 준비 신호 (답을 받을 때까지 다시)
  S->>A: Stage · Install
  alt 설치됨
    S->>F: 설치됨 (답을 받을 때까지 다시) → hold 해제 · 로봇 복귀
  else 실패 (에이전트는 스스로 롤백)
    S->>F: 실패 + 사유 (답을 받을 때까지 다시)
    F->>F: 로봇 계속 세움 · 알람 sw_update_failed
    P->>S: 「다시 설치」 → 같은 신호를 pending 으로
    S->>A: Stage · Install (다시)
    P->>S: 또는 「업데이트 없이 풀기」
    S->>F: 포기 → 업데이트 주문 실패로 끝남 · 로봇 복귀 · 알람 내림
  end
  Note over F: 시한(기본 30분) 안에 결과가 없으면 알람 sw_update_overdue — 로봇은 계속 세움
```

## 3. 결정

1. **결과 RPC 하나**: `SoftwareUpdateInstalled` 옆에 `SoftwareUpdateSettled { robot_serial, release_id, outcome = FAILED | ABANDONED, reason }` 를 더한다(옛 rpc 는 그대로 — 한 판 뒤 호환). 관제는 (시리얼, 릴리즈) 로 hold 를 찾는다.
2. **FAILED** = 로봇을 계속 세운다 · 로봇 알람 `sw_update_failed`(Warning · 수동 복구 · 사유를 파라미터로) · hold 태스크는 그대로 진행 중. **ABANDONED** = hold 태스크 실패 → 업데이트 주문이 실패로 끝나 상위(콘솔)에 알린다 · 로봇 복귀 · 알람 내림. 「설치됨」은 지금처럼 hold 해제 + 알람 내림.
3. **양 방향 재시도**: 관제는 준비 신호를 Solution 이 받았다고 답할 때까지 다시 보낸다(5 s · 같은 (시리얼, 릴리즈) 의 열린 행이 있으면 Solution 은 새 행을 만들지 않고 받았다고 답한다). Solution 은 결과(설치됨 · 실패 · 포기)를 관제가 답할 때까지 일꾼이 다시 보낸다 — `sw_update_signals.fleet_reported_at` 칸(마이그레이션 하나).
4. **사람의 길 둘**(콘솔 「소프트웨어」 화면에 「업데이트 기록」 패널 · Developer 이상):
   - 권한 = Administrator 이상(서버 `require_sw_install` 그대로).
   - 「다시 설치」 = 실패 행을 `pending` 으로 되돌려 일꾼이 다시 설치한다(재시작으로 끊긴 행도 같은 버튼).
   - 「업데이트 없이 풀기」 = 행을 `abandoned` 로 닫고 관제에 ABANDONED 를 보낸다.
   관제 화면의 알람 문구가 이 패널을 가리킨다.
5. **시한**: 준비 신호 뒤 결과 없이 시한(**기본 20분**)이 지나면 관제가 알람 `sw_update_overdue` 를 올린다(로봇은 계속 세움 · 결과가 오면 내림). 판정은 관제의 단조 시계. 시한은 관제 설정 다이얼로그의 칸 하나(「통신 끊김 판정」과 같은 관용구 · `ledger.fleet_settings` · Administrator · 범위 5 ~ 240분).
6. **권한 정리(화면)**: 서버는 이미 결정과 같다 — 설치 · 업데이트 · 회수 = `require_sw_install`(Administrator 이상) · 패키지 · 릴리즈 등록 = `require_package_register`(Developer) · 관제 SW 업데이트 주문 = Administrator 이상(`orders_rbac.rs`). 어긋난 것은 화면뿐이다: 설치 버튼이 기준정보 쓰기 권한(`solution:write`)에 기대고 있고, 에이전트 발견의 스캔 · 승인 · 재결속 버튼은 가려지지 않아 Manager 에게도 보인다(눌러야 403). → 클라 권한 `solution:sw:install`(administrator · 서버 `require_sw_install` 의 거울)을 세워 SW 화면의 모든 설치 · 업데이트 버튼과 새 패널이 그것을 쓴다. 사용자 화면의 권한 목록 · 로케일 셋 · `rbac.test` · 원칙 P13 의 티어 실물에 한 줄.

## 4. 범위 밖

- 첫 설치(그 로봇이 아직 이 계열을 돌지 않음)는 지금처럼 실패 사유로 남긴다 — 현장 사람이 정한다.
- 설치 뒤 크래시 루프의 롤백(ADR-048 개정 · Solution 이 `Rollback` 을 부름)은 이 조각이 아니다.

## 5. 검증

- 관제 단위: FAILED → 로봇 계속 세움 · 알람 · 할당 제외 / ABANDONED → 주문 실패 · 로봇 복귀 · 알람 내림 / 설치됨 → 알람 내림 / 준비 신호 재전송 / 시한 알람.
- Solution 통합(`PROBE_REQUIRE_DB=1`): 실패 → 관제 대역에 FAILED 보고 · 관제가 꺼져 있으면 되살아날 때까지 다시 / 「다시 설치」 → pending → 설치됨 / 「업데이트 없이 풀기」 → ABANDONED / 같은 준비 신호 두 번 = 행 하나.
- 콘솔: vitest(패널 · 버튼 · 권한) · e2e 한 칸 · 로케일 셋.
- 변이: 재시도 빼기 · 알람 빼기 · 포기 경로 빼기.
