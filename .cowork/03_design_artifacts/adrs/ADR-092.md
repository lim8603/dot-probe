# ADR-092 — 접속이 어떻게 실패하는지는 OS 가 아니라 우리 코드가 정한다

## ADR ID
`ADR-092`

## 제목
우리 서버가 바깥으로 여는 TCP 접속은 **어느 OS 에서든 같은 의미**로 실패한다. **거절은 즉시 실패(`refused`)**, **응답이 없으면 우리 코드가 1 초마다 다시 시도하다가 호출자의 연결 상한에서 `no_answer`** 로 끝난다. OS 커널의 SYN 재전송에 맡기지 않는다.

## 상태
**Accepted (#287)** — Master 방향 「OS 가 아니라 우리 코드가 정한다 · 어떤 OS 든 우리 기준으로 동작해야 현장 원인 특정이 쉽다 · 비교표로 가장 효율적인 기준」 → 초안 F 안 → Master 「ADR-092 도 같이 승인」.

## 날짜
2026-10-11

---

## 맥락

- **Windows 는 닫힌 포트로의 접속을 약 2 초 뒤에야 거절한다.** RST 를 받고도 SYN 을 다시 보내기 때문이다(재전송 횟수 = `TcpMaxConnectRetransmissions` 기본 2). Linux 는 RFC 793 대로 연결을 여는 중 RST 를 받으면 즉시 거절한다.
- 같은 차이가 응답 없음(SYN 유실 · 꺼진 호스트 · 버리는 방화벽)에서는 반대 방향으로 난다. 두 OS 가 서로 다른 재전송 표를 쓴다.
- 이 차이가 #287 에 Solution DB 스위트를 Windows 에서 9 배 느리게 했다(시험이 남긴 죽은 관제 11 개 × 2 초 × 저장마다 — 원인은 시험 격리로 고쳤다). 제품에서도 같은 일이 난다: Windows 현장 서버에서 관제 프로세스가 죽어 있으면 그 관제로 가는 호출마다 2 초를 기다린다.
- 현장 서버(Solution · 관제)는 Windows 가 주이고 로봇은 Linux 다(`dev_environment_guide.md` §3-2 현장 사실). **같은 장애가 OS 에 따라 다른 시간 · 다른 모양으로 보이면 현장 로그만으로 원인을 가르기 어렵다.**
- 우리 연결 상한은 호출자마다 이미 있다: 관제 접속 `FLEET_CONNECT_TIMEOUT` 3 s · 에이전트 접속 `CONTROL_TIMEOUT` 3 s · order-sim 3 s. 지금은 상한 안에서 몇 번 시도하는지를 OS 가 정한다.

### 실측 (#287 · 이 PC · Windows 11 · WSL2 Ubuntu 24.04)

| 상황 | Windows 기본 | Windows 재전송 0 회 | Windows 재전송 1 회 | Linux 기본 |
|---|---|---|---|---|
| 닫힌 로컬 포트(거절) | 2,039 – 2,064 ms | **0.1 – 15 ms** | 510 ms | **0 – 1.6 ms** |
| 응답 없는 호스트 | 21,045 ms | 1,002 ms | 3,009 ms | 40 s 이상(측정 상한 · `tcp_syn_retries` 6 ≈ 127 s) |

재전송 횟수는 Windows 소켓 옵션 `SIO_TCP_INITIAL_RTO`(`MaxSynRetransmissions`)로 접속마다 바꾼다. 패킷 단위의 SYN 시각은 캡처하지 않았다(관리자 권한 필요) — 위 숫자는 접속 하나의 전체 시간이다.

## 비교

기준 = 거절과 응답 없음이 **두 OS 에서 같은가** · 손실을 견디는가 · 원인을 가를 수 있는가 · 비용.

| 안 | 거절 (Win / Linux) | 응답 없음, 상한 3 s 안 (Win / Linux) | 두 OS 같음 | 손실 견딤 | 원인 구분 | 비용 |
|---|---|---|---|---|---|---|
| A. OS 기본(지금) | 2 s / 0 | 커널 재전송 · OS 마다 다른 표 | ✗ | OS 마다 다름 | ✗ Windows 에서 거절이 응답 없음처럼 보임 | 0 |
| B. Windows 재전송 0 회만 | 0 / 0 | 1 s 에 포기 · 다시 안 함 / 커널 재전송 | ✗(응답 없음에서 갈림) | **Windows 가 나빠짐** — SYN 하나 잃으면 실패 | 거절만 | Windows ioctl 한 곳 |
| C. Windows 재전송 1 회 | 0.5 s / 0 | OS 마다 다름 | ✗ | 지금과 비슷 | ✗ | Windows ioctl 한 곳 |
| D. 호스트 레지스트리 `TcpMaxConnectRetransmissions` | 설정마다 | 설정마다 | ✗ | 호스트 전체가 바뀜 | ✗ | 현장 IT 정책 · 우리 프로세스 밖 |
| E. 이중화 짝 동시 접속 | — | — | — | — | — | Master 기각 — 지정한 메인이 동작하길 기대한다 |
| **F. 우리 코드가 시도를 정한다(채택)** | **0 / 0** | **1 s 마다 · 상한까지(3 s = 세 번) / 같음** | **✓** | **세 번 · 지금 Windows 기본보다 많다** | **✓ `refused` ↔ `no_answer`** | Windows ioctl 한 곳 + 접속 함수 하나 + tonic 커넥터 |

F 가 가장 효율적인 이유: 비용은 B · C 와 같은 ioctl 한 곳에 접속 함수 하나를 더한 것뿐인데, 두 OS 를 같게 만드는 안은 F 하나다. B 는 거절만 맞추고 손실 견딤을 잃는다. D 는 우리 프로세스 밖이라 현장마다 다르다.

## 결정

### D1. 접속 하나의 의미
- **시도 하나** = SYN 한 번에 1 s. Windows 는 `SIO_TCP_INITIAL_RTO` 의 `MaxSynRetransmissions` = 재전송 없음으로 두면 시도가 스스로 1 s 에 끝난다(실측 1,002 ms). Linux 는 우리가 시도를 1 s 에 끊고 새 시도를 연다 — 커널의 첫 재전송과 같은 시각이다.
- **거절(RST) = 즉시 실패 `refused`.** 다시 시도하지 않는다 — 듣는 프로세스가 없다는 확정된 사실이다.
- **응답 없음 = 1 s 뒤 새 시도.** 호출자의 연결 상한까지 되풀이하고, 상한에 닿으면 `no_answer`.
- **한 이름의 주소 여럿 = 1 s 시도마다 함께 시도한다**(#288 · 리뷰 005 R2). 이름 하나가 `::1` · `127.0.0.1` 처럼 여러 주소로 풀리면, 응답 없는 주소 하나가 닿는 주소의 시간을 다 쓰지 못하게 같은 1 s 안에 모두 SYN 을 보낸다. 먼저 붙은 연결을 쓰고 나머지 시도는 닫는다. 모든 주소가 거절할 때만 `refused` 이다. D4 의 **메인 → 백업 순차**는 서로 다른 주소 둘의 선택이라 이 규칙과 별개다.
- **상한은 호출한 때부터 잰다 — 이름 조회도 그 안이다**(#288 · 리뷰 005 R1). 조회가 상한을 넘기면 `unresolved` 로 끝나고, 조회에 쓴 시간만큼 시도에 남는 시간이 줄어든다.
- 시도 간격 1 s = TCP 표준의 초기 재전송 시간(RFC 6298 · 초기 RTO 1 s). 커널이 첫 재전송을 보내는 시각과 같아서, 우리 시도가 표준 첫 재전송을 대신한다.
- 상한은 지금처럼 **호출자가** 정한다(관제 · 에이전트 · order-sim 3 s). 이 ADR 은 상한 값을 바꾸지 않는다. 연결 상한을 두지 않던 호출자(관제 인계 요청 · 에이전트 보고 · 받기)는 OS 에 맡겨 Windows 약 21 s · Linux 약 2 분이었다 → **20 s 하나**(`probe_tls::grpc::DEFAULT_CONNECT_TIMEOUT` · #287 구현 때 정함 · Windows 에 가깝다).

### D2. 실패 사유 낱말
- 접속 단계의 실패는 `refused` · `no_answer` 둘로 로그 · 오류 문구에 남긴다(그 뒤 TLS · gRPC 실패는 지금 문구 그대로).
- 현장에서 읽는 법: `refused` = 호스트는 살아 있고 그 프로세스가 없다 · `no_answer` = 호스트 · 네트워크 · 방화벽 쪽 · `unresolved` = 이름이 풀리지 않거나 이름 서비스(DNS)가 상한 안에 답하지 않았다(#288).

### D3. 자리
- **TCP 접속 함수 하나**(새 작은 크레이트 `core/probe-net`)가 D1 을 구현한다. Windows ioctl 은 그 크레이트의 한 함수에만 둔다 — 워크스페이스 `unsafe_code = "forbid"` 의 예외 방식은 `probe-system` · `probe-runtime` 선례(크레이트 단위 `deny` + 그 줄만 `allow`)를 따른다. 의존은 `tokio` · `socket2` · `windows-sys` 정도로 작게 둔다(로봇 · 에이전트도 쓴다).
- gRPC 는 `probe_tls::grpc` 의 엔드포인트가 이 함수를 커넥터로 쓴다 — 모든 gRPC 클라이언트(Solution → 관제 · 에이전트, order-sim → 관제, 에이전트 → Solution · 이웃)가 같은 결정을 따른다. 에이전트 접속 `sw_operations::connect_to` · 에이전트 `stage` · `peers` 처럼 엔드포인트를 따로 만드는 곳도 같은 함수로 모은다.
- 로봇의 꾸러미 받기(`bundle_fetch` · HTTPS)도 같은 함수를 쓴다 — 로봇 서버는 Pulse 몫이라 Pulse 에 넘긴다(#287).

### D4. 이중화 짝 = 순차 유지
- 짝의 주소 둘은 지금처럼 **메인 먼저, 그다음 백업**으로 시도한다(E 기각).
- D1 로 메인 프로세스가 죽었을 때의 비용은 2 s(Windows)에서 거의 0 이 된다. **남는 비용 = 메인 호스트가 꺼졌거나 네트워크가 끊겼을 때 상한 3 s** — 두 OS 공통 · 지금과 같다.

### D5. 진단용 탈출구
- 환경 변수 `PROBE_DIAL_OS_DEFAULT=1` 이면 D1 을 끄고 OS 기본 재전송으로 접속한다. 현장에서 「우리 시도 규칙 때문인가」를 가를 때만 쓴다. 기본값은 D1 이다 — **설치 옵션으로 두지 않는다**(현장마다 거동이 갈리면 이 ADR 의 목적과 어긋난다).

## 이 ADR 밖

- **DB 접속(sqlx)** — sqlx 0.8 에 소켓을 넘길 자리가 없어 OS 기본으로 남는다. Windows 에서 닫힌 DB 포트는 2 s 뒤 거절된다. 닿는 곳 = 관제 원장 DB 이중화의 주소 둘(TASK-193 R10a). 트리거 = DB 이중화 현장 배포(TASK-193 R9) 또는 sqlx 를 올릴 때(B94 와 같은 때).
- **로봇 MQTT(rumqttc)** — 로봇은 Linux 라 거절은 이미 즉시다. 응답 없음의 시도 간격만 커널 표(1 · 3 · 7 s …)를 따른다. rumqttc 에 소켓 훅이 없어 지금은 남긴다.
- 여러 대상에 차례로 보내기(리뷰 003 A4) — 리뷰 처리에서 따로 판단한다. 이 ADR 은 대상 하나의 접속만 정한다.
- 연결 상한 값 자체(3 s)를 바꾸는 일.

## 구현 (#287)

- `cb833c37` `core/probe-net` `dial`(Windows `SIO_TCP_INITIAL_RTO` · `unsafe` 한 곳) · 시험 = 거절 · `localhost` 이름 300 ms 안 · 연결 · TEST-NET-1 = 시도 3 회 · 상한 · `.invalid` = `unresolved` · 대조(OS 기본 = Windows 약 2 s · Linux 0).
- `bb3f14ca` `probe_tls::grpc::connect` · `connect_lazy`(tonic `connect_with_connector` — TLS · 엔드포인트 상한은 tonic 이 그대로 · 오류 문구에 원인 사슬) · gRPC 호출부 전부 이동(Solution · 에이전트 · 관제 · order-sim). 에이전트 mTLS 받기 스위트 통과. Windows 에서 죽은 에이전트에 일부러 접속하는 Solution 스위트 넷이 Linux 와 같아짐(`agent_enrollment` 8.4 → 1.5 s 등).
- 남은 것 = 로봇 `bundle_fetch`(Pulse) · 이 ADR 밖 셋(sqlx · MQTT · 여러 대상 = 리뷰 003 A4 는 `472d8cc8` 로 따로 처리).

## 결과

- 좋은 점: 같은 장애가 두 OS 에서 같은 시간 · 같은 낱말로 보인다. Windows 현장의 「프로세스 죽음」이 2 s 대신 즉시 드러나고, 짝의 백업으로 바로 넘어간다. 손실을 견디는 시도 수는 상한 3 s 안에서 지금 Windows 보다 많다.
- 비용: `unsafe` Windows 호출 한 곳 · 새 작은 크레이트 · tonic 커넥터. tonic 맞춤 커넥터 위에서 TLS 가 그대로 적용되는지 구현 첫 단계에서 확인한다(미확인).
- 검증: ① 닫힌 포트 → 두 OS 모두 100 ms 안에 `refused` ② 응답 없는 주소 → 상한에서 `no_answer` · 시도 간격 약 1 s(시도 수를 단언) ③ TLS(mTLS) 엔드포인트가 커넥터 위에서 그대로 붙는다 ④ `PROBE_DIAL_OS_DEFAULT=1` 이면 Windows 거절이 다시 약 2 s. Windows · WSL 둘 다에서 돌린다.

## 관련

- ADR-041(TLS · mTLS — 모든 gRPC 가 `probe_tls::grpc` 를 지난다) · ADR-082(이중화 짝 · 메인) · ADR-039(저장 뒤 재동기화)
- 근거 측정 = `session_2026-10-11_006.md` · knowledge_base 「Windows 는 닫힌 포트로의 접속을 약 2 s 뒤에야 거절한다」
