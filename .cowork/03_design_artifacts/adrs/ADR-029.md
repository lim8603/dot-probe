# Architecture Decision Record — ADR-029

## ADR ID
`ADR-029`

## 제목
Fleet 실시간 채널 `/ws` 인증 — 서브프로토콜 Bearer + 공유 HS256 검증 + 만료 시 서버 종료

## 상태
Accepted · **Amendment 1 (#352 — 관제 전용 토큰 · Master 「권고대로」)**

## 날짜
2026-07-26

---

## Context (맥락)

관제 채널 `GET /ws`(ADR-025)가 **무인증 직결**이었다. 같은 제품의 Solution 서버는 모든
REST 경로를 JWT Bearer 로 막고 있는데, 로봇 위치·상태·미션·이벤트가 흐르는 실시간 채널만
누구에게나 열려 있었다(이월 A2, #109 등재).

증상은 조용했다. #109 후반부에 Master 가 실화면을 열자 **"가동 중인 라이브가 없습니다"
옆에 "연결됨 · 로봇 2대"** 라는 자기모순이 떴다 — 세션이 만료돼 REST 는 401 을 받는데
WS 는 아무 자격도 요구하지 않아 계속 흐르고 있었기 때문이다. 인증 부재가 보안 구멍이자
화면 모순의 원인이었다.

세 가지가 동시에 결정돼야 했다.

1. **토큰을 어떻게 싣나** — 브라우저 `WebSocket` 은 커스텀 헤더를 못 싣는다. REST 의
   `Authorization: Bearer` 관용구를 그대로 옮길 수 없다.
2. **누가 검증하나** — Fleet 은 JWT **발급 주체가 아니다**. 발급은 Solution 서버
   (`/auth/login`, HS256, `JWT_SECRET`)가 한다.
3. **만료를 어떻게 다루나** — 액세스 토큰은 15분(`AUTH_ACCESS_TTL_SECS=900`)인데
   관제 화면은 몇 시간씩 켜 두는 대상이다.

## Decision Drivers (결정 요인)

- 토큰이 **URL·액세스 로그·Referer 에 남지 않아야** 한다. 로그는 회수 경로가 없다.
- Fleet 과 Solution 은 현재 **하나의 배포 신뢰 도메인**이다(온프레미스 단일 사이트,
  `interface_contract` §1 "외부 프록시 없는 Axum 단일 서버" 전제).
- 관제 화면은 **스스로 복구**돼야 한다. 15분마다 사람이 새로고침하는 화면은 쓰이지 않는다.
- `interface_contract` §2.4 는 이미 "WebSocket: 핸드셰이크 시 `Sec-WebSocket-Protocol`
  또는 첫 메시지로 토큰 전달"이라고 적어 두었다 — 계약이 앞서 있었다.
- 콘솔 E2E 는 `page.routeWebSocket` 으로 `/ws` 를 가로챈다. **브라우저 테스트는 이
  핸드셰이크에 도달하지 않으므로** 검증을 다른 층에 세워야 한다.

## Options Considered (검토한 옵션)

### 축 1 — 토큰 전달

**Option A: `Sec-WebSocket-Protocol` 서브프로토콜 (채택)**
클라가 `['probe.fleet.v1', 'bearer.<jwt>']` 을 제시하고 서버가 `probe.fleet.v1` 을
선택(에코)한다. 브라우저가 헤더로 보내므로 URL·로그·Referer 어디에도 남지 않는다.

**Option B: 쿼리 파라미터 `?token=` (기각)**
가장 단순하지만 토큰이 서버 액세스 로그·역방향 프록시 로그에 평문으로 영구 보존된다.
15분짜리라 창이 좁을 뿐 회수 경로가 없다.

**Option C: Solution 발급 단명 티켓 (기각 — 후속 여지)**
30초 1회용 티켓을 Solution 이 발급하고 Fleet 이 검증. 가장 안전하나 **Fleet↔Solution
공유 상태(Redis)** 와 왕복 1회가 추가된다. 현재 Fleet 은 Solution 의 DB·Redis 어느
쪽도 보지 않으며, 재연결마다 티켓 재발급이 필요해 오프라인 복구 경로도 늘어난다.
비대칭 키(축 2 후속)와 함께 재평가한다.

### 축 2 — 검증 키

**Option A: HS256 공유 시크릿 (채택 — 현 단계)**
Fleet 이 `JWT_SECRET` 을 읽어 같은 대칭키로 검증한다. 변경이 최소다.

**Option B: 비대칭 EdDSA/RS256 (기각 — 후속)**
Solution 만 개인키로 서명하고 Fleet 은 공개키로 검증만 — 신뢰 경계가 정확해진다.
대신 발급 경로 교체 + 키 생성·배포·로테이션 형상 결정 + 기존 토큰 전량 무효화가 따라온다.
Fleet 이 별도 신뢰 도메인에 배포되는 시점(멀티 사이트/외부 관제)이 전환 트리거다.

### 축 3 — 만료 처리

**Option A: 핸드셰이크 검증 + 서버가 `exp` 도달 시 종료 (채택)**
서버가 `claims.exp` 까지만 소켓을 유지하고 close code **4401** 로 닫는다. 클라는
재발급 후 재연결한다.

**Option B: 핸드셰이크 1회 검증만 (기각)**
구현은 가장 작지만 만료·로그아웃·계정 잠금·역할 강등이 **열린 소켓에 영원히 반영되지
않는다**. 관제 화면은 오래 켜 두는 대상이라 이 창이 사실상 무한하다.

---

## Decision (결정)

**`/ws` 핸드셰이크를 서브프로토콜 Bearer 로 인증하고, 공유 HS256 키로 검증하며,
토큰 수명이 다하면 서버가 소켓을 닫는다.**

1. **전달** — 클라는 `['probe.fleet.v1', 'bearer.<access_jwt>']` 를 제시한다. 서버는
   `bearer.` 접두 항목을 **위치가 아니라 접두사로** 찾고(프록시가 순서·공백을 바꿀 수
   있다), `probe.fleet.v1` 을 **반드시 에코한다** — 서브프로토콜을 제시한 클라는 서버가
   아무것도 선택하지 않으면 스스로 연결을 실패시킨다.
2. **검증** — HS256, `exp` 필수. **`token_type=access` 만** 통과한다(refresh 토큰은
   발급용 자격이지 플릿을 읽을 자격이 아니다). 실패는 종류를 구분하지 않고 전부
   **업그레이드 전 401** — 클라는 "어느 쪽이 틀렸는지"를 배우지 못한다. 사유는 서버
   로그에만 남긴다.
3. **fail-closed 기동** — `fleet-serve` 는 `JWT_SECRET`(≥32바이트, Solution 과 동일
   기준) 없이 **기동하지 않는다**. 검증할 수 없는 Fleet 에게 안전한 폴백은 없다 —
   그냥 뜨는 것이 곧 이 결정이 막으려는 상태다.
4. **수명** — 서버는 `claims.exp` 에 close code **4401**(비공개 범위)로 닫는다.
   클라는 4401 을 "자격이 늙었다 → 재발급 후 재연결"로, 그 외 종료를 "서버가 잠깐
   사라졌다 → 같은 토큰으로 재접속"으로 갈라 처리한다.
5. **단일 비행 재발급** — WS 의 재발급은 REST 401 복구와 **같은 단일 비행**
   (`recoverSession()`)을 공유한다. 서버가 refresh 토큰을 회전시키므로, 두 경로가 각자
   재발급하면 늦은 쪽이 이미 폐기된 토큰을 들고 가 실패하고 **멀쩡한 세션이 로그아웃**된다.
6. **검증 위치** — 콘솔 E2E 가 `/ws` 를 가로채므로 인증 경로는 브라우저 테스트로
   덮이지 않는다. `servers/fleet/tests/ws_auth.rs` 가 **실 TCP + 실 WS 클라이언트**로
   핸드셰이크·에코·4401 종료를 지키고, `fleetSocket.test.ts` 가 클라 측 분기를 지킨다.

## Consequences (영향)

- **긍정**: 제품에서 유일하게 무인증이던 표면이 닫혔다. 만료된 자격이 열린 소켓에서
  살아남지 못하고, 화면은 사람 손 없이 복구된다. 토큰이 로그에 남지 않는다.
- **비용**: Fleet 이 `JWT_SECRET` 을 알아야 한다 — **대칭키이므로 Fleet 도 토큰을
  발급할 수 있다**. 지금은 단일 신뢰 도메인이라 수용하되, 이것이 축 2 후속의 이유다.
  `fleet-serve` 기동 절차에 환경변수가 하나 늘었다.
- **경계**: 인증이지 **인가는 아니다** — 어떤 역할이든 통과하면 전체 팬아웃을 받는다.
  역할별 스코프(예: Operator 는 배정된 라이브만)는 라이브별 관제 서버 주소가 계약에
  들어올 때 함께 본다(현재 단일 관제 서버 가정, `ui_spec` §3.2.0).
- **미결**: 로그아웃 즉시 소켓을 끊는 경로는 없다(클라가 화면을 떠나며 닫을 뿐).
  서버측 즉시 폐기는 Solution 의 JWT 폐기 목록(`auth.rs` 모듈 주석의 기존 후속)과
  같은 문제라 함께 다룬다.

## Amendment 1 (2026-10-24 #352 · Master 「권고대로」) — 관제는 Solution 의 토큰이 아니라 관제 전용 토큰을 받는다

- **출발**: 리뷰 2026-10-24 003 R1. 콘솔은 관제 주소를 기준정보(설치의 `console_url` · `host_address` — Administrator 가 쓴다)에서 읽고, 실행 중인 모든 솔루션의 관제에 토큰을 보낸다(ADR-082). 관제가 Solution 과 같은 `access` 토큰을 받았으므로, 그 주소를 외부로 바꾼 Administrator 가 Developer 의 토큰을 받아 Solution API(사용자 생성 · 패키지 등록)에서 승격할 수 있었다. 이 ADR 이 「단일 관제 서버 가정」 아래 미뤄 둔 전제가 ADR-082 로 바뀌었다.
- **결정**: 토큰 종류에 `fleet_access` 를 더한다. Solution 은 로그인 · 갱신 응답에 `fleet_token`(수명 = 액세스 토큰)을 함께 싣고, 자기 API 에서는 `access` 만 받는다(`fleet_access` 거절). 관제 · order-sim 은 `fleet_access` 만 받는다(Solution 의 `access` · `refresh` 거절). 콘솔은 관제 · order-sim 호출에만 관제 토큰을 쓰고, 401 · 4401 은 같은 단일 비행 갱신(`recoverFleetSession`)으로 새 관제 토큰을 받는다. 관제 토큰이 없던 옛 저장 세션은 열릴 때 한 번 갱신한다.
- **왜 이것으로 충분한가**: 관제 쪽 권한의 꼭대기는 Administrator(`role_at_least_administrator`)다. 관제 토큰이 외부 주소로 새어도 얻는 것은 관제 조작뿐이고, 그 주소를 바꿀 수 있는 Administrator 는 그 조작을 이미 가진다. Solution 쪽 Developer 권한(사용자 · 패키지)으로 가는 길은 닫힌다.
- **하지 않은 것**: 토큰을 관제 설치 하나에 묶기(`aud` = 설치 id) — 관제가 자기 설치 id 를 에이전트가 넘길 때만 알고(개발 · 시험 관제에는 없다), 위 이유로 얻는 것이 없다. 비대칭 키(축 2 B)와 단명 티켓(축 1 C)은 이 ADR 의 원래 트리거(관제가 별도 신뢰 도메인)를 그대로 기다린다.
- **바뀐 것**: `servers/solution/src/auth.rs`(`TokenType::FleetAccess` · `fleet_token`) · `servers/fleet/src/ws_auth.rs` · `servers/order-sim/src/http.rs` · 클라이언트 `api/client.ts`(`currentFleetToken` · `recoverFleetSession`) · `authSlice` · `store` · 관제 호출처 · 드릴 `r8_redundancy.py` · `drive_limits_drill.py`. 손으로 토큰을 만드는 스크립트는 관제 · order-sim 에 `"token_type": "fleet_access"` 를 쓴다.

## 관련

- 이월 **A2** — 본 결정이 해소하는 항목 (#109 등재)
- ADR-025 — 이 채널의 페이로드 계약 (본 결정은 그 위의 접근 제어)
- TASK-136 — Solution JWT 발급/검증 (검증 대상 토큰의 출처)
- `interface_contract` §2.4 · §6.1 — 인증 전달 방식 (본 결정으로 구체화)
- #110 — 같은 소켓의 종료 처리(쓰기 전용 루프) 수정. 4401 종료가 그 위에 선다.
