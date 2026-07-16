# ADR-019: Probe as a Consumable Framework — Downstream Robot Project Integration

| 항목 | 내용 |
|------|------|
| 상태 | Accepted |
| 날짜 | 2026-06-24 |
| 관련 Intent | INT-001 ~ INT-008 |
| 관련 Milestone | MS-009, MS-010, MS-005, MS-006 (전 milestone 의 소비 모델) |
| 선행 ADR | ADR-016 (Hexagonal — 계약/구현/커널 3분리), ADR-014 (Bundle), ADR-017 (Simulation), ADR-006 (§5 설정 조립) |
| 결정자 | lim8603 (Master) |
| 제안자 | AI |

---

## 컨텍스트

Probe 는 단일 제품이 아니라 **여러 AMR 프로젝트가 공유하는 프레임워크**로 발전했다 (core 커널 + ports 계약 + plugins 구현 라이브러리 + servers 헥사곤). 실제 현장(예: 특정 고객사의 AMR)은 자사 하드웨어·모델·통신으로 *구체 로봇*을 만든다. 질문: **신규 AMR 프로젝트가 Probe 를 어떻게 가져다 쓰는가?**

`.cowork`(일하는 방식 프레임워크)를 서브모듈로 vendor 하는 것과 동일하게, **`.probe`(만드는 토대 프레임워크)를 서브모듈로 vendor** 하고 그 위에 프로젝트 고유 코드를 얹는 모델을 검토했다. 핵심 제약은 **`.probe` 내용을 절대 수정하지 않는다**(서브모듈 업데이트 경로 보존) 는 것이다.

## Decision Drivers

- 프레임워크 업스트림 업데이트를 다운스트림이 계속 받을 수 있어야 한다 (fork 금지).
- 다운스트림은 자사 하드웨어/모델/통신만 추가하고 검증된 런타임·알고리즘·구조는 재사용해야 한다.
- Simulation-First: 하드웨어 0대로 모델을 부팅·검증한 뒤 실HW 로 전환 가능해야 한다 (ADR-017).
- 한 회사가 여러 로봇 모델/배포를 운영할 수 있어야 한다 (ADR-014 이기종 fleet).

## 검토한 옵션

### Option A: 하드포크 (전체 `probe-*` → `{vendor}-*` 치환)
- 장점: 단일 네임스페이스.
- 단점: 서브모듈 업데이트 경로 단절, bump 마다 재-rename, 사실상 업스트림과 분리. **기각.**

### Option B: 벤더 prefix 공존 + 다운스트림 통합 가이드 (채택)
- `.probe` 는 무수정. 다운스트림은 자사 prefix(`{vendor}-*`) 크레이트만 추가.
- 프레임워크가 **소비 측 프로젝트 구성 가이드**를 함께 제공 → 추상 원칙이 복붙 가능한 골격이 됨.

## 결정 (Option B)

### 0. 소비는 2축 — 헥사곤(무엇을) × 모드(어떻게)

소비자는 하나가 아니다. ADR-016 의 헥사곤(robot / fleet / solution / simulation / agent / host)이 그대로 **독립 소비 단위**이고, 각 헥사곤을 두 모드로 쓴다:

- **Extend** — 프레임워크 위에 자사 코드(plugin/bundle/factory) 작성.
- **Adopt** — Probe 헥사곤 **바이너리를 그대로 배포 + config 만** (코드 0).

| # | 프로파일 | 헥사곤 | 모드 | 다운스트림이 하는 일 | 본체 |
|---|---|---|---|---|---|
| A | 로봇 통합사 | robot | extend | 자사 device 드라이버 + bundle + robot server | 부분구현 (#064) |
| B | 관제 통합사 | fleet | extend | 자사 scheduler/traffic/host-interface + fleet bundle + server | 포트 심 가용(MS-005 MVP Done #073 — Scheduler/Planner/Traffic `Box<dyn>` 주입 검증). 소비 절차 상세·등록형 조립 잔여(#091) |
| C | 풀스택 | robot+fleet | extend | A + B | — |
| D | 솔루션만 | solution | adopt | Probe solution 서버 배포 + config (기준정보/미션 lifecycle) | 본체 가용(MS-003 MVP Done #068). adopt 배포 절차 문서화 잔여(#091) |
| E | 데이터 수집만 | agent | adopt | Probe data agent 임베드 + 엔드포인트 config | 계획 |
| F | 안전 자동업데이트만 | agent | adopt | Probe OTA agent 배포 + 롤백/단계배포/서명검증 정책 config | 계획 |

**핵심 원칙:**
1. **헥사곤 독립 소비** — agent 를 robot/fleet 없이도 쓸 수 있어야 한다(E/F). ADR-016 헥사곤 + ports 느슨한 결합이 이를 보장한다 (명시).
2. **Extend vs Adopt 분리** — extend=프레임워크 통합(코드), adopt=제품 배포(config). 가이드도 둘을 구분한다.
3. **standalone 헥사곤은 port 계약으로 입력** — data/OTA agent 가 *비-Probe 로봇*에도 붙으려면 텔레메트리/업데이트 채널을 adapter(port) 경유로 받는다.
4. **OTA "안전한 자동 업데이트" 본체 설계**(롤백·서명검증·단계적 롤아웃·A/B)는 비중이 커 **별도 ADR/milestone** 로 둔다 — 본 ADR 은 *소비 모델* 만 규정(agent 헥사곤 본체 미구현).

아래 §1~§8 은 **Profile A(robot, extend)** 를 기준 사례로 구체화한다. B~F 는 동일 패턴을 각 헥사곤의 ports/server 에 적용하며, 본체가 구현되는 milestone 에서 상세화한다.

### 1. 소비 모델 (Profile A 기준) — 다운스트림 레포가 `.probe` 를 vendor

```
{vendor}-amr/                         (다운스트림 레포; 예: hyundai-amr)
├── .cowork/                          (submodule — 방법론)
├── .probe/                           (submodule — Probe 프레임워크, 무수정)
├── Cargo.toml                        [workspace] members = 자사 crates, exclude = [".probe"]
├── crates/{vendor}-device-*/         자사 HW 드라이버 — probe_* Port trait 구현
├── crates/{vendor}-attachment-*/     자사 어태치먼트 실드라이버
├── bundles/{vendor}-bundle-{model}/  ControlProfile + 의존 plugin set (probe + 자사)
├── servers/{vendor}-robot/           main: ModelConfig → 자사 Factory 레지스트리 → RobotProcess
└── models/{model}.toml               ModelConfig (algorithms/devices/attachment 선택)
```

### 2. 네임스페이스 — `{vendor}-{slot}-{name}`

첫 세그먼트는 **소유권/출처 네임스페이스**다.
- `probe-*` = 프레임워크 크레이트. **다운스트림은 절대 rename 하지 않는다** (`.probe` 무수정).
- `{vendor}-*` = 다운스트림 자사 크레이트.
- 둘은 한 의존 그래프에 **공존**하며, prefix 가 크레이트명 충돌을 방지한다 (`probe-device-r2000` vs `hyundai-device-r2000`).
- prefix 는 **소유권을 따른다**: 다운스트림 plugin 을 업스트림 기여 시 `probe-*` 로 re-prefix.
- "probe" 는 빌드/의존 그래프 내부 이름이지 제품 브랜딩이 아니다.

### 3. 계층별 재사용 vs 다운스트림 작성

| `.probe` 에서 재사용 (무수정) | 다운스트림이 작성 |
|---|---|
| `core/` (probe-robot 도메인, probe-runtime 프로세스 아키텍처, RobotProcess/ControlRuntime/AttachmentRuntime) | 자사 HW 드라이버 (`{vendor}-device-*`, Port trait 구현) |
| `ports/` (모든 Port 계약 — 교차-벤더 계약면) | 번들 (`{vendor}-bundle-{model}`, ControlProfile) |
| 맞는 `plugins/` (reflector/mppi/traversal-grid/virtual 등) | 자사 server + **Factory 레지스트리** (string→자사 생성자) |
| `core/probe-runtime::config` (ModelConfig 스키마 + Factory 메커니즘) | `models/{model}.toml` |

### 4. ports = semver 안정 계약면

다운스트림 드라이버가 `ports/` 의 trait 을 구현하므로, **`ports/` 는 semver 안정** 의무를 진다. `core`/`plugins` 는 상대적으로 자유. `.probe` 서브모듈 bump 시 ports 깨짐이 다운스트림 전체에 전파됨을 유의.

### 5. 워크스페이스 규칙

다운스트림 `Cargo.toml` 은 `exclude = [".probe"]` + Probe 크레이트 개별 path-dep (`probe-runtime = { path = ".probe/core/probe-runtime" }`). `.probe` 의 `[workspace]` 와 다운스트림 `[workspace]` 가 공존하며 Cargo.lock 은 2개. workspace 상속 필드(`edition.workspace` 등)는 각 크레이트의 소속 워크스페이스(`.probe`) 기준으로 해소되므로 path-dep 가 정상 동작.

### 6. Factory 확장

ADR-006 §5 / TASK-086 의 계층 분리(스키마=core, 레지스트리=server)가 소비를 가능케 한다. 다운스트림은 **자사 server 에 자사 Factory 레지스트리**를 둬 probe plugin + 자사 plugin 을 등록한다. Probe 의 `servers/robot` 은 *레퍼런스/sim 서버*. 등록형(registry) Factory 로의 승격은 **실제 다운스트림 등장 시** 평가 (추측 설계 회피).

### 7. Bundle 거주지

ADR-014 의 `bundles/` 는 Probe 내부엔 **sim/레퍼런스 bundle** 만 둔다. **실 고객 bundle 은 다운스트림 레포**(`{vendor}-bundle-{model}`)에 위치하며 `.probe` plugin + 자사 plugin 에 의존.

### 8. Simulation-First 전환 경로

`models/{model}.toml` 의 `type` 문자열을 `virtual_*` → 자사 실드라이버 식별자로 바꾸고 자사 Factory 에 생성자를 등록하면, **동일 런타임에서 디바이스 계층만 스왑**된다 (ADR-017). 하드웨어 0대 sim 검증 → 실HW 전개.

### 9. 통합 가이드 산출 (이 ADR 의 실행 companion)

원칙(1~8)을 복붙 가능한 골격으로 구체화한 **다운스트림 통합 가이드**를 프레임워크가 함께 제공한다: `.cowork/03_design_artifacts/downstream_integration_guide.md`. 레포 스캐폴드 + `Cargo.toml` 예시 + 단계별 how-to(드라이버→번들→server→model→sim/real 스왑).

## Consequences

### 긍정적
- 여러 AMR 프로젝트가 검증된 Probe 토대를 공유하며 업스트림 업데이트를 계속 수령.
- 다운스트림은 "자사 고유분"(드라이버/모델/통신)만 작성 — 진입 비용 최소.
- Sim-First 가 프로젝트 경계를 넘어 작동 (가상 디바이스로 부팅 → 실HW 스왑).
- 오늘(#064)의 계층 분리(config/factory/virtual)와 디렉토리 규약(`{vendor}-{slot}-{name}`)이 이 모델의 직접 토대임이 확인됨.

### 부정적 / Trade-off
- 워크스페이스 2개 + Cargo.lock 2개 운영 복잡도.
- ports semver 안정 의무 (변경 시 다운스트림 영향 — 신중한 진화 필요).
- 가이드/스캐폴드 유지보수 (Probe 진화에 맞춰 갱신).

## 관련 문서

| 항목 | 참조 |
|------|------|
| 통합 가이드 | `.cowork/03_design_artifacts/downstream_integration_guide.md` (이 ADR 의 실행 companion) |
| 선행 ADR | ADR-016(구조), ADR-014(bundle), ADR-017(sim), ADR-006(§5 설정 조립) |
| 근거 작업 | TASK-086/087/088 (#064, config/factory/virtual 계층 분리) |
| 후속 | 실제 다운스트림 등장 시: 등록형 Factory 승격 검토, ports semver 정책 명문화 |
