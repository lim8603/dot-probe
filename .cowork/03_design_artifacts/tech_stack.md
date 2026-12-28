# Tech Stack Registry

> 기술스택 등록부 — 이 프로젝트에서 사용하는 기술의 확정 목록과 선정 근거

---

## 목적

프로젝트에서 사용하는 언어, 프레임워크, 라이브러리, 통신 프로토콜, 인프라 등을
한 곳에 등록하고, 각 선택의 근거 ADR을 연결한다.

- 기술 선택 시 ADR이 자동 생성되고, 이 문서에 등록된다
- `coding_convention.md`는 이 문서에 등록된 기술 기준으로 동적 구성된다
- 필요 시 4대 AI 진입점 파일의 기술 스택 필드도 이 문서와 `tooling_environment_guide.md` 기준으로 갱신된다

---

## 확정 기술스택

### 서버 / 코어

| 영역 | 기술 | 버전/사양 | 선정 근거 | 비고 |
|------|------|----------|----------|------|
| 주 언어 | Rust | stable (최신) | 프로젝트 원칙: Rust 전체 통일 (변경 불가) | CON-001 |
| 빌드 시스템 | Cargo | Rust 동반 버전 | Rust 표준 | Cargo workspace 구조 |
| 비동기 런타임 | Tokio | 1.x | Axum/tonic/rumqttc 공통 기반 | |
| 서버 프레임워크 | Axum | 최신 stable | Tokio 공식, Tower 미들웨어 생태계, tonic과 동일 Hyper 기반 | |
| gRPC | tonic | 최신 stable | 서버 간 내부 통신. Protobuf 스키마 강제, 코드 자동 생성. Axum과 동일 Tokio/Hyper 기반 | .proto → 서버 간 계약 SSOT |
| 직렬화 | serde + serde_json | 최신 | Rust 표준 직렬화 | Protobuf(tonic), JSON(REST/설정) 병행 |
| MQTT 브로커 | rumqttd (내장) | 최신 stable | 기본값: 관제 서버에 임베드하여 별도 설치 불필요 | 옵션: 외부 브로커(EMQX, Mosquitto 등) 연결 가능. **📌 미도입 — 구현 = TASK-142(#091 확인: 코드/Cargo.toml에 rumqttd 부재)** |
| MQTT 클라이언트 | rumqttc | 최신 stable | Tokio 네이티브, rumqttd와 동일 프로젝트 | 관제↔로봇 VDA5050 통신. **📌 미도입 — 구현 = TASK-142** |

### 데이터 저장

| 영역 | 기술 | 버전/사양 | 선정 근거 | 비고 |
|------|------|----------|----------|------|
| 관제/솔루션 서버 DB | PostgreSQL | 16+ | 기준정보, 감사 로그, JSON/JSONB 유연 스키마. Docker 이미지: `timescale/timescaledb:latest-pg16` (TimescaleDB 확장 포함) | CON-002 |
| 로봇 측 RDBMS | SQLite | 3 | 경량, 내장형, 로봇 PC 설정/이력 | CON-003 |
| 로봇 측 기록 | dot-logger (MCAP 블랙박스) | 반입 판 = TASK-259 | 운영 로봇 = 로컬 MCAP 최소선(끌 수 없음) · InfluxDB · 네트워크 전송 = 로봇 모델 설정의 추가 출력(자원은 로봇 제작 쪽 책임) · Probe 는 시계열 DB 를 요구하지 않음 | CON-004 (#543 개정) |
| Event Log 1차 | Append-only 파일 | fdatasync | SSOT 원본, crash-safe | CON-005 |
| Event Log 2차 | TimescaleDB (PostgreSQL 확장) | 최신 stable | 인덱스 검색, 시간 범위 질의, KPI 집계, Continuous Aggregation, 자동 retention/압축. `timescale/timescaledb` Docker 이미지 | CON-006, ADR-003 |
| 실시간 캐시/버퍼 | Redis | 7.x | 이벤트 쓰기 버퍼(Stream), 실시간 팬아웃(Pub/Sub), Live Rewind(XRANGE), 로봇 최신 상태 캐시(Hash). Alpine Docker 이미지 | ADR-003 |

### 프론트엔드

| 영역 | 기술 | 버전/사양 | 선정 근거 | 비고 |
|------|------|----------|----------|------|
| UI 프레임워크 | React + TypeScript | React 19+, TS 5+ | 최대 생태계, 맵/차트/편집기 라이브러리 풍부, 오픈소스 기여자 진입 장벽 최소 | |
| 빌드 도구 | Vite | 최신 | 빠른 HMR, CSR/SPA에 최적화. SSR 불필요 (로그인 후 사용하는 웹 앱) | |
| WASM 모듈 | wasm-pack → npm | 최신 | Rust 크레이트를 npm 패키지로 빌드, React에서 import. 서버-클라이언트 로직 공유 · **같은 판정 = 같은 시뮬레이션(ADR-112)** — 콘솔과 서버가 같은 검출 · 평가 코드를 쓰게 하려고 WASM 으로 공유한다 · 콘솔에서 같은 판정을 따로 구현하지 않는다 · 콘솔이 아직 부르지 않는 바인딩도 설계의 일부 | probe-world, probe-event 등 |
| PWA | vite-plugin-pwa | 최신 | PC 앱 설치(Chrome/Edge), 태블릿 홈 화면 추가, 네이티브 앱 없이 앱 경험 제공 | |
| 맵 렌더링 (기본) | OpenLayers | 10.x | 비지리 미터 CRS 네이티브 + 커스텀 타일 피라미드 + 벡터/래스터 + 편집(Modify/Draw/Snap) 내장, BSD-2 | MapRenderer 인터페이스로 교체 가능. **ADR-023(#098): MapLibre 대체 — CAD 편집기+모니터링 단일 엔진** |
| 맵 렌더링 (확장) | Three.js | 최신 | WebGL 기반 3D 씬, 필요 시 추가 | 창고/공장 3D 시각화, 다층 구조 |
| 차트 | Apache ECharts | 5.x | Canvas 렌더링으로 대량 데이터 성능, 실시간 증분 업데이트(appendData), KPI Gauge/트렌드/비교 커버 | echarts-for-react 래퍼, ui_spec.md |
| UI 컴포넌트 | MUI (Material UI) | 7.x | Material Design 기반, 풍부한 컴포넌트, 테마 커스터마이징 | DataGrid + Tanstack Table (용도별 분리), ui_spec.md §1.3 |
| UI 검증 표면 | Playwright | 1.x | 실앱을 상대로 한 브라우저 E2E — 이 프로젝트의 UI 결함은 대부분 격리 렌더에서 보이지 않는 것(실 데이터 결선·배치 기하·맵 피처 유실·소켓 수명)이라 검증 무게를 여기에 둔다 | **ADR-032(#116): Storybook 은퇴** — 컴포넌트 카탈로그를 두지 않고 E2E 로 단일화. 재도입 트리거 = 디자인 시스템 외부 배포 · 접근성 자동 게이트 |
| 상태 관리 | Redux Toolkit | 2.x | DevTools 타임트래블 디버깅, 명확한 상태 추적, createListenerMiddleware로 WebSocket 이벤트 처리 | ui_spec.md |
| i18n | react-i18next | 최신 | Vite SPA 호환, 동적 언어 전환, namespace 분리 | 한국어/영어/중국어, MUI locale 동시 전환, ui_spec.md |

### 보안

| 영역 | 기술 | 버전/사양 | 선정 근거 | 비고 |
|------|------|----------|----------|------|
| 인증 | JWT | | OAuth2.0/SSO 확장 지원 | CON-008 |
| 비밀번호 해싱 | bcrypt | | | CON-009 |
| OTA 서명 | Ed25519 (ed25519-dalek) | 최신 | 패키지 서명/검증 | CON-010 |
| TLS 구현 | rustls | 최신 | pure Rust TLS — OpenSSL 네이티브 의존 제거, 크로스플랫폼 빌드 단순화 | NFR-SEC-002, coding_convention 크로스플랫폼 규칙 |

### Observability

| 영역 | 기술 | 버전/사양 | 선정 근거 | 비고 |
|------|------|----------|----------|------|
| 트레이싱/로깅 | OpenTelemetry | 호환 | Request→Plugin→Adapter→Robot 전체 흐름 추적 | CON-011 |
| 메트릭스 | Prometheus | 호환 | KPI + 시스템 메트릭스 수집/조회 | CON-011 |

### 로봇 프로토콜

| 영역 | 기술 | 버전/사양 | 선정 근거 | 비고 |
|------|------|----------|----------|------|
| 기본 프로토콜 | VDA5050 over MQTT | 3.0 이상 | 산업 표준, AGV/AMR | CON-007. **3.0 이상만 지원한다 — 2.x 호환 경로를 만들지 않는다(Master #233).** **📌 현재 타입/매핑 초안만(probe-fleet-interface-vda5050) — MQTT I/O 미구현, 실기능 = TASK-142** |
| 확장 프로토콜 | ROS2 | | 선택적 지원 | Protocol Adapter로 추가 |
| 커스텀 프로토콜 | Custom Adapter | | 벤더별 커스텀 | Protocol Adapter로 추가 |

### CAD 파서

| 영역 | 기술 | 버전/사양 | 선정 근거 | 비고 |
|------|------|----------|----------|------|
| DXF (1차) | `dxf` (dxf-rs, **서버사이드 Rust**) | 0.6 | 서버와 동일 Rust 파싱 로직 공유 (Simulation-First). **파싱·타일 렌더·해시 산출 전부 Solution 서버**(ADR-028) — 클라 WASM 파싱은 기각(파서 이중 존재·버전 스큐, 해시 산출 주체가 흔들려 ADR-020 콘텐츠 주소화 전제 붕괴) | ADR-028, OQ-UI-001 Closed. 구 표기 "Rust → WASM"은 #107 정정 |
| 래스터화 (타일) | `tiny-skia` | 0.12 | 배경 타일 피라미드(256px, z0~z9) 서버 사전 렌더. 순수 Rust, 시스템 의존성 없음 | ADR-028 §4, ui_spec §5.2 |
| DWG (2차) | 미확정 | | Autodesk 독점 포맷, Rust 라이브러리 1개뿐. 선택적 지원, 실현 가능성 검토 필요 | OQ-UI-004 |

### 배포

| 영역 | 기술 | 버전/사양 | 선정 근거 | 비고 |
|------|------|----------|----------|------|
| 배포 형태 | 온프레미스 | | 로봇 현장 배포 | CON-012 |
| 라이선스 | 오픈소스 | | | CON-012 |
| 컨테이너 | Docker (권장) | | 설치 단순화 | Docker Compose로 원클릭 구성 제공 |

---

## 검토했으나 채택하지 않은 기술

| 기술 | 검토 사유 | 미채택 사유 | 관련 결정 |
|------|----------|-----------|----------|
| Actix-web | 서버 프레임워크 후보 | Tokio 생태계(tonic, rumqttc)와 마찰 가능성, 커뮤니티 주도 유지보수 리스크 | Axum 채택 |
| Leptos | 프론트엔드 Rust WASM 프레임워크 | 맵/차트/편집기에 JS interop 과다, pre-1.0 불안정, 생태계 미성숙 | React + WASM 하이브리드 채택 |
| Dioxus | 프론트엔드 Rust WASM 프레임워크 | API 변경 빈도 높음 (0.6 대규모 변경), Leptos와 동일한 JS interop 문제 | React + WASM 하이브리드 채택 |
| Yew | 프론트엔드 Rust WASM 프레임워크 | 커뮤니티 성장 정체, Leptos/Dioxus 대비 모멘텀 부족 | React + WASM 하이브리드 채택 |
| Next.js | React SSR 프레임워크 | SSR은 Probe에 불필요 (로그인 후 사용하는 웹 앱), 서버 부하 증가 | Vite (CSR/SPA) 채택 |
| MapLibre GL JS | 2D 맵 렌더링 | 비지리 미터 CRS 를 적도 트릭으로 우회해야 함(영구 마찰), 편집(Modify/Draw/Snap) 비내장(외부 plugin·지리 전제). 성능은 우세하나 우리 워크로드(래스터 타일 정적 배경)에선 OpenLayers 와 동등 | **OpenLayers 채택 (ADR-023, #098 TASK-138 스파이크 실측)** |
| Mosquitto | MQTT 브로커 | 클러스터링 미지원, 300대 초과 시 수평 확장 불가 | rumqttd 내장 + 외부 옵션 |
| EMQX | MQTT 브로커 | 외부 설치 필요, 오픈소스 사용자 진입 장벽 | rumqttd 내장 기본, EMQX는 외부 옵션으로 지원 |
| NATS | 서버 간 통신 | 스키마 강제 없음, gRPC 대비 타입 안전성 부족 | gRPC (tonic) 채택 |
| Ant Design 5 | UI 컴포넌트 후보 | CRUD ProTable 생산성 우수하나 디자인 톤이 MUI 대비 제한적 | MUI 채택 |
| shadcn/ui | UI 컴포넌트 후보 | 커스터마이징 자유도 높으나 기본 CRUD 직접 구현 부담, i18n 미내장 | MUI 채택 |
| Recharts | 차트 후보 | SVG 기반으로 대량 데이터 성능 열세, 실시간 증분 업데이트 미지원 | ECharts 채택 |
| Zustand | 상태 관리 후보 | 경량·보일러플레이트 최소이나 DevTools 디버깅/상태 추적이 Redux 대비 약함 | Redux Toolkit 채택 |

---

## 아키텍처 요약

```
[솔루션 통합 클라이언트]
  React + TypeScript + Vite (CSR/SPA/PWA)
  OpenLayers (2D) / Three.js (3D) — MapRenderer 인터페이스 (ADR-023)
  Rust WASM 모듈 (wasm-pack) — 서버 로직 공유
        |
        | gRPC-Web 또는 REST (Design Phase 확정)
        |
[Axum 서버들] ←── gRPC (tonic) ──→ [Axum 서버들]
  솔루션 관리 서버                     관제 서버
  (PostgreSQL 16+)                   (TimescaleDB, Redis, Event Log)
        |                                   |
        | gRPC                              | VDA5050 (MQTT)
        |                                   |
  [SW 에이전트]                     [rumqttd 내장 브로커]
                                          |
                              ┌───────────┼───────────┐
                          [주행 서버]  [시뮬레이션 서버]  [상위 시뮬레이션]
                         (SQLite, MCAP 블랙박스)
```
