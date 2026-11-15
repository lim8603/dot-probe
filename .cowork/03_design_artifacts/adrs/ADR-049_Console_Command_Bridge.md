# ADR-049 — 콘솔 명령은 Fleet 의 브라우저 표면에 REST 로 얹는다

## ADR ID
`ADR-049`

## 제목
관제 콘솔(브라우저)이 Fleet 에 **명령**(첫 소비자 = SW 업데이트 주문 제출)을 내는 길을, **Fleet 의 브라우저-대면 axum 표면(`ws_router`)에 `POST` 라우트를 얹어** 세운다. Solution 프록시도, gRPC-web 게이트웨이도 아니다. 명령의 출처는 `OrderSource::Console`(B27)로 원장에 남고, 전송 보안은 `/ws` 와 **하나의 TLS 결정**을 공유한다(ADR-041).

## 상태
**Accepted (#157)** — Master 결정(브리지 = Fleet HTTP 직결 · 범위 = 한 슬라이스). 실행 완료(`POST /orders` · `OrderSource::Console` · 실 브라우저 E2E 6/6). 구현 상세 = [design_decisions_sw_update_order.md §11](../design_notes/design_decisions_sw_update_order.md).

## 날짜
2026-08-14

---

## ADR 필요성 판단

- [x] **제약**: 콘솔은 Fleet 에서 **읽기만** 했다(`/ws`·`/rewind`). 모든 명령은 gRPC 이고 **브라우저는 gRPC 에 못 닿는다**(#122 실사). B33 이 *"라이브 오더 수동 발행 = 관제 화면"* 을 **ADR 후보**로 예고했고, 이 ADR 이 그 자리다.
- [x] **번복 방지**: *"왜 Solution `/api/v1`(콘솔의 CRUD 표면)이 아니라 Fleet 에 직결했나"* 를 반드시 묻는다. 답 = **명령의 접수·admit·거부가 Fleet 의 일**이고, 거부가 동기로 돌아와야 다이얼로그가 제자리에서 보여 준다(한 홉 더 두면 Solution 이 Fleet 의 판정을 중계할 뿐이다).
- [x] **경계**: **실 mTLS 핸드셰이크·다중프로세스 실기동**은 이 ADR 밖(④-c 와 같은 게이트). 나머지 콘솔 명령(주문 취소·미션 추가·로봇 일괄 제어)은 이 패턴을 **따르되** 각자 계약이 설 때 온다.
- [x] **계약**: `SubmitOrderRequest` 는 무변(gRPC 전선은 #155 에 이미 섰다) — 새 건 **브라우저-대면 `POST /orders` 표면 + `OrderSource::Console` 어휘**뿐.

---

## Context (맥락)

**① 「전선까지 서 있다」는 반쪽이었다.** SW 업데이트 주문의 gRPC 전선(`SubmitOrderRequest.kind/release_id/robots`)은 #155 에 섰지만, `SubmitOrder` 는 **Fleet gRPC 전용**이다. Fleet HTTP 는 `/ws`·`/rewind` **읽기 셋뿐**, Solution `fleet_client` 에도 `submit_order` 가 없다. `OperationsPanel` 이 이미 *"명령은 전부 gRPC 라 브라우저가 닿지 못한다(#122)"* 로 [+ 주문 추가]를 비활성으로 뒀다. **없던 것은 다이얼로그가 아니라 다이얼로그 + 브라우저→Fleet 명령 경로**다.

**② 이미 예고된 부채였다.** B33(관제 수동 발행 = ADR 후보) · B27(`OrderSource` 에 관제/사람 계층 없음 — Mes/Wms/OrderSim 뿐) · B11([+ 주문 추가] 버튼).

**③ 브라우저 표면은 이미 TLS-aware 다.** Fleet 의 `ws_router`(`/ws`+`/rewind`)는 gRPC 와 **하나의 TLS 결정**으로 서빙된다(ADR-041 *"한쪽만 암호화 = 이름뿐"*). 재료 있으면 WSS/HTTPS, 없으면 평문+*"must not ship"* 경고. 브라우저 표면은 client-cert 를 요구하지 않고 토큰으로 인증한다(ADR-029).

---

## Decision (결정)

**D1 — 브리지는 Fleet 의 `ws_router` 에 `POST /orders` 로 얹는다.** Solution 프록시(한 홉 추가 + 판정 중계) · gRPC-web 게이트웨이(새 인프라) 기각. 콘솔이 이미 Fleet 직결(WS)이고, Fleet 이 주문의 주인이다.

**D2 — HTTPS/WSS 는 상속한다.** 같은 `ws_router` 라 `/ws` 가 WSS 일 때 `POST /orders` 도 자동 HTTPS(ADR-041 한 TLS 결정). 클라이언트는 `FLEET_WS_URL` 하나에서 ws·rewind·orders 스킴을 함께 파생한다. **별도로 지을 HTTPS 없음.**

**D3 — 인증은 bearer 토큰**(ADR-029) — `/ws`·`/rewind` 와 같은 규칙. 브라우저 표면은 client-cert 를 안 받는다(그건 server-to-server gRPC 표면의 몫).

**D4 — 명령은 `ServerCommand` Actor 채널로 코어에 넣고 admit 을 동기 반환**한다(#156 loopback 패턴). 그래서 다이얼로그가 거부(UnknownRobot·NoServicePoint)를 **제자리에서** 보여 준다. 거부는 `200 + accepted:false`(잘못된 요청이 아니라 세계의 판정 ADR-034) · 누락(wire)만 `400`.

**D5 — 출처는 `OrderSource::Console`**(B27). 콘솔은 upstream 어댑터(pull 모델의 host)가 아니라 **직접 명령 경로**라 `HostSystem::Console` 은 불필요하고, admit 본문(`process_order`)을 host-drain 과 **한 벌**로 공유하되(#146) 출처만 Console 로 스탬프한다. 원장이 콘솔 주문을 upstream 으로 세탁하지 않는다(TASK-161 클래스).

---

## Consequences (결과)

**좋아지는 것** — 콘솔이 처음으로 Fleet 에 명령을 낸다(B33 실물). 명령 표면·인증·TLS 가 읽기 표면과 한 몸이라 새로 지을 것이 최소다. admit 이 동기라 UX 가 즉각적이다.

**대가 / 경계** — Fleet HTTP 가 읽기 전용에서 **명령 표면으로 확장**됐다(의도된 결정). **실 mTLS·다중프로세스 실기동은 이월**(④-c 게이트) — E2E 는 Fleet(WS·`/orders`)·releases 를 mock 한다. **per-robot 거부 상세**는 서버 admit 이 단일 사유만 줘 주문 단위(후속).

**따라오는 것** — 다음 콘솔 명령(주문 취소·미션 추가·로봇 제어)은 이 패턴(`ws_router` 의 명령 라우트 + `ServerCommand` + 동기 판정 + 적절한 `OrderSource`/출처)을 따른다. 각자 계약이 설 때 온다.
