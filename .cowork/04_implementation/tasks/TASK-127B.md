# TASK-127B — Deferred Decision Resolution (긴급 스프린트)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-127B |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 관련 Intent | 전 Intent (cowork 운영) |
| Phase 시리즈 | TASK-127A (선행) → **127B (본)** → 127C → 127D |
| 담당 | Forge |
| 상태 | **Cancelled (2026-04-25 #060)** — TASK-128 (Architecture Refactoring) 산하로 흡수 |
| 의존 | TASK-127A (인벤토리, Done #058) |
| 시작 시점 | 2026-04-25 #059 |
| Cancel 시점 | 2026-04-25 #060 |
| 참조 세션 | #057 (계획) · #058 (127A Done) · #059 (B0/B1/B4 Done) · **#060 (Cancel — 5 hexagon 발견 + Hexagonal 변종 룰북 미정 발견)** |
| Cancel 사유 | 본 TASK 의 전제 (단순 명명 정정 + ADR amendment 정리) 가 #060 발견들로 기반 부족: (1) Adapter/Interface/Port 단어 정의 불일치, (2) Hexagonal 정통 driving/driven 이 Probe 양방향 도메인에 부적합, (3) Strategy/Adapter Pattern 분류축 혼합, (4) 5 hexagon 모델 (fleet/robot/simulator/agent/host) 의 비대칭 분류 미반영. 룰북 미정 상태에서 코드 mv/rename 강행 시 새 stale precedent 생성 위험. |
| 산출물 보존 | **B0/B1/B4 Done 산출물 보존** — TASK-128 룰북 결정 시 재참고/재흡수 |
| Human 결정 (#059, 보존) | DD-002 = B1 즉시 실행 / DD-004 = D2 전 ADR hard reset 정책화 → **두 결정 모두 TASK-128 룰북 확정 후 재검토 (현 시점 보류)** |

---

## 의도

127A 인벤토리 기반으로 **deferred 결정 부채 전량 처리**. 처리 방식은 항목별로 3가지 중 하나 선택:

1. **즉시 실행** — 결정된 변경을 지금 적용 (코드 mv / 문서 sync / 메모리 갱신)
2. **명시적 deferred 재확인** — 정말 미뤄야 할 사정이 있으면 timeline 명시 + risk_register 등록
3. **결정 철회** — 이제 와서 보면 잘못된 결정이라면 철회 + ADR 갱신 (단, 이번엔 amendment 누적 X — 127C 에서 hard reset)

긴급 스프린트 원칙: **deferred 다수 항목을 한꺼번에 정리**. 같은 함정 재발 방지.

---

## 범위 (착수 시점에 인벤토리 기준 확정, 현 시점 알려진 항목)

### 알려진 처리 항목 (최소)

| ID (예상) | 제목 | 우선 처리 방안 |
|-----------|------|---------------|
| DD-001 | TASK-081D Cancelled (#055) 잔재 정리 | **즉시 실행** — task_registry / MS-010 / TASK-081D.md / project_state / my_state / 메모리 일괄 |
| DD-002 | adapter → interface (#022 결정, MS-011 deferred) | **본 TASK 결정**: (a) 지금 실행 vs (b) 명시적 deferred 재확인 (timeline + risk_register 등록) |

### 추가 항목 (127A 인벤토리에서 발굴 예정)

127A 산출 인벤토리에서 추가 식별된 모든 항목.

---

## 산출물

각 부채 항목별 처리 결과:

- **즉시 실행 항목**: stale 참조 일괄 갱신 커밋 (1~2건)
- **deferred 재확인 항목**: risk_register 신규 entry + timeline 명시 + 후속 트리거 등록
- **철회 항목**: 결정 철회 사유 기록 (단순 메모, ADR amendment 누적 X — 127C 에서 hard reset 으로 해소)
- 처리 결과 요약: `deferred_decisions_inventory.md` 의 각 항목에 처리 상태 기재

### Adapter → Interface 결정 처리 (DD-002)

본 TASK 안에서 **즉시 실행 vs 명시적 deferred** 결정 필수. 현재 미해결 상태가 device 크레이트 결정 (127C) 의 토대를 흔든다.

선택지:
- **B1. 지금 실행** — `core/probe-adapter*` → `core/probe-interface*` 리네임 + RobotAdapter trait → FleetInterfacePort 리네임 + adapters/ → interfaces/ 디렉토리 통합. 본 TASK 안에서 1세션 mv 작업.
- **B2. 명시적 deferred** — MS-011 시점 timeline 명시. risk_register 에 "DD-002 미해소 시 device/interface 결정 토대 흔들림" 명시. 127C 에서 어떻게 처리할지 정해서 진행.
- **B3. 결정 자체 재검토** — adapter / interface 명명 결정 자체를 다시 본질 결정. (이 경우 127C 와 합쳐 ADR hard reset 시점에 같이 처리)

127A 인벤토리 + 영향도 검토 후 본 TASK 안에서 결정.

---

## Phase 분할 (#059 결정)

| Phase | 범위 | 세션 | 상태 |
|-------|------|------|------|
| **B0** | 운영 룰 명문화 (decision_authority_matrix Rule 1 + Rule 2) | #059 | ✅ Done |
| **B1** | DD-001/DD-005 stale 정리 (TASK-081D.md + MS-010:235) | #059 | ✅ Done (ADR-013 amendment 박스 제거는 127C hands-off) |
| B2 | DD-002 B1 — `probe-adapter*` → `probe-interface*` 3 크레이트 리네임 (코드) | #060 (별도 세션 권장) | ⏳ Pending |
| B3 | DD-004 D2 — ADR-004/005/006/011/012 hard reset (ADR-013 은 127C) | #061 (별도 세션 권장) | ⏳ Pending |
| **B4** | DD-003/DD-006 deferred 재확인 룰 | #059 | ✅ Done (DD-006 은 TASK-126 으로 이미 해소된 stale 인벤토리, slot_common 메모리만 갱신) |
| B5 | docs sync + Done | B3 완료 세션 | ⏳ Pending |

## 검증 기준

- [x] 인벤토리 모든 entry 가 처리 상태 표기됨
- [x] DD-001 (TASK-081D 잔재) 전 위치 stale 참조 정리 (TASK-081D.md 본문 재작성, MS-010:235 갱신)
- [x] DD-002 처리 방향 결정됨 = **B1 즉시 실행** (Phase B2 에서 코드 작업)
- [x] DD-004 처리 방향 결정됨 = **D2 전 ADR hard reset 정책화** (Phase B3 에서 ADR 작업)
- [x] DD-003 deferred 재확인 룰 명시 (slot_common 메모리 갱신 + Rule 2 적용)
- [x] DD-006 stale 확인 (TASK-126 으로 이미 해소)
- [ ] B2 (코드 리네임) + B3 (ADR hard reset) 완료 → 127C 시작에 토대 부족 없음

## Phase B0/B1/B4 결과 요약 (2026-04-25 #059)

**B0 — 운영 룰 명문화**:
- `.cowork/01_cowork_protocol/decision_authority_matrix.md` 끝에 "운영 룰 (Operational Rules)" 섹션 신설
- Rule 1 (ADR Hard Reset 원칙) + Rule 2 (Deferred Precedent 인용 금지) 등록
- 신규 ADR 부터 Rule 1 즉시 적용, 기존 amendment trail 은 B3 + 127C 에서 일괄 정리

**B1 — DD-001/005 stale 정리**:
- `tasks/TASK-081D.md` 본문 재작성 — 상태 Cancelled, Phase 시리즈/의존/위험/검증 박스 제거, Cancel 사유와 호출처 영향만 보존
- `milestones/MS-010_Device_Attachment_Framework.md:235` 문장 갱신 — "TASK-081D 로 분리 — MS-010 Phase 3 직전" → "TASK-081D Cancelled, probe-device 단일 크레이트 영구 유지"
- ADR-013 amendment 박스 제거는 127C hands-off (TASK-127C hard rewrite 의 일부)

**B4 — DD-003/006 deferred 재확인**:
- DD-003 (slot_common): 외부 auto memory `~\memory\project_slot_common_pattern.md` 갱신 — 해제 트리거 명시 (MS-005 첫 plugin / MS-012 2번째 알고리즘) + Rule 2 적용 (precedent 인용 금지). MEMORY.md:17 인덱스도 동기화
- DD-006 (knowledge_base 인사이트 승격): TASK-126 (Done 2026-04-25 #055) 으로 이미 4건 승격 완료된 stale 인벤토리 항목. 인벤토리에 stale 표기

---

## 본 TASK 안에서 *하지 않는* 것

- **ADR 재작성** — 127C 의 작업 (단, 본 TASK 의 결정이 127C 의 입력이 됨)
- **device 크레이트 구조 결정** — 127C 의 작업
- **TASK-086 진입** — 127D 의 작업

---

## 다음 단계

127B 완료 후 → **TASK-127C (Device Crate Architecture Hard Reset)** 즉시 착수
