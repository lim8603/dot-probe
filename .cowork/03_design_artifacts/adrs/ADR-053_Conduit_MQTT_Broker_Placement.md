# ADR-053 — conduit MQTT 브로커 배치: Fleet 내장(rumqttd)이 기본, addr 한 줄로 이전

## ADR ID
`ADR-053`

## 제목
conduit MQTT 전송(ADR-052 §D6·B2)의 **브로커를 Fleet 프로세스에 내장(embedded `rumqttd`)** 하는 것을
MVP·기본 배치로 한다. 배치는 **코드가 아니라 config(broker addr)** 로 가르며, 별도 프로세스·외부 브로커로의
이전은 `broker_host:port` 만 바꾸면 된다 — 불변식은 **연결 방향 역전**(로봇·Fleet 이 나가서 브로커에 붙음).

## 상태
**Accepted (#164)** — 슬라이스 B(TASK-067). Master 결정(AskUserQuestion): 세 배치(내장/별도/외부) 중
**Fleet 내장**. 근거 = §D6 "한계비용 0"(rumqttd 임베더블) + #163 Master 답변("MQTT 서버 별도 운영 안 해도
됨"). 코드는 실 아웃오브프로세스 로봇이 임베디드 브로커를 통해 Fleet 과 왕복하는 것으로 실증.

## 날짜
2026-08-22

## 맥락

ADR-052 가 L0 를 교체 가능한 어댑터축으로 두고, §D6 이 프로덕션 전송 = **B(MQTT+protobuf)** 로 확정했다
(현장 사실: 폐쇄망·이동로봇 5G/Wi-Fi·Class B 서브넷 분기 → 로봇→브로커 연결이 IP 변동·서브넷·로밍에 투명).
#163(B2)이 그것을 코드로 실배선했으나 tracer 는 **인프로세스 임베디드 브로커 + loopback 로봇**이었다.
슬라이스 B 는 이를 **실 아웃오브프로세스 로봇**으로 올리며, 그러려면 브로커가 어디서 도느냐를 정해야 한다.

`rumqttd` 는 임베더블이라 세 배치가 전부 가능하고, **어댑터 코드는 어느 쪽이든 `broker_host:port` 만 본다**:

| 배치 | 장점 | 단점 |
|---|---|---|
| **A. Fleet 내장** (rumqttd 스레드) | 한계비용 0·한 프로세스·기동 단순 | Fleet 재시작 시 브로커도 재시작 → 로봇 MQTT 세션 끊김(로봇은 재접속) |
| B. 별도 프로세스 | Fleet 재시작과 무관하게 로봇이 브로커에 붙어 있음(재시작 복구 유리)·독립 스케일 | 프로세스 +1·오케스트레이션·모니터링 복잡 ↑ |
| C. 외부 브로커 재사용 | 운영 유연성 최대·브로커 코드 0 | 우리 통제 밖·현장 브로커 가용성/버전에 의존 |

## 결정

- **MVP·기본 = A(Fleet 내장)**. `rumqttd` 를 fleet 의 `serve` feature 정규 dep 로 승격(그동안 dev-dep,
  tracer 전용)하고, 임베디드 브로커를 **전용 스레드**에서 구동한다(리스너가 뜰 때까지 블록 후 어댑터 연결).
- **배치는 config 로 가른다** — 브로커 listen/connect addr 를 env 로. 내장을 끄고 addr 만 별도/외부 브로커로
  돌리면 B·C 로 이전(코드 무변경). 이 config-갈림이 결정을 **되돌리기 쉽게** 유지한다(ADR-052 정신). 단
  config-switch 는 **탈출구**이지 계획된 방향이 아니다 — 내장이 프로덕션 형상이다(아래 근거).
- **관제별 브로커 = 범위 강제 제한 (Master 근거, #173 재확인).** 내장이라 브로커는 **관제(Fleet) 프로세스마다
  1개**다. 한 건물에 관제가 여럿이면 각 관제가 자기 브로커를 들고 로봇은 자기 관제의 브로커에만 붙으므로,
  **관제 간(inter-fleet) 토픽 격리가 브로커 인스턴스 경계로 구조에서 확보된다** — 별도 ACL 이 필요 없다. 이는
  MVP 편의가 아니라 **의도된 프로덕션 배치**이며, 따라서 위 config-switch 는 탈출구로만 남는다. 남는 격리
  관심사는 **한 관제 안 로봇 대 로봇(intra-fleet)** 뿐이다(RSK-015 — rumqttd 0.20 은 접속 인증만, 토픽 ACL
  없음).
- **불변식 = 연결 방향 역전.** 누가 브로커든 Fleet·로봇 **둘 다 나가서 붙는다**(로봇이 서버가 아님) —
  gRPC(A 전송)와의 결정적 차이이자 로밍 로봇이 닿는 이유.
- **mTLS(ADR-041)는 배치와 직교.** 임베디드 브로커도 `verify-client-cert` 로 클라 인증서를 요구할 수 있고
  (rumqttd feature — 끄면 무집행, 메모리 `mqtt-conduit-rumqtt-gotchas`), 어댑터·로봇은 `connect_mtls`/
  `serve_mtls` 로 제시. MVP tracer 는 평문부터, mTLS 는 tracer 로 이미 증명됨(#163).

## 결과

- fleet-serve 가 `CONDUIT_MQTT_LISTEN` 이 있으면 임베디드 브로커를 띄우고, `CONDUIT_MQTT_ROBOTS`(uuid 목록)
  각각에 `MqttConduitAdapter::connect` 로 붙어 `RobotSession` 으로 등록(StubAdapter seam 미러). 없으면 무동작
  (기본 = 인프로세스 stub 로봇만, 회귀 0).
- 신규 `conduit-robot` 바이너리 = 실 아웃오브프로세스 로봇(`MqttConduitRobot::serve`) — 브로커에 붙어 배차를
  받고 accept/reject ack + `executing_task` 보고.
- **재시작 복구 상호작용(ADR-051) — 실증됨 (#164)**: 내장 배치에서 Fleet 재시작 = 브로커 재시작 = 로봇
  MQTT 세션 끊김. **로봇이 브로커에 끈질기게 (재)연결**하므로(rumqttc 자동 재연결 + `ConnAck` 훅) Fleet 이
  돌아오면 로봇이 재접속해 상태를 **retained** 로 재발행하고, Fleet 이 다시 태스크를 준다 — **"로봇은 켜둔 채
  Fleet 만 껐다 켜도 동일 결과"**(Master 요구). 검증: 로봇 상시 기동 → Fleet#1 작업 할당 → Fleet 만 재시작 →
  로봇 재연결 → Fleet#2 재-작업할당. **최소 로봇은 재연결 시 idle 로 재announce** 한다(실구동 안 함) — 그래야
  옛 태스크를 모르는 새 Fleet 이 재-할당한다. **구동 로봇의 mid-task 복구**(로봇이 `executing_task` 를 계속
  들고 Fleet 이 영속에서 바인딩 재구성)는 **Fleet 영속 = TASK-170** 의 몫이다(이 슬라이스 밖). 즉 브로커 배치
  선택(내장)이 재시작 복구를 막지 않는다 — 로봇 재연결이 흡수한다.
- **상태는 retained**: 로봇의 idle/executing 보고는 retain=true. 로봇·Fleet 어댑터 중 **누가 먼저 붙든**
  나중에 구독하는 쪽이 마지막 상태를 받는다(state = last-known). 비-retain 이면 초기 상태가 늦게 구독한 쪽에
  유실돼 로봇이 스케줄 불가로 남는다(#164 실측).
- **후속 후보**: 배치 B/C 실증(현장 도래 시) · TASK-170 mid-task 영속 복구 배선 · **intra-fleet 로봇별 토픽
  격리** — rumqttd 0.20 은 접속 인증(client_id/username/password)만 제공하고 SUBSCRIBE/PUBLISH 를 토픽으로
  검사하지 않으며 mTLS 인증서 CN 을 auth 훅에 넘기지 않는다(#173 실사). inter-fleet 는 관제별 브로커로 이미
  격리되므로 잔여는 한 관제 안 로봇 대 로봇뿐이고, 필요해질 때 경로 = **ADR-058 로봇별 신원(ZTP 인증서에
  robot_id) + 내장 rumqttd 인가 훅**이다(외부 ACL 브로커 교체가 아님 — 내장·무게이트웨이 결정과 ADR-058 의
  emqx 기각을 유지한다). VDA5050 도 인가를 프로토콜이 아니라 브로커에 위임하므로 동일 경로다. RSK-015 · QoS
  정책 · 브로커 관측(연결 로봇 수·처리량).

## 관련
ADR-052(conduit L0 축·§D6 전송 B) · ADR-041(전송 보안 mTLS) · ADR-051(재시작 복구) · TASK-067(실3프로세스)
· TASK-171(conduit Phase 2) · 메모리 `mqtt-conduit-rumqtt-gotchas`.
