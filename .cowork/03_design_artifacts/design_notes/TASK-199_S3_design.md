# TASK-199 S3 설계 — 운영 꺼짐(오버라이드) 전달 실패 복구 (H19)

> #238 · 근거 = [TASK-199.md](../../04_implementation/tasks/TASK-199.md) §2 S3 · 감사 H19 · ADR-068 결정 6 · Amendment 2 「도착 경로」 · 선례 = `solution_stop.rs`(관제가 답할 때까지 다시 묻는 일꾼 · PROP-003 D5)
> Master 결정 필요 없음(#236 분류). 화면은 기존 관용구(「지금 꺼진 것」 배지)에 얹는다(#198 · #237 방침).

## 1. 지금의 구멍 (실사 #238)

| 자리 | 지금 | 결과 |
|---|---|---|
| 쓰기 직후 통지 `notify_overrides_changed` | 커밋 뒤 `SyncFleet` 한 번 · 실패는 `warn` 로그뿐 | 링크를 끄는 순간 관제가 안 받으면 **다음 쓰기나 재시작까지** 로봇은 그 링크로 다닌다 |
| 재시도 | 없음 | 관제가 되살아나도 아무도 다시 보내지 않는다 |
| 수동 `POST /solutions/{id}/sync-fleet` | 양식 · 짐 기한 · 로스터만 · **오버라이드 없음** | 운영자가 「다시 보내기」를 눌러도 어긋남이 남는다 |
| 화면 | `GET /overrides` = Solution DB 의 행 | 「사용 안 함」으로 그리지만 관제는 모른다 — 어긋남이 안 보인다 |
| 「관제가 받았다」의 기록 | 없음 | 위 셋을 판정할 재료가 없다 |

## 2. 구조

```mermaid
flowchart LR
  subgraph Solution
    w[오버라이드 쓰기<br/>PUT · DELETE · 승격 승계]
    gen[(solution_override_delivery<br/>generation · delivered<br/>failure · attempted_at)]
    send[sync_overrides<br/>세대 G 를 먼저 읽고 → 행 → SyncFleet]
    init[commission_robots<br/>InitFleet = 시작 · 관제 인계]
    worker[전달 일꾼<br/>5 s 마다 · 실행 중 + 밀린 것만]
    manual[수동 sync-fleet<br/>오버라이드 포함]
    api[GET …/overrides/delivery]
  end
  fleet[Fleet]
  console[관제 뷰<br/>「지금 꺼진 것」 배지 · 「관제 미반영」]
  w -- "같은 트랜잭션에서 generation + 1" --> gen
  w -- 커밋 뒤 --> send
  worker --> send
  manual --> send
  send --> fleet
  init --> fleet
  send -- "답 = delivered ← max(delivered, G)<br/>실패 = failure · attempted_at" --> gen
  init -- "답 = delivered ← max(delivered, G)" --> gen
  gen --> api --> console
```

```mermaid
sequenceDiagram
  participant M as 매니저(관제 맵)
  participant S as Solution
  participant D as Solution DB
  participant F as Fleet
  M->>S: PUT 링크 사용 안 함
  S->>D: 행 쓰기 + generation = 7 (한 트랜잭션)
  S->>D: generation 7 읽기 → 행 읽기
  S-xF: SyncFleet (연결 안 됨)
  S->>D: failure = unreachable · attempted_at
  M->>S: GET delivery → pending(7 > 6) · 연결 안 됨
  Note over M: 배지 「관제 미반영」 · 팝오버 사유 · 마지막 시도
  loop 5 s 마다 (실행 중 + generation > delivered)
    S-xF: SyncFleet
  end
  Note over F: 관제가 되살아남
  S->>F: SyncFleet(통째 목록)
  F-->>S: applied
  S->>D: delivered = 7 · failure 지움
  M->>S: GET delivery → 반영됨
```

## 3. 결정

1. **「관제가 받았다」를 세대 번호로 든다.** `solution_override_delivery(solution_id, generation, delivered, failure, attempted_at)` — 오버라이드가 바뀌는
   트랜잭션(쓰기 · 지우기 · 승격 승계)이 `generation` 을 올리고, 관제가 답한 전송이 **그 전송이 담은 세대**까지 `delivered` 를 올린다. 밀림 = `generation > delivered`.
   `solutions` 행에 두지 않는 이유: 그 행은 `version` 으로 낙관적 잠금을 하는 수명주기 행이라, 오버라이드 쓰기가 그 행을 건드리면 시작 · 정지와 잠금을 다툰다.
2. **세대를 먼저 읽고 행을 나중에 읽는다.** 그러면 보낸 목록은 언제나 G 까지의 변경을 다 담는다(그 뒤 변경이 섞여도 상위 집합이다). `delivered` 는
   `GREATEST` 로만 오르므로 늦게 도착한 옛 전송의 답이 새 세대를 「반영됨」으로 덮지 못한다.
3. **모든 전달 경로가 같은 기록을 남긴다** — 쓰기 직후 통지 · 일꾼 · 수동 `sync-fleet` 은 `sync_overrides` 하나를 거치고, `InitFleet`(시작 · 관제 인계)은
   `commission_robots` 에서 같은 방식으로 `delivered` 를 올린다. 재시작한 관제는 인계 때 층을 통째로 받으므로 따로 다룰 것이 없다.
4. **일꾼 = `solution_stop` 관용구.** 5 s 마다 `state LIKE 'Running%'` 이고 밀린 솔루션만 다시 보낸다. 실행 중이 아닌 솔루션은 관제가 없으니 보내지 않고,
   다음 시작의 `InitFleet` 이 싣는다. 간격 5 s: 목록이 작아 한 번 보내는 값이 싸고, 밀린 동안은 꺼 둔 링크로 로봇이 다닐 수 있다.
5. **실패 사유는 셋으로 분류한다** — `unreachable`(연결 안 됨) · `refused`(관제가 거절) · `no_fleet`(관제가 지정되지 않음). 화면은 개발 용어를 쓰지 않으므로
   (`frontend_ux_conventions.md` 37) 날 오류 문자열 대신 이 코드를 사용자 언어로 보이고, 원문은 로그에 남긴다.
6. **화면 = 「지금 꺼진 것」 배지.** `GET /solutions/{id}/overrides/delivery` → `{ pending, failure, attempted_at }`(`pending` = 실행 중 ∧ 밀림). 밀리면 배지가
   「관제 미반영」을 글자로 덧붙이고(색만으로 뜻 금지), 팝오버 머리에 사유 · 마지막 시도 시각 · 「관제가 받을 때까지 다시 보낸다」를 적는다. 밀린 동안만 5 s 마다
   다시 읽는다.
7. **수동 `sync-fleet` 이 오버라이드도 보낸다.** 응답의 `applied` 에 함께 OR 하고 수는 로스터 것 그대로다(응답 모양 불변).

## 4. 검증

- 통합(`solution_overrides`): 실행 중 라이브 + **꺼 둔 대역 관제** → 링크 끄기 → `delivery` = 밀림 · `unreachable` → 대역 관제 켜기 → 일꾼 한 걸음 → 반영됨 ·
  대역 관제가 오버라이드 목록을 받았다. 수동 `sync-fleet` 이 오버라이드를 보낸다. 늦은 옛 답이 새 세대를 덮지 못한다(`GREATEST`).
- 실행 중이 아닌 라이브는 `pending = false`(관제가 없다 — 다음 시작이 싣는다).
- 단위(vitest): 배지가 밀림일 때 「관제 미반영」 글자 · 팝오버 사유.
- e2e: 관제 뷰 배지 스펙에 밀림 상태(응답 가로채기) 한 칸.
