# ADR-057 — 서비스 리스너 포트를 Windows ephemeral 범위 밑으로 이전 (F1 종결)

## ADR ID
`ADR-057`

## 제목
스택이 바인드하는 모든 실 리스너 포트를 Windows 동적/ephemeral 범위(49152–65535) **밖(49152 미만)** 으로
이전한다. Fleet gRPC `51061→41061`, order-sim `51071/51081/51091→41071/41081/41091` 을 새 기본값으로 삼아,
OS 가 그 포트를 아웃바운드 source 로 훔치거나 WinNAT/Hyper-V 예약이 덮어 bind 가 `WSAEADDRINUSE`·`WSAEACCES`
로 실패하는 F1 부류 위험을 구조적으로 제거한다.

## 상태
**Accepted (#173)** — Master 결정(AskUserQuestion): 유보돼 있던 "서비스 포트 전역 이전"을 지금 착수. 근거 =
#173 verify-by-running 에서 F1 이 order-sim 만이 아니라 **Fleet 의 하드코딩 gRPC 포트 51061 까지** 물어
fleet-serve 가 기동 즉시 크래시함을 실측(아래 맥락). TASK-067 §F1 의 "리포 전역 기본 변경이라 유보" 항목을 종결한다.

## 날짜
2026-08-29

## 맥락

TASK-067 §F1 은 order-sim 기본 포트(51071/51081/51091)와 Fleet gRPC(51061)가 전부 Windows 동적/ephemeral
범위(49152–65535) 안이라, 머신의 아무 아웃바운드 연결이 그 포트를 source 로 배정받으면 이후 리스너 bind 가
`WSAEADDRINUSE(10048)` 로 실패한다고 기록했다(#164 에서 51071 실발생). 그때 완화는 **order-sim 만** 범위 밑
(41071/81/91)으로 옮기는 것이었고, Fleet 은 51061 을 유지했다 — 기본값이 콘솔·문서·order-sim 다이얼 대상에
박혀 있어 전역 변경이 커서 유보했다.

#173 이 그 유보의 대가를 실측했다. `run-local-stack.ps1 -Conduit -Alarm` 실기동에서 **브로커·conduit 배선은
정상 관통**(fleet 로그: `127.0.0.1:1883` 리스닝, conduit 로봇 등록·토픽 구독)했으나, fleet-serve 가 gRPC
`51061` bind 에서 **`WSAEACCES(10013)`** 로 즉시 크래시했다. 원인은 `netsh int ipv4 show excludedportrange
tcp` 가 보여 준 **50997–51096 excluded 범위**(Docker/Hyper-V WinNAT 동적 예약) 안에 51061 이 든 것이다. 즉
F1 은 `WSAEADDRINUSE`(source 포트 절도) 한 갈래만이 아니라 **`WSAEACCES`(OS 예약 범위 충돌)** 갈래로도 나며,
후자는 **Fleet 의 하드코딩 상수 포트**([serve.rs](../../../servers/fleet/src/bin/serve.rs) `GRPC_ADDR`)를
직접 때린다. conduit 전용 문제가 아니다 — 기본 order-sim 스택도 같은 51061 을 써서 이 환경에선 어느 모드든
크래시한다.

핵심 관찰: **49152 미만 포트는 Windows 동적 범위 밖이라 source 절도·WinNAT 예약 어느 쪽에도 안 걸린다.**
order-sim 을 41071/81/91 로 옮긴 #164 완화가 이미 그 원리로 작동했다 — 남은 일은 그 원리를 **Fleet 포트까지,
그리고 기본값 자체까지** 확장하는 것이다.

## 결정

- **범위 밖 새 기본값을 확정한다** (41xxx 대역, #164 order-sim 완화와 한 가족):

  | 서비스 | 표면 | 옛 포트 | 새 포트 |
  |---|---|---|---|
  | Fleet | gRPC (`FleetService`/`OrderService`) | 51061 | **41061** |
  | Fleet | WebSocket | 8081 | 8081 (범위 밖, 유지) |
  | order-sim | HTTP `/state` | 51071 | **41071** |
  | order-sim | gRPC (`SyncSimulation`) | 51081 | **41081** |
  | order-sim | peer ("safe to stop?") | 51091 | **41091** |
  | Solution | HTTP · agent · fleet-signal | 8080 · 47420 · 47421 | 유지 (범위 밖) |

- **바이너리 기본 상수를 새 값으로 바꾼다** — env 오버라이드가 아니라 기본값 자체를 옮긴다. 그래야 스크립트
  없이 맨손으로 서버를 띄워도 F1 을 안 밟는다. `run-local-stack.ps1` 이 그동안 order-sim 에 걸던 명시적
  오버라이드(41071/81/91)는 이제 기본값과 같아져 불필요해지므로 걷어낸다.
- **참조하는 모든 곳을 함께 옮긴다** — order-sim 의 Fleet 다이얼 기본값(`DEFAULT_FLEET_URL`), 콘솔의
  `VITE_ORDER_SIM_URL` 기본값·`.env.example`, deploy README, 각 서버 문서 주석. 선언과 효과가 어긋나지 않게
  실사 grep 으로 전수 대조한다(메모리 `declared-is-not-effective`).
- **범위 밖으로 두는 것들은 건드리지 않는다** — WS 8081, Solution 8080/47420/47421 은 이미 49152 미만이다.
- **테스트 픽스처는 대상이 아니다** — agent 의 `#[cfg(test)]` 안 `peer_port: 51091`(install/manifest/
  peers/supervise)은 실 리스너가 아니라 자기완결 샘플값이라 옮기지 않는다(무영향 churn 회피, 메모리
  `revert-criterion-is-content-not-authorship`). conduit gRPC 루프백 예시 `50051`(문서 주석)도 스택
  리스너가 아니라 범위 밖 논의다 — 후속에서 다룬다.

## 결과

- fleet-serve 가 41061 에서 gRPC 를 연다 — 41061 은 excluded 범위 밖이라 `WSAEACCES`/`WSAEADDRINUSE` 를 안
  밟는다. conduit 라운드트립(브로커·로봇 왕복)과 order-sim gRPC 왕복이 실기동에서 완주 가능해진다.
- `run-local-stack.ps1` 의 order-sim 포트 오버라이드가 사라지고, F1 완화 NOTE 는 "이전 완료"로 갱신된다.
- 콘솔은 `VITE_ORDER_SIM_URL` 기본값이 41071 로 바뀌므로, order-sim `/state` 를 별도 설정 없이 다시 읽는다.
- **후속 후보**: conduit gRPC 루프백 tracer 의 예시 포트(50051)도 49152 밑으로 옮길지(dev/test 전용이라
  우선순위 낮음) · Linux/macOS 에는 이 예약 충돌이 없으므로 크로스 OS 에서 포트 변경 회귀만 CI 로 확인
  (리셋 후) · README·콘솔 기본값 변경이 다른 개발자 환경 문서와 어긋나지 않는지 점검.

## 관련
TASK-067 §F1(실3프로세스 실기동·완화 이력) · 메모리 `windows-ephemeral-port-collision` ·
ADR-053(conduit 브로커 배치 — 이 실기동의 무대) · ADR-041(mTLS — 전송 보안, 포트와 직교).
