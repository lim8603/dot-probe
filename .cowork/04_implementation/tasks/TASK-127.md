# TASK-127: Deferred Decision Audit 과 그 후속 (§A – §D)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-127 |
| 관련 Milestone | MS-004 · MS-010 |
| 담당 | Forge + Sage |
| 상태 | Done (#058) — §B · §C · §D Cancelled (#060 · TASK-128 흡수) |

---

## 스텝

| 스텝 | 제목 | 상태 |
|---|---|---|
| §A | Deferred Decision Audit (긴급 스프린트) | Done (#058) |
| §B | Deferred Decision Resolution (긴급 스프린트) | Cancelled (#060) — TASK-128 흡수 |
| §C | Device Crate Architecture Hard Reset (긴급 스프린트) | Cancelled (#060) — TASK-128 흡수 |
| §D | TASK-086 DeviceFactory (긴급 스프린트 마무리) | Cancelled (#060) — TASK-128 흡수 |

---

## §A — Deferred Decision Audit (긴급 스프린트) (옛 번호 `TASK-127A`)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-127 §A |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 관련 Intent | 전 Intent (cowork 운영) |
| Phase 시리즈 | **TASK-127 §A → 127B → 127C → 127D** (긴급 스프린트, 본 시리즈 안에 누적 부채 전량 해소) |
| 담당 | Forge + Sage |
| 상태 | **Done (2026-04-25 #058)** |
| 의존 | — |
| 시작 시점 | 세션 #058 (착수 즉시) |
| 참조 세션 | #057 (계획 수립) · **#058 (실행 + Done)** |
| 산출물 | `.cowork/06_evolution/deferred_decisions_inventory.md` (신규, 6 entries: DD-001~006) (#327 삭제 · git 이력) |

---

### 배경 (왜 긴급 스프린트인가)

세션 #057 진행 중 **deferred 결정이 stale precedent 로 잘못 인용되어 새 결정의 토대를 무너뜨리는 사례 2건** 발견:

1. **TASK-081 §D Cancelled (#055)** 가 task_registry/MS-010 등에 Planned 로 잔존 → 세션 #057 초입에 "TASK-086 prerequisite" 로 잘못 인용됨
2. **adapter → interface 결정 (#022)** 이 MS-011 시점으로 deferred 된 채 `core/probe-adapter*` 형태가 잔존 → 세션 #057 device 크레이트 결정에서 "G 옵션 정당화 precedent" 로 잘못 인용됨

**메타 패턴**: YAGNI 명목으로 "나중에" 처리하기로 한 결정들이 (a) 기록만 남고 실행 미뤄지고 (b) 시간 경과 후 잊혀지고 (c) 미실행 잔재가 "현 상태" 로 보여 새 결정의 precedent 로 사용되며 (d) 잘못된 토대 위에 새 결정이 쌓임.

**긴급 스프린트 목표**: TASK-127 §A–D 4개 안에 누적된 deferred 부채 전량 가시화 → 처리 → device 크레이트 구조 최종 결정 → TASK-086 본 작업 진입.

---

### 의도

`.cowork/` 전반에서 **결정만 되고 실행 미뤄진 항목** 을 빠짐없이 식별하고 단일 인벤토리로 가시화한다. 이후 TASK (127B) 에서 인벤토리 기반으로 일괄 정리 가능하도록 정보를 충분히 수집한다.

---

### 범위

#### 검색 대상
- `.cowork/03_design_artifacts/adrs/` 전 ADR — Amendment / "예정" / "향후" / "MS-XXX 시점" 표현
- `.cowork/04_implementation/milestones/MS-*.md` 후속 진화 / Open Risks 섹션
- `.cowork/04_implementation/tasks/TASK-*.md` 상태 = Planned 이지만 의존이 모두 Done 인 것
- `.cowork/04_implementation/task_registry.md` Cancelled 결정의 잔존 행
- `.cowork/06_evolution/risk_register.md` Open Risk 중 처리 미정
- `.cowork/06_evolution/project_state.md` Open Issues / 핸드오프 메모
- `.cowork/06_evolution/knowledge_base.md` Pending 인사이트
- 메모리 `MEMORY.md` "예정 / pending / 갱신 예정" 표현

#### 식별 항목 (각 부채마다)
| 필드 | 내용 |
|------|------|
| ID | DD-001, DD-002, ... |
| 제목 | 부채 요약 |
| 결정 시점 | 세션 / 날짜 |
| 결정 내용 | 무엇을 하기로 했는가 |
| 미실행 부채 | 어떤 잔재가 어디에 남아 있는가 |
| 현 영향 | precedent 오용 위험 / 호출처 stale / 메모리 stale 등 |
| 처리 우선순위 | 즉시 / 다음 세션 / 다음 MS / Optional |
| 처리 방안 후보 | 즉시 실행 / hard reset / 명시적 deferred 재확인 |

---

### 산출물

- `.cowork/06_evolution/deferred_decisions_inventory.md` (신규) — 위 표 형식의 인벤토리
- 인벤토리 entry 수: **최소 5건 이상 식별** (현재 알려진 2건 + 추가 발굴)
- TASK-127 §B 시작에 충분한 정보 (위치 / 영향 / 처리 후보)

---

### 검증 기준

- [x] 알려진 2건 (TASK-081 §D Cancelled 잔재 = DD-001, adapter → interface deferred = DD-002) 인벤토리에 포함
- [x] cowork 전체 검색으로 추가 deferred 항목 ≥ 3건 발굴 — **DD-003 (slot-common) / DD-004 (Amendment 정책 적용 범위) / DD-005 (probe-device 분리 vs 유지 번복) / DD-006 (knowledge_base 인사이트 승격) 4건 추가, 총 6건**
- [x] 각 항목이 위치 / 영향 / 처리 후보까지 기록되어 127B 가 즉시 실행 가능 (8필드 + 정확 좌표)
- [x] Sage 리뷰 1회 (인벤토리 누락 점검) — Explore 서브에이전트 5영역 검증, 누락 0건. ADR-004:160 / ADR-011:121 좌표 보강, DD-006 메모리 위치 정정 (외부 auto memory)

### 결과 요약

- **DD-001~006 (6건)** 인벤토리화 완료
- **127B 시작 시 Human 결정 포인트 2개**: DD-002 (B1/B2/B3) + DD-004 (D1/D2/D3/D4)
- **즉시 처리 가능**: DD-001 / DD-005 (127B 에서 일괄 정리)
- **다음 MS 위임**: DD-003 / DD-006 (deferred 재확인 룰만 추가)
- **코드 변경**: 0
- **Human 승인**: 2026-04-25 #058

---

### 본 TASK 안에서 *하지 않는* 것

- **부채 처리 자체** — 127B 의 작업
- **ADR 재작성** — 127C 의 작업
- **device 크레이트 결정** — 127C 의 작업
- **TASK-086 진입** — 127D 의 작업

---

### 다음 단계

127A 완료 후 → **TASK-127 §B (Deferred Decision Resolution)** 즉시 착수

---

## §B — Deferred Decision Resolution (긴급 스프린트) (옛 번호 `TASK-127B`)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-127 §B |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 관련 Intent | 전 Intent (cowork 운영) |
| Phase 시리즈 | TASK-127 §A (선행) → **127B (본)** → 127C → 127D |
| 담당 | Forge |
| 상태 | **Cancelled (2026-04-25 #060)** — TASK-128 (Architecture Refactoring) 산하로 흡수 |
| 의존 | TASK-127 §A (인벤토리, Done #058) |
| 시작 시점 | 2026-04-25 #059 |
| Cancel 시점 | 2026-04-25 #060 |
| 참조 세션 | #057 (계획) · #058 (127A Done) · #059 (B0/B1/B4 Done) · **#060 (Cancel — 5 hexagon 발견 + Hexagonal 변종 룰북 미정 발견)** |
| Cancel 사유 | 본 TASK 의 전제 (단순 명명 정정 + ADR amendment 정리) 가 #060 발견들로 기반 부족: (1) Adapter/Interface/Port 단어 정의 불일치, (2) Hexagonal 정통 driving/driven 이 Probe 양방향 도메인에 부적합, (3) Strategy/Adapter Pattern 분류축 혼합, (4) 5 hexagon 모델 (fleet/robot/simulator/agent/host) 의 비대칭 분류 미반영. 룰북 미정 상태에서 코드 mv/rename 강행 시 새 stale precedent 생성 위험. |
| 산출물 보존 | **B0/B1/B4 Done 산출물 보존** — TASK-128 룰북 결정 시 재참고/재흡수 |
| Human 결정 (#059, 보존) | DD-002 = B1 즉시 실행 / DD-004 = D2 전 ADR hard reset 정책화 → **두 결정 모두 TASK-128 룰북 확정 후 재검토 (현 시점 보류)** |

---

### 의도

127A 인벤토리 기반으로 **deferred 결정 부채 전량 처리**. 처리 방식은 항목별로 3가지 중 하나 선택:

1. **즉시 실행** — 결정된 변경을 지금 적용 (코드 mv / 문서 sync / 메모리 갱신)
2. **명시적 deferred 재확인** — 정말 미뤄야 할 사정이 있으면 timeline 명시 + risk_register 등록
3. **결정 철회** — 이제 와서 보면 잘못된 결정이라면 철회 + ADR 갱신 (단, 이번엔 amendment 누적 X — 127C 에서 hard reset)

긴급 스프린트 원칙: **deferred 다수 항목을 한꺼번에 정리**. 같은 함정 재발 방지.

---

### 범위 (착수 시점에 인벤토리 기준 확정, 현 시점 알려진 항목)

#### 알려진 처리 항목 (최소)

| ID (예상) | 제목 | 우선 처리 방안 |
|-----------|------|---------------|
| DD-001 | TASK-081 §D Cancelled (#055) 잔재 정리 | **즉시 실행** — task_registry / MS-010 / TASK-081.md / project_state / my_state / 메모리 일괄 |
| DD-002 | adapter → interface (#022 결정, MS-011 deferred) | **본 TASK 결정**: (a) 지금 실행 vs (b) 명시적 deferred 재확인 (timeline + risk_register 등록) |

#### 추가 항목 (127A 인벤토리에서 발굴 예정)

127A 산출 인벤토리에서 추가 식별된 모든 항목.

---

### 산출물

각 부채 항목별 처리 결과:

- **즉시 실행 항목**: stale 참조 일괄 갱신 커밋 (1~2건)
- **deferred 재확인 항목**: risk_register 신규 entry + timeline 명시 + 후속 트리거 등록
- **철회 항목**: 결정 철회 사유 기록 (단순 메모, ADR amendment 누적 X — 127C 에서 hard reset 으로 해소)
- 처리 결과 요약: `deferred_decisions_inventory.md` 의 각 항목에 처리 상태 기재

#### Adapter → Interface 결정 처리 (DD-002)

본 TASK 안에서 **즉시 실행 vs 명시적 deferred** 결정 필수. 현재 미해결 상태가 device 크레이트 결정 (127C) 의 토대를 흔든다.

선택지:
- **B1. 지금 실행** — `core/probe-adapter*` → `core/probe-interface*` 리네임 + RobotAdapter trait → FleetInterfacePort 리네임 + adapters/ → interfaces/ 디렉토리 통합. 본 TASK 안에서 1세션 mv 작업.
- **B2. 명시적 deferred** — MS-011 시점 timeline 명시. risk_register 에 "DD-002 미해소 시 device/interface 결정 토대 흔들림" 명시. 127C 에서 어떻게 처리할지 정해서 진행.
- **B3. 결정 자체 재검토** — adapter / interface 명명 결정 자체를 다시 본질 결정. (이 경우 127C 와 합쳐 ADR hard reset 시점에 같이 처리)

127A 인벤토리 + 영향도 검토 후 본 TASK 안에서 결정.

---

### Phase 분할 (#059 결정)

| Phase | 범위 | 세션 | 상태 |
|-------|------|------|------|
| **B0** | 운영 룰 명문화 (decision_authority_matrix Rule 1 + Rule 2) | #059 | ✅ Done |
| **B1** | DD-001/DD-005 stale 정리 (TASK-081.md + MS-010:235) | #059 | ✅ Done (ADR-013 amendment 박스 제거는 127C hands-off) |
| B2 | DD-002 B1 — `probe-adapter*` → `probe-interface*` 3 크레이트 리네임 (코드) | #060 (별도 세션 권장) | ⏳ Pending |
| B3 | DD-004 D2 — ADR-004/005/006/011/012 hard reset (ADR-013 은 127C) | #061 (별도 세션 권장) | ⏳ Pending |
| **B4** | DD-003/DD-006 deferred 재확인 룰 | #059 | ✅ Done (DD-006 은 TASK-126 으로 이미 해소된 stale 인벤토리, slot_common 메모리만 갱신) |
| B5 | docs sync + Done | B3 완료 세션 | ⏳ Pending |

### 검증 기준

- [x] 인벤토리 모든 entry 가 처리 상태 표기됨
- [x] DD-001 (TASK-081 §D 잔재) 전 위치 stale 참조 정리 (TASK-081.md 본문 재작성, MS-010:235 갱신)
- [x] DD-002 처리 방향 결정됨 = **B1 즉시 실행** (Phase B2 에서 코드 작업)
- [x] DD-004 처리 방향 결정됨 = **D2 전 ADR hard reset 정책화** (Phase B3 에서 ADR 작업)
- [x] DD-003 deferred 재확인 룰 명시 (slot_common 메모리 갱신 + Rule 2 적용)
- [x] DD-006 stale 확인 (TASK-126 으로 이미 해소)
- [ ] B2 (코드 리네임) + B3 (ADR hard reset) 완료 → 127C 시작에 토대 부족 없음

### Phase B0/B1/B4 결과 요약 (2026-04-25 #059)

**B0 — 운영 룰 명문화**:
- `.cowork/01_cowork_protocol/decision_authority_matrix.md` 끝에 "운영 룰 (Operational Rules)" 섹션 신설
- Rule 1 (ADR Hard Reset 원칙) + Rule 2 (Deferred Precedent 인용 금지) 등록
- 신규 ADR 부터 Rule 1 즉시 적용, 기존 amendment trail 은 B3 + 127C 에서 일괄 정리

**B1 — DD-001/005 stale 정리**:
- `tasks/TASK-081.md` 본문 재작성 — 상태 Cancelled, Phase 시리즈/의존/위험/검증 박스 제거, Cancel 사유와 호출처 영향만 보존
- `milestones/MS-010_Device_Attachment_Framework.md:235` 문장 갱신 — "TASK-081 §D 로 분리 — MS-010 Phase 3 직전" → "TASK-081 §D Cancelled, probe-device 단일 크레이트 영구 유지"
- ADR-013 amendment 박스 제거는 127C hands-off (TASK-127 §C hard rewrite 의 일부)

**B4 — DD-003/006 deferred 재확인**:
- DD-003 (slot_common): 외부 auto memory `~\memory\project_slot_common_pattern.md` 갱신 — 해제 트리거 명시 (MS-005 첫 plugin / MS-012 2번째 알고리즘) + Rule 2 적용 (precedent 인용 금지). MEMORY.md:17 인덱스도 동기화
- DD-006 (knowledge_base 인사이트 승격): TASK-126 (Done 2026-04-25 #055) 으로 이미 4건 승격 완료된 stale 인벤토리 항목. 인벤토리에 stale 표기

---

### 본 TASK 안에서 *하지 않는* 것

- **ADR 재작성** — 127C 의 작업 (단, 본 TASK 의 결정이 127C 의 입력이 됨)
- **device 크레이트 구조 결정** — 127C 의 작업
- **TASK-086 진입** — 127D 의 작업

---

### 다음 단계

127B 완료 후 → **TASK-127 §C (Device Crate Architecture Hard Reset)** 즉시 착수

---

## §C — Device Crate Architecture Hard Reset (긴급 스프린트) (옛 번호 `TASK-127C`)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-127 §C |
| 관련 Milestone | MS-010 (Device & Attachment Framework) |
| 관련 Intent | INT-003 |
| Phase 시리즈 | 127A → 127B (선행) → **127C (본)** → 127D |
| 담당 | Forge + Sage |
| 상태 | **Cancelled (2026-04-25 #060)** — TASK-128 (Architecture Refactoring) 산하로 흡수 |
| 의존 | TASK-127 §A (인벤토리), TASK-127 §B (부채 정리) |
| 시작 시점 | 127B 완료 직후 (취소됨) |
| Cancel 시점 | 2026-04-25 #060 |
| 참조 세션 | #057 (계획 수립), #060 (Cancel) |
| Cancel 사유 | device 크레이트 구조 결정 (F vs G) 의 전제가 본 TASK 진입 전 무너짐 — Probe Variant Hexagonal 룰북 미정 상태에서 4단 동치 (1 Port = 1 crate) 의 적용 범위 + 예외 정책 (probe-device 12 port 통합) 자체가 룰북 결정 항목. TASK-128 룰북 확정 후 재정의. |

---

### 의도

**deferred 부채가 정리된 깨끗한 토대 위에서** device 크레이트 구조 최종 결정 + ADR hard reset.

세션 #057 에서 비교한 옵션:

- **Option F** (현행 ADR-013 Amendment 2026-04-25) — 단일 `probe-device` + 12 슬롯 모듈. 운영 룰 가드 미명문화 → R-1 (heavy-dep 전파) / R-2 (숨은 결합) latent 위험
- **Option G** — 그룹별 7~8 크레이트 분할 (`probe-device` core + power/sensor/vision/actuator/io/safety/network). adapter precedent 인용은 deferred 결정 위에 있어 무효 → 127B 결과에 따라 정당화 재평가 필요

본 TASK 안에서 **F vs G 최종 결정** + **ADR-013 hard reset** (amendment 누적 trail 제거).

---

### Hard Reset 원칙 (Human 명시 지시)

- **이전 amendment 흔적 보존 X** — "원래부터 이 결정이었던 것처럼" ADR 재작성
- 보존 대상: 최종 결정 + 근거 + 운영 룰
- 제거 대상: Amendment 2026-04-18 / 2026-04-25 박스, 결정 변경 이력 trail
- ADR 번호: 결정 결과에 따라
  - **F 채택**: ADR-013 본문 hard reset (amendment 박스 제거 → 본문에 최종 룰 통합)
  - **G 채택**: 새 ADR 발행 + 기존 ADR-013 supersede 표기 1줄 / 또는 ADR-013 v3 hard rewrite

---

### 본질 결정 (착수 시 Essence Q&A 로 확정)

#### Q1. F vs G 최종 결정
- (F) 단일 `probe-device` + 운영 룰 강제
- (G) 그룹별 분할 (7~8 크레이트)
- (F') F 기반 + 부분 분리 (특정 슬롯만 별도 크레이트로 빼는 hybrid)

#### Q2. (G 또는 F' 채택 시) 그룹 / 분리 boundary
- 어떤 슬롯이 어느 그룹인가 (charger / wireless-charger / motor / mcu 같은 모호 슬롯 처리)
- 신규 카테고리 추가 시 그룹 결정 책임자 / 절차

#### Q3. 운영 룰 (F 또는 G 모두 필요)
- Heavy-dep 화이트리스트 / 블랙리스트
- 슬롯 간 직접 참조 visibility 룰 (`pub(crate)` 활용)
- 모듈/크레이트 추가 절차

#### Q4. ADR Hard Reset 형식
- ADR-013 본문 in-place rewrite vs 신규 ADR (예: ADR-016) 발행 + supersede
- 이전 Amendment 박스 (2026-04-18, 2026-04-25) 처리 방식

#### Q5. 코드 mv 작업 본 TASK 안 vs 분리
- F 채택 시: 코드 mv 0 (현 구조 유지)
- G 채택 시: 12 슬롯 모듈 → 7~8 그룹 크레이트 mv. 호출처 import 경로 갱신.
- 본 TASK 안에서 mv 까지 완료 vs 별도 TASK 분리

#### Q6. device 27 카테고리 → Probe Port 매핑 표
- 미매핑 12+ 카테고리 (AccessPoints, MotorControlUnits, Motors, PLC, Chargers, CCTV, Fans, ValveControllers, WirelessChargers, etc.) 의 향후 Port 흡수 계획
- 본 결정의 만숙기 비용 추정 (15~20 슬롯 가정)

#### Q7. 다른 카테고리 (alarm, interface, localization 등) 와의 일관성
- 127B 의 adapter → interface 결정 결과 반영
- 단일 Port 카테고리 (localization/perception/navigation) vs 복수 Port 카테고리 (device, interface) 룰 차이 명문화

---

### 산출물

#### 결정 산출물
- 최종 device 크레이트 구조 결정 (F / G / F')
- 운영 룰 명문화

#### 문서 산출물
- ADR hard reset 결과:
  - F 채택: ADR-013 본문 in-place rewrite (Amendment 박스 제거, 본문 통합)
  - G 채택: 신규 ADR (예: ADR-016 Device Crate Architecture) + ADR-013 supersede 표기
- `coding_convention.md` Appendix D (운영 룰)
- `core/probe-device/Cargo.toml` INVARIANT 코멘트 (heavy-dep 가드)
- 메모리 `project_slot_common_pattern.md` 갱신 (또는 폐기)

#### 코드 산출물 (G 채택 시)
- 12 슬롯 모듈 → 7~8 그룹 크레이트 mv
- 호출처 import 경로 갱신
- workspace member 갱신

---

### 검증 기준

- [ ] F / G / F' 중 하나 최종 결정 (재검토 X)
- [ ] ADR hard reset 완료 — Amendment trail 제거, 최종 결정만 본문에 기재
- [ ] 운영 룰 (Q3) 명문화 — `coding_convention.md` Appendix D + Cargo.toml INVARIANT
- [ ] (G 채택 시) workspace 빌드/테스트 회귀 0 (1432 tests 유지)
- [ ] clippy 0 / fmt clean
- [ ] 메모리 stale 정리

---

### 본 TASK 안에서 *하지 않는* 것

- **TASK-086 본 작업** — 127D 의 작업
- **DeviceFactory 구현** — 127D 의 작업
- **127B 처리 결과 재검토** — 127B 의 결정을 입력으로 사용

---

### 다음 단계

127C 완료 후 → **TASK-127 §D (TASK-086 DeviceFactory)** 즉시 착수

---

## §D — TASK-086 DeviceFactory (긴급 스프린트 마무리) (옛 번호 `TASK-127D`)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-127 §D (= TASK-086 본작업, 긴급 스프린트 컨텍스트) |
| 관련 Milestone | MS-010 (Device & Attachment Framework) Phase 3 |
| 관련 Intent | INT-003 |
| Phase 시리즈 | 127A → 127B → 127C (선행) → **127D (본)** |
| 담당 | Forge |
| 상태 | **Cancelled (2026-04-25 #060)** — TASK-128 (Architecture Refactoring) 산하로 흡수 |
| 의존 | TASK-127 §C (device 크레이트 구조 확정), TASK-082 (Done), TASK-081 §A/B/C (Done) |
| 시작 시점 | 127C 완료 직후 (취소됨) |
| Cancel 시점 | 2026-04-25 #060 |
| 참조 | ADR-006 §5 (설정 기반 조립), task_registry TASK-086 행, #060 (Cancel) |
| Cancel 사유 | DeviceFactory 의 구조가 device 크레이트 구조 (TASK-127 §C, Cancelled) + Hexagonal 룰북 (TASK-128) 의 직접 산물. 룰북 미정 상태 진행 시 새 stale precedent 위험. TASK-128 룰북 확정 후 MS-010 Phase 3 재계획 시 본 작업 재정의. |

---

### 의도

**deferred 부채가 정리되고 device 크레이트 구조가 hard reset 된 깨끗한 토대 위에서** TASK-086 DeviceFactory 본 작업 진입.

긴급 스프린트의 마무리 단계 — 본 TASK 가 끝나면 누적 부채 해소 + MS-010 Phase 3 진입 완료.

---

### 범위

- `ModelConfig.toml` 파싱 → 슬롯별 driver 인스턴스 조립
- `DeviceFactory` (또는 `AlgoFactory` 동반) — trait object 조립 책임
- `Box<dyn BmsPort>`, `Box<dyn ContactorPort>`, ... 등 12+ 슬롯 dispatch
- DeviceManager 와의 통합 (TASK-082 산출물 활용)
- Stub driver 등록 + (있다면) plugins/devices/ 의 실제 driver 등록 hook

---

### 본질 결정 (착수 시 Essence Q&A — 개수 미정, 본질 본위)

#### 잠정 후보 (착수 시점에 추가/삭제)

- 설정 형식: TOML 스키마 어떻게? (`[robot.devices.bms.driver = "linak-v2"]` 형태?)
- Driver 등록 방식: 정적 match arm vs 동적 registry?
- Feature flag 통합: `#[cfg(feature = "bms-linak")]` cfg-gated registration?
- 에러 처리: missing driver / config schema mismatch / instantiation failure
- Probe Stub vs 실제 driver 우선순위
- 신규 슬롯 추가 시 Factory 갱신 절차
- 127C 결정 (단일 vs 그룹 vs 분리) 에 따른 Factory import 구조

---

### 산출물 (예상)

- `core/probe-runtime/src/device_factory.rs` (또는 별도 크레이트)
- `ModelConfig` 파싱 코드
- 단위 테스트: 각 슬롯 dispatch / 미등록 driver 에러 / 잘못된 config 에러
- 통합 테스트: ModelConfig.toml → DeviceManager 등록 → DeviceTask cycle 동작
- ADR-006 §5 준수 검증

---

### 검증 기준

- [ ] Essence Q 전부 Human 승인
- [ ] Factory 가 12+ 슬롯 dispatch 동작 (Stub driver 기준)
- [ ] ModelConfig.toml schema 문서화
- [ ] 신규 슬롯 추가 시 변경점 명확 (절차 문서화)
- [ ] workspace tests +N (단위 + 통합)
- [ ] clippy 0 / fmt clean
- [ ] task_registry TASK-086 → Done 전환

---

### 본 TASK 후 (긴급 스프린트 종료)

- TASK-127 §A–D 4개 안에 누적 부채 전량 해소 + DeviceFactory 진입 완료 → 긴급 스프린트 성공 (Human 평가 기준)
- 다음 후보: TASK-087 (probe-device-virtual) / TASK-088 (Robot Server 단일 바이너리) / TASK-014 (PostgreSQL) / MS-005 등
