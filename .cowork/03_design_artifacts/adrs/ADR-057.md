# ADR-057 — 서비스 리스너 포트를 전 OS 동적 범위 밑으로 이전 (F1 종결)

## ADR ID
`ADR-057`

## 제목
스택이 바인드하는 모든 실 리스너 포트를 **어느 OS 의 동적/ephemeral 범위에도 들지 않도록 32768 미만**으로
이전한다(Linux 32768–60999·Windows/macOS 49152–65535 를 한꺼번에 벗어난다). Fleet gRPC `51061→21061`,
order-sim `51071/81/91→21071/81/91`, Solution agent-reporting `47420→27420`·fleet-signal `47421→27421`,
agent discovery `47411→27411`·control `47412→27412` 를 새 기본값으로 삼아, OS 가 그 포트를 아웃바운드 source 로
훔치거나 WinNAT/Hyper-V 예약이 덮어 bind 가 `WSAEADDRINUSE`·`WSAEACCES` 로 실패하는 F1 부류 위험을 구조적으로
제거한다.

## 상태
**Accepted (#173)** — Master 결정(AskUserQuestion): 유보돼 있던 "서비스 포트 전역 이전"을 착수. 근거 =
#173 verify-by-running 에서 F1 이 order-sim 만이 아니라 **Fleet 의 하드코딩 gRPC 포트 51061 까지** 물어
fleet-serve 가 기동 즉시 크래시함을 실측(아래 맥락). TASK-067 §F1 의 "리포 전역 기본 변경이라 유보" 항목을 종결한다.

> **세션 내 정정**: 이 ADR 은 처음 41xxx(49152 밑, Windows/macOS 범위만 회피)로 잡았으나, Master 가 "Linux 도
> 포함"을 지시해 **32768 밑(전 OS)** 으로 다시 내렸다 — 41061/41071… 은 Linux 기본 ephemeral(32768–60999)
> 안에 여전히 들기 때문이다. 최종값이 21xxx/27xxx 다.

## 날짜
2026-08-29

## 맥락

TASK-067 §F1 은 order-sim 기본 포트(51071/51081/51091)와 Fleet gRPC(51061)가 전부 Windows 동적/ephemeral
범위 안이라, 머신의 아무 아웃바운드 연결이 그 포트를 source 로 배정받으면 이후 리스너 bind 가
`WSAEADDRINUSE(10048)` 로 실패한다고 기록했다(#164 51071 실발생). 그때 완화는 **order-sim 만** 범위 밑으로
옮기는 것이었고, 그나마 **Windows 전용 스크립트**(`run-local-stack.ps1`)의 env 오버라이드였다 — 바이너리
기본 상수는 51xxx 그대로였다.

#173 이 그 유보의 대가를 실측했다. `run-local-stack.ps1 -Conduit -Alarm` 실기동에서 **브로커·conduit 배선은
정상 관통**했으나, fleet-serve 가 gRPC `51061` bind 에서 **`WSAEACCES(10013)`** 로 즉시 크래시했다. 원인은
`netsh int ipv4 show excludedportrange tcp` 가 보여 준 **50997–51096 excluded 범위**(Docker/Hyper-V WinNAT
동적 예약) 안에 51061 이 든 것이다. 즉 F1 은 `WSAEADDRINUSE`(source 절도) 한 갈래만이 아니라 **`WSAEACCES`
(OS 예약 범위 충돌)** 갈래로도 나며, 후자는 **Fleet 의 하드코딩 상수 포트**([serve.rs](../../../servers/fleet/src/bin/serve.rs)
`GRPC_ADDR`)를 직접 때린다. conduit 전용 문제가 아니다 — 기본 order-sim 스택도 같은 51061 을 써서 이 환경에선
어느 모드든 크래시한다.

**동적 범위의 하한은 OS 마다 다르다**: Windows/macOS 는 IANA 기본 49152, **Linux 는 32768**(`/proc/sys/net/
ipv4/ip_local_port_range` 기본 32768–60999). 세 OS 를 모두 벗어나려면 **32768 밑**이어야 한다. 처음 고른
41xxx 는 49152 밑이라 Windows/macOS 는 벗어나지만 **Linux 범위 안에는 여전히 든다** — Master 지시로 32768
밑(21xxx/27xxx)까지 내렸다.

## 결정

- **32768 밑 새 기본값을 확정한다** (전 OS 동적 범위 밖):

  | 서비스 | 표면 | 옛 포트 | 새 포트 |
  |---|---|---|---|
  | Fleet | gRPC (`FleetService`/`OrderService`) | 51061 | **21061** |
  | Fleet | WebSocket | 8081 | 8081 (범위 밖, 유지) |
  | order-sim | HTTP `/state` | 51071 | **21071** |
  | order-sim | gRPC (`SyncSimulation`) | 51081 | **21081** |
  | order-sim | peer ("safe to stop?") | 51091 | **21091** |
  | Solution | agent-reporting 인바운드 | 47420 | **27420** |
  | Solution | fleet-signal | 47421 | **27421** |
  | agent | discovery (UDP ~~mDNS~~ 질의 · #350 정정 — mDNS 광고는 이 포트가 아니라 별도 경로 · `servers/agent/src/bin/serve.rs` `PROBE_AGENT_DISCOVERY_PORT`) | 47411 | **27411** |
  | agent | control (gRPC) | 47412 | **27412** |
  | Solution | HTTP (axum) | 8080 | 8080 (범위 밖, 유지) |

- **바이너리 기본 상수를 새 값으로 바꾼다** — env 오버라이드가 아니라 기본값 자체를 옮긴다. 그래야 스크립트
  없이, 어느 OS 에서 맨손으로 서버를 띄워도 F1 을 안 밟는다. `run-local-stack.ps1` 이 그동안 order-sim 에 걸던
  명시적 오버라이드(41071/81/91)는 이제 기본값과 같아져 걷어낸다.
- **다이얼러와 리스너를 함께 옮긴다** — order-sim 의 Fleet 다이얼 기본값(`DEFAULT_FLEET_URL`=21061)·agent 의
  Solution 리포트 다이얼(`DEFAULT_REPORT_URL`=27420)·콘솔 `VITE_ORDER_SIM_URL`(21071)·`.env.example`·deploy
  README·각 서버 문서 주석·examples 의 CLI 예시(27412). 선언과 효과가 어긋나지 않게 실사 grep 으로 전수 대조한다
  (메모리 `declared-is-not-effective`).
- **범위 밖으로 두는 것들은 건드리지 않는다** — WS 8081, Solution HTTP 8080 은 이미 32768 미만이다. MQTT 브로커
  1883·데이터 티어(5432/6379/8086/3000)도 마찬가지.
- **테스트 픽스처·예시 데이터는 대상이 아니다** — agent 의 `#[cfg(test)]` 안 `control_port`/`peer_port` 리터럴
  (`47412`·`51091`, install/manifest/net/mdns/identity/discovery/entities)은 실 리스너가 아니라 자기완결 샘플
  값이라 옮기지 않는다(무영향 churn 회피, 메모리 `revert-criterion-is-content-not-authorship`). 단 `examples/`
  의 **사용자 제시 CLI 예시**(control 포트로 접속)는 실 default 를 반영해 27412 로 갱신했다. conduit gRPC
  루프백 예시(`50051→20051`, 문서 주석)도 정합을 위해 함께 내렸다.

## 결과

- fleet-serve 가 21061 에서 gRPC 를 연다 — 어느 OS 의 동적 범위에도 없어 `WSAEACCES`/`WSAEADDRINUSE` 를 안
  밟는다. conduit 라운드트립·order-sim gRPC 왕복이 실기동에서 완주한다.
- `run-local-stack.ps1` 의 order-sim 포트 오버라이드가 사라지고, F1 노트는 "전 OS 이전 완료"로 갱신된다.
- 콘솔은 `VITE_ORDER_SIM_URL` 기본값이 21071 로 바뀌므로, order-sim `/state` 를 별도 설정 없이 다시 읽는다.
- **검증(#173, verify-by-running)**: `-Conduit -Alarm`·`-Conduit`·기본 `-Plaintext` 세 기동 모두 fleet 크래시
  소멸(gRPC 21061 배너) · conduit navigate 디스패치 MQTT 왕복 · E-stop 알람 Fleet `alarms[]` 관통 · 기본 주문
  왕복 OrderCompleted · 크레이트 테스트 0 fail.
- **후속 후보**: Linux/macOS 크로스 OS 에서 포트 변경 회귀를 CI 로 확인(리셋 후) · agent 테스트 픽스처의 옛 포트
  리터럴을 언젠가 정리할지(무영향이라 우선순위 낮음).

## 관련
TASK-067 §F1(실3프로세스 실기동·완화 이력) · 메모리 `windows-ephemeral-port-collision` ·
ADR-053(conduit 브로커 배치 — 이 실기동의 무대) · ADR-041(mTLS — 전송 보안, 포트와 직교).
