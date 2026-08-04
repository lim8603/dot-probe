# 실시간 대용량 데이터 재생(되감기) 구조 조사

> **작성**: 2026-08-04 (#133) · **발원**: 관제 되감기 성능 문제(B35 — 실측 351 MB · 8.08초)
> **귀결**: ADR-042 (되감기는 다운로드가 아니라 재생기다) · TASK-157 (구현 계획)
> **성격**: 조사 기록 — 결정의 근거 원문. 결정 자체는 ADR-042 가 SSOT.

---

## 1. 문제 정의

관제 화면의 Live Rewind 가 실사용 불가 수준으로 느렸다(버튼 → 첫 반응 ~8초).
실측으로 사슬을 분해하면:

| 단계 | 실측 | 원인 |
|------|------|------|
| 클라이언트 요청 | `from_ms=0 & to_ms=MAX` | **창(window) 없이 전 이력 요청** |
| 서버 응답 | 351 MB (3,600 프레임) | 상한이 건수만 검사(바이트 무력) |
| 프레임 크기 | ~100 KB/프레임 | 매 틱 **전체 스냅샷** 재직렬화 — 종결 오더 220건(66 KB)·미션 200건(21.6 KB)이 영원히 재방송, 정작 로봇은 768 B |
| 브라우저 | 8.08초 | 351 MB 다운로드 + 메인 스레드 단일 `JSON.parse` |

두 가지 독립 결함의 곱이다:

1. **전송 구조** — 재생하기 전에 녹화 전체를 클라이언트로 옮긴다.
   동영상으로 치면 "2시간짜리를 보려고 2시간 분량을 먼저 다 받는" 구조.
2. **프레임 내용** — 종결된 개체가 프레임을 떠나지 않아 프레임 크기가
   가동 시간에 비례해 **단조 증가**한다(로봇 대수와 무관 — 8시간 교대면 GB 급 발산).

> **⚠ #134 정정 (코드 실사)** — 결함 2 의 판독이 실물과 어긋난다. 종결 오더는 #123 부터
> **20건 캡**이 있고(`TERMINAL_ORDER_RETENTION`, 매 틱 `finish_tick`), 미션은 이미
> 비종결만 실린다. 실측 220건의 정체 = **live 대기열 200(`MAX_LIVE_ORDERS` 만석) +
> 종결 20** — 두 상수의 합과 정확히 일치한다. 프레임 한 장은 가동 시간이 아니라
> **적체(backlog)에 비례**하고 큐 가드가 ~100 KB 에서 상한을 만든다. 가동 시간에
> 비례하는 것은 프레임이 아니라 **녹화 총량**(351 MB/h)이다. 결함 1 과 그 해법(재생기
> 구조)은 이 정정과 무관하게 성립하며, zstd 청크 압축이 대기열 재직렬화 중복을 저장
> 층에서 지우므로 §3 의 결론도 그대로다. 프레임 다이어트(TASK-157 ⓪)는 이 정정으로
> **보류** — 종결분만 빼면 ~6 KB 효과뿐이고, 유효하려면 대기열 행이 떠나야 하는데
> 그것은 계약 변경이라 별도 안건이다(콘솔은 오더·미션 행을 집계에만 쓴다 — 실사 #134).

초기에 검토한 "프레임 다이어트 / 서버 샘플링 / 델타 인코딩" 3안은 **증상 축**이었다.
방향을 재정의한 것은 Master:

> *"근본적 원인을 해결할 생각을 해야지, 데이터를 줄여볼까? 시간을 줄여볼까? 이건 맞지
> 않는 것 같아. 문제의 원인은 전에 프레임을 전송시키려 하는 데 있다. 이런 종류의 SW 들은
> 현재까지 많을 것 같고, 동영상처럼 재생하는 구조 또는 이에 준하는 기술적·구조적 해법이
> 있을 것 같다."*

## 2. 선례 조사 — 네 갈래가 같은 구조로 수렴한다

### 2.1 동영상 스트리밍 (GOP · HLS/DASH)

- 저장 = **키프레임(I-frame) + 델타(P/B-frame)**. 델타는 직전 프레임과의 차이만 나른다.
- 재생 = **세그먼트 단위 온디맨드** — 재생 헤드 주변만 받는다.
- 시킹 = 인덱스로 **가장 가까운 키프레임**을 찾아 거기서부터 델타를 전진 적용.
- 총 녹화 길이는 전송량에 나타나지 않는다 — 전송은 "본 만큼"에만 비례한다.

### 2.2 게임 리플레이 / 넷코드

- 서버가 매 시뮬레이션 틱의 상태를 **링 버퍼 스냅샷**으로 유지하고, 전송은
  **델타 압축 스냅샷**(키프레임 = 참조점, 델타 = 변경분)으로 한다.
- 리플레이 재생·시킹 = *"가장 가까운 키프레임을 찾아 게임 세계를 복원하고,
  거기서부터 기록을 재생"* — 특허 문서(US6699127)에 그대로 명문화된 구조.
- **델타에서는 "죽은 개체의 재방송" 문제가 구조적으로 존재할 수 없다** —
  변한 것만 나르므로, 종결된 오더는 종결되는 그 틱에 한 번 나타나고 끝이다.

### 2.3 이벤트 소싱 / DB 복구 (WAL · PITR)

- **이벤트 로그가 진실**이고 스냅샷은 최적화다. 재생 = 가장 가까운 스냅샷에서
  시작해 이벤트를 적용.
- 전제는 **재생 핸들러의 결정론** — 같은 이벤트 시퀀스는 항상 같은 상태를 만든다.
- Probe 는 이 전제를 이미 규율로 갖고 있다(ADR-026 sans-IO 결정론).

### 2.4 로보틱스 실물 — MCAP (rosbag2 기본 포맷)

우리 도메인이 이미 이 문제를 풀어 표준 포맷으로 만들었다:

- **MCAP** = 청크 단위·인덱스 보유·append-only 컨테이너.
  청크별 압축(zstd/lz4), 메시지 스키마 내장, **타임스탬프 기반 고속 시킹**
  (파일 끝 summary 섹션의 청크 인덱스 → O(1)급 탐색).
- ROS 2 rosbag2 의 기본 스토리지 백엔드. Foxglove Studio 가 웹 클라이언트로
  실시간 스트리밍·재생을 지원.
- **Master 현장 실증**: *"rosbag2 파일 용량은 몇십 기가도 잘 표현했었어.
  Foxglove 도 실시간성 데이터 및 동영상을 잘 주고받았고."*
  — 몇십 GB 를 견딘 것은 **청크 압축 + 인덱스를 가진 파일**이다.
  (현 되감기 녹화는 Redis **메모리** 링 — 1시간에 351 MB RAM, 교대 길이 녹화가
  이 매체로는 성립하지 않는다.)

### 2.5 타임라인/개요 축 — 시계열 시각화 다운샘플링

- 스크럽 바·개요 그래프에는 **화면 픽셀 수 이상을 보내지 않는다**.
- **M4** (VLDB 2014) — 픽셀 열별 min/max/first/last 집계로 라인차트를
  오차 없이 재현하는 서버측 집계. **LTTB** — 형태 보존 선택 다운샘플링.
- TimescaleDB(우리 스택)가 LTTB 를 서버 함수로 내장.

## 3. 수렴 구조

```
저장:   키프레임(주기 전체 스냅샷) + 델타(변경분), 시간 인덱스, 청크 압축
전송:   재생 헤드 주변 창(window)만 온디맨드         ← 동영상 세그먼트
시킹:   인덱스 → 근처 키프레임/청크 → 전진 적용      ← GOP / 게임 리플레이
개요축: 픽셀 해상도 집계만                            ← M4/LTTB
전제:   재생의 결정론                                  ← 이벤트 소싱 (ADR-026 보유)
```

효과:
- **"전체 선전송" 소멸** — 첫 반응 = manifest + 키프레임 1장 값.
- **"단조 증가" 소멸** — 전송은 재생한 구간에만 비례. 저장 층의 중복(연속 프레임의
  재방송분)은 zstd 청크 압축이 사실상 소멸시킨다 → **델타 인코딩(계약 개정)은
  전송이 실제로 다시 병목일 때로 미룰 수 있다**(첫 슬라이스가 작아지는 지점).

## 4. Probe 에의 사상 (ADR-042 요지)

| 층 | 현재 | 전환 |
|---|---|---|
| 녹화 | Redis Stream (RAM 링 1 h) | **MCAP 세그먼트 파일**(5분 회전 · zstd · summary 인덱스), 보존 = 시간 기준 |
| 라이브 엣지 | — | 열린 세그먼트는 summary 부재 → **Redis 꼬리가 담당**(HLS 라이브 엣지 동형) |
| 재생 | 전 이력 다운로드 | `manifest`(세그먼트 목록·이벤트 요약) + `window?at&span`(서버 시킹) |
| 시킹 | 클라 배열 탐색 | 서버가 `Summary` 청크 인덱스 → 해당 청크만 해제 (**크레이트에 완제품 API 없음 — 얇은 조립이 구현 몫**) |
| 타임라인 바 | 프레임 전량 | manifest 요약(1차) → M4/LTTB(후속) |
| 부수효과 | — | 녹화 파일이 **Foxglove Studio 로 열린다**(JSON 인코딩 — 원시 검사·플롯 수준) = 현장 이슈 진단 경로 |

검증된 구현 재료: Rust `mcap` 크레이트 v0.25.0 (Foxglove 공식, MIT) —
`Writer`/`WriteOptions`(zstd·lz4) · `Summary` · `ChunkReader` · `sans_io` 모듈.

수락 기준(TASK-157): **진입 1초 이내 · 전송량 재생 구간 비례 · 8 h+ 녹화 성립 ·
스크럽 즉각 · 라이브 WS 프레임 다이어트 실측**.

## 5. 출처

- 게임 리플레이 키프레임·시킹 특허: [US6699127 — Real-time replay system for video game](https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/6699127)
- 넷코드 스냅샷·델타 압축: [Netcode Series Part 2 — Data Channels](https://medium.com/@geretti/netcode-series-part-2-data-channels-c12e9a238800)
- 이벤트 소싱 재생·스냅샷: [Event Sourcing in Backend Systems](https://thebackenddevelopers.substack.com/p/event-sourcing-in-backend-systems-3e7)
- MCAP 포맷 평가: [Evaluation of robotics data recording file formats (Hurliman, 2021)](https://mcap.dev/files/evaluation.pdf)
- MCAP 제품 페이지: [MCAP | Foxglove](https://foxglove.dev/product/mcap) · [MCAP vs ROS1 bag index performance](https://foxglove.dev/blog/mcap-vs-ros1-bag-index-performance)
- rosbag2 MCAP 스토리지: [rosbag2_storage_mcap (ROS docs)](https://docs.ros.org/en/iron/p/rosbag2_storage_mcap/)
- Rust 크레이트: [docs.rs/mcap (v0.25.0)](https://docs.rs/mcap/latest/mcap/)
- M4 논문: [M4: A Visualization-Oriented Time Series Data Aggregation (VLDB 2014)](http://www.vldb.org/pvldb/vol7/p797-jugel.pdf)
- LTTB 계열: [MinMaxLTTB (arXiv 2305.00332)](https://arxiv.org/pdf/2305.00332) · [tsdownsample (arXiv 2307.05389)](https://ar5iv.labs.arxiv.org/html/2307.05389)
- 기록·재생 디버깅 일반론: [Record and replay debugging (Wikipedia)](https://en.wikipedia.org/wiki/Record_and_replay_debugging)
- SCADA VCR 재생 사례: [Ignition SCADA — Historical Data Animation and VCR Playback](https://industrialmonitordirect.com/blogs/knowledgebase/implementing-historical-data-animation-and-vcr-playback-in-ignition-scada)
