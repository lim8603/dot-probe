# PIO 모듈 요구사항

로봇이 설비(컨베이어 포트 · 로드 포트 · 충전기 · 문)와 짐을 주고받거나 통과할 때 신호를 맞추는 PIO 모듈(광 · 무선 병렬 I/O)이 갖춰야 하는 것과 로봇 SW 에 내 주어야 하는 것을 정리한 문서다. PIO 모듈 선정 · 구매 · 설비 쪽과의 연동 때 이 문서를 기준으로 삼는다.

PIO 모듈은 **선 8 개를 내보내고 상대의 선 8 개를 읽어 오는 일**만 한다. 어느 선이 무슨 뜻인지, 다음 단계가 무엇인지, 얼마나 기다리면 실패인지는 모듈이 아니라 **로봇의 핸드셰이크 실행기**가 설비 포트의 규약(E84 · 사내 규약)을 읽고 정한다(ADR-085). 그래서 이 문서는 모듈에 요구하는 것을 선 · 링크 · 시간으로 좁히고, 규약은 데이터로 둔다. 기준 코드 = `ports/probe-device/src/pio/`(`PioPort` · `PioPeer` · `PioSample` · `PioLink`) · `core/probe-runtime/src/pio_binding.rs` · `core/probe-handshake/` · `servers/robot/src/port_work.rs`.

> **잠정** — 시간 값은 대표 제품 사양에서 옮겼고, SEMI E84 의 시간 초과 기본값은 원문(유료 · E84-0823)으로 확인하지 못했다. 첫 실물 모듈 · 첫 설비 연동 때 공급사 사양서 · 설비 쪽 규약서와 대조해 확정한다. 대표 제품 비교 = [representative_devices_survey.md](representative_devices_survey.md) §3.5.

---

## 1. 구성: 모듈 하나 = 상대 하나와 선 8 + 8

| 매체 | 상대를 고르는 법 | 대표 | 맞는 곳 |
|---|---|---|---|
| 광(IR) | **마주 선 수광기가 곧 상대** — 주소가 없다 | Hokuyo DMS 계열(8 bit 병렬 · 반이중 · SEMI E84 대응) | 반도체 · 디스플레이 공장의 E84 사실상 표준 · 도킹 위치가 정밀한 곳 |
| 무선(RF) | **주소(모듈 id · 채널)** 로 고른다 | 점대점 무선 I/O(Banner DX80 등) · 제조사 무선 PIO | 마주 서기 어려운 설비 · 문 · 엘리베이터 · 충전기 |

- 로봇은 모듈을 **여러 개** 달 수 있다(앞 · 뒤 · 이재 방향마다). 어느 모듈이 어느 설비 포트를 맡는지는 로봇 설정이다(`PioPort` 계약).
- 선 8 + 8 은 E84 의 신호 수와 같다(로봇 → 설비 8 · 설비 → 로봇 8). 충전기 · 문도 같은 8 선 안에서 규약만 다르다(`SimCharger` · `SimDoor`).
- 문 · 엘리베이터는 설비 쪽 원격 I/O 를 관제가 다루는 편이 맞는 경우가 많다 — 로봇 PIO 로 할지는 현장마다 정한다(S0 §3.5).

## 2. 안전 쪽 기본값

| 상황 | 로봇이 하는 일 | 근거 |
|---|---|---|
| 짐이 움직이는 동안 링크가 끊기거나 모듈이 멎음 | **그 자리에서 선다**(`PIO_TRANSFER_FAULT` · Emergency · 리셋 필요) | 안전 스레드가 자기 주기로 본다(`raise_transfer_fault`) — 반쯤 넘어간 짐을 설비가 모르는 채로 두지 않는다 |
| 상대를 바꿈 · 상대 없음 | 출력을 **모두 0 으로** 내린 뒤 새 상대에게 | 한 설비에 올린 신호가 다음 설비에 닿지 않는다 · 광 모듈은 상대 없이 아무 수광기에나 신호를 쏘지 않는다(`PioPort` 계약) |
| 단계 시간 초과 | 그 단계의 시간 초과 알람 · 진입 노드에서 모든 선을 내린다 | `PIO_TIMEOUT_RECEIVE_00`– · 규약의 `timeout_ms` |
| 설비의 오류 신호(E84 의 ES 등) | 핸드셰이크가 바로 실패 | 규약의 `error` 역할 |
| 로봇 비상정지 | 로봇의 오류 신호를 올린다 | 규약의 `robot_error` 역할 |

- PIO 는 **안전 장치가 아니다.** 설비 안에서 사람을 지키는 것은 설비 쪽 안전 장치(라이트 커튼 · 인터록)이고, 로봇의 최종 방어선은 스캐너 · 안전 컨트롤러다(S1 · S4). PIO 는 「짐을 주고받아도 되는가」를 맞추는 신호다.

## 3. 필수 항목 (없으면 그 모듈은 쓸 수 없다)

| 항목 | 요구 | 로봇이 쓰는 곳 |
|---|---|---|
| 선 수 | 출력 8 · 입력 8 이상 · **선 수준 그대로**(반전은 규약이 한다) | `set_outputs` · `PioSample.inputs`(bit 0 = 선 0) |
| **링크 신호** | 상대와 통신이 되는지 모듈이 알려 준다 — 광 = 수광 신호(Hokuyo 의 GO) · 무선 = 페어링 · 수신 상태 | `PioLink::Connected` · 짐이 움직이는 동안 끊기면 정지(§2) |
| 끊기면 입력 0 | 링크가 끊긴 동안 입력을 0 으로 낸다(마지막 값을 들고 있지 않는다) | `PioPort` 계약 「연결 안 되면 입력은 0」 |
| 송신 끄기 | 상대 없음일 때 모듈이 신호를 내보내지 않는다 — 광 = SELECT 끄기 · 무선 = 연결 끊기 | `select_peer(None)` |
| 무선: 주소 바꾸기 | 로봇 SW 가 **실행 중에 상대 주소를 바꿀** 수 있다(명령 · 문서) | 설비 포트마다 주소가 다르다(`PioAddress` · 최대 16 바이트 · 뜻은 드라이버가 읽음) |
| 상태 보고 | 1 s 안에 반드시 한 번 | `PIO_DEVICE_COMM_LOSS` |
| 설비 쪽과 짝 | 설비 쪽 모듈과 **같은 제품군**이거나 호환이 확인된 것 | 광 · 무선 모두 같은 제조사끼리만 확실히 맞는다 |

## 4. 권장 항목 (있으면 기능이 늘어난다)

| 항목 | 있으면 | 없으면 |
|---|---|---|
| 선 상태 로그(모듈 안 기록) | 설비와 다툼이 생겼을 때 선 이력을 대조한다 | 로봇 SW 로그만 |
| 전송 시간이 짧은 형(Hokuyo DMH = 7 ms) | 단계가 빨리 넘어간다 | 단계마다 전송 시간이 더해진다 |
| 무선: 채널 · 간섭 진단 | 끊김 원인을 가른다 | 끊김만 안다 |
| 진단 출력(광량 · 정렬) | 도킹 정렬 불량을 미리 안다 | 링크가 안 될 때 처음 안다 |

## 5. 시간 (로봇이 기대하는 값)

| 값 | 기본 | 뜻 · 장치에 요구하는 것 |
|---|---|---|
| 선 전송 시간(한쪽 출력 → 상대 입력) | **100 ms 이하**(Hokuyo DMS-GB1-V = 40 ms 이하 · 옛 병렬형 안내 = 100 ms + 순서 제어) | 규약 단계 시간 초과(초 단위)보다 한참 짧아야 한다 |
| 링크가 서는 시간(광 = 마주 선 뒤 · 무선 = 주소를 바꾼 뒤) | 공급사 값 · 무선은 첫 단계 시간 초과 안 | 상대를 고른 직후의 표본은 아직 앞 설비의 것일 수 있다 — 런타임은 쓰기 차례로 가른다(ADR-108) |
| 단계 시간 초과 | 규약 데이터(`timeout_ms`) · E84 예 = TA1 – TA3 2 s · TP1 – TP5 2 · 2 · 60 · 60 · 2 s(시험 도구의 한 설정 · 표준 기본값은 원문 대조 전) | 모듈이 아니라 규약이 정한다 |
| 통신 끊김 판정 | 1 s | `DEVICE_STALE_MS` |

## 6. 지금 포트 계약과 어긋나는 자리

| # | 자리 | 실물 | 지금 | 갈 곳 |
|---|---|---|---|---|
| ① | 선 8 + 8 | E84 · 충전기 · 문은 8 + 8 안에 든다. 16 bit 무선 I/O 도 있다 | 포트는 8 + 8 고정 | **어긋남 아님** — 9 선 이상이 필요한 규약이 생기면 그때 |
| ② | 광 모듈의 링크 · 선택 | Hokuyo DMS 는 GO(수광) · SELECT(동작) · MODE(송신 · 수신 대기) 선을 따로 둔다 | 포트는 `PioLink` 와 `select_peer` 로 받는다 | **어긋남 아님** — 드라이버가 GO → 링크, SELECT → 상대 있음/없음으로 옮긴다. 광 모듈은 DIO 로 물리므로 I/O 장치(EtherCAT I/O · 원격 I/O)가 그 밑에 있다 |
| ③ | 무선 주소 바꾸는 시간 | 무선 모듈은 주소를 바꾸고 다시 붙기까지 시간이 든다(제품마다 · 초 단위일 수 있다) | 상대는 포트 작업이 시작될 때 고른다(`port_work` · 실행기의 `peer`) · 미리 고르는 단계가 없다 | 첫 무선 모듈 때 — 붙는 시간이 길면 진입 노드에 닿기 전에 상대를 고르는 것을 그때 판단 |
| ④ | 신호 이름 · 시간 초과 표준값 | SEMI E84 원문의 신호 정의 · 기본 시간 초과 | 규약은 데이터로 받는다 · E84 원문 대조 전 | 첫 E84 설비 연동 때 설비 쪽 규약서로 확인 |

## 7. 공급사 · 설비 쪽에서 받을 자료

- 모듈: 선 배치 · 전기 사양(NPN · PNP · 전압) · 링크 신호 · 선택 신호의 뜻과 타이밍 · 전송 시간 · 통신 거리 · 각도
- 무선 모듈: 주소 체계 · 주소 바꾸는 명령과 시간 · 채널 · 간섭 대책
- 설비 쪽: 핸드셰이크 규약서(신호 이름 · 순서 · 단계 시간 초과 · 오류 신호 · 일시정지 신호) · 설비 쪽 모듈 제품명 · E84 판(개정)
- 시험: 설비 쪽 에뮬레이터 · 시험기 유무(E84 시험 도구가 시판된다)

## 관련

- 결정 — ADR-085(핸드셰이크 = 규약 데이터 + 실행기) · ADR-108(쓰기 차례 · 오래된 표본 가르기) · ADR-079(알람 등급)
- 코드 — `ports/probe-device/src/pio/` · `core/probe-runtime/src/pio_binding.rs` · `safety_thread.rs`(`raise_transfer_fault`) · `core/probe-handshake/`(`Plan` · `Executor` · `sim`) · `servers/robot/src/port_work.rs` · `door_work.rs` · 가상 구현 `plugins/devices/pio/probe-device-pio-virtual`
- 조사 — [representative_devices_survey.md](representative_devices_survey.md) §3.5 · [safety_power_path_requirements.md](safety_power_path_requirements.md)(충전 컨택터 · 안전 경로) · TASK-249
- 출처 — [Hokuyo DMS · E84](https://www.hokuyo-aut.jp/products/data.php?id=93) · [Hokuyo 병렬형 동작 설명](https://www.hokuyo-aut.jp/products/data.php?id=11) · [Hokuyo 사용법(GO 신호)](https://www.hokuyo-aut.jp/products/data.php?id=7) · [Hokuyo DMS 카탈로그](https://www.newpages2u.com/userfiles/18558/attachment/561358/20150607_d5944499c60731d3cb38e664d2d61ea1/DMS.pdf) · [SEMI E84 표준 소개](https://store-us.semi.org/products/e08400-semi-e84-specification-for-enhanced-carrier-handoff-parallel-i-o-interface) · [GCI E84 에뮬레이터 매뉴얼(시간 초과 설정 예)](https://manualshive.com/ru/manual/gci/e84/3878420?page=9) · [Kontron E84 소개](https://kontron-ais.com/en/resources/semi-standards/semi-e84)
