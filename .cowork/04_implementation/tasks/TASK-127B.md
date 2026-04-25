# TASK-127B — Deferred Decision Resolution (긴급 스프린트)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-127B |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 관련 Intent | 전 Intent (cowork 운영) |
| Phase 시리즈 | TASK-127A (선행) → **127B (본)** → 127C → 127D |
| 담당 | Forge |
| 상태 | **Planned** |
| 의존 | TASK-127A (인벤토리) |
| 시작 시점 | 127A 완료 직후 |
| 참조 세션 | #057 (계획 수립) |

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

## 검증 기준

- [ ] 인벤토리 모든 entry 가 처리 상태 (Done / Deferred-explicit / Withdrawn) 표기됨
- [ ] DD-001 (TASK-081D 잔재) 전 위치 stale 참조 0건
- [ ] DD-002 (adapter → interface) 처리 방향 (B1/B2/B3) 결정됨
- [ ] 새로 추가된 deferred 항목은 모두 risk_register / timeline 명시
- [ ] 본 TASK 후 127C 시작에 토대 부족 없음

---

## 본 TASK 안에서 *하지 않는* 것

- **ADR 재작성** — 127C 의 작업 (단, 본 TASK 의 결정이 127C 의 입력이 됨)
- **device 크레이트 구조 결정** — 127C 의 작업
- **TASK-086 진입** — 127D 의 작업

---

## 다음 단계

127B 완료 후 → **TASK-127C (Device Crate Architecture Hard Reset)** 즉시 착수
