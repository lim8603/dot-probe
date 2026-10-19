# TASK-127A — Deferred Decision Audit (긴급 스프린트)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-127A |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 관련 Intent | 전 Intent (cowork 운영) |
| Phase 시리즈 | **TASK-127A → 127B → 127C → 127D** (긴급 스프린트, 본 시리즈 안에 누적 부채 전량 해소) |
| 담당 | Forge + Sage |
| 상태 | **Done (2026-04-25 #058)** |
| 의존 | — |
| 시작 시점 | 세션 #058 (착수 즉시) |
| 참조 세션 | #057 (계획 수립) · **#058 (실행 + Done)** |
| 산출물 | `.cowork/06_evolution/deferred_decisions_inventory.md` (신규, 6 entries: DD-001~006) (#327 삭제 · git 이력) |

---

## 배경 (왜 긴급 스프린트인가)

세션 #057 진행 중 **deferred 결정이 stale precedent 로 잘못 인용되어 새 결정의 토대를 무너뜨리는 사례 2건** 발견:

1. **TASK-081D Cancelled (#055)** 가 task_registry/MS-010 등에 Planned 로 잔존 → 세션 #057 초입에 "TASK-086 prerequisite" 로 잘못 인용됨
2. **adapter → interface 결정 (#022)** 이 MS-011 시점으로 deferred 된 채 `core/probe-adapter*` 형태가 잔존 → 세션 #057 device 크레이트 결정에서 "G 옵션 정당화 precedent" 로 잘못 인용됨

**메타 패턴**: YAGNI 명목으로 "나중에" 처리하기로 한 결정들이 (a) 기록만 남고 실행 미뤄지고 (b) 시간 경과 후 잊혀지고 (c) 미실행 잔재가 "현 상태" 로 보여 새 결정의 precedent 로 사용되며 (d) 잘못된 토대 위에 새 결정이 쌓임.

**긴급 스프린트 목표**: TASK-127A~D 4개 안에 누적된 deferred 부채 전량 가시화 → 처리 → device 크레이트 구조 최종 결정 → TASK-086 본 작업 진입.

---

## 의도

`.cowork/` 전반에서 **결정만 되고 실행 미뤄진 항목** 을 빠짐없이 식별하고 단일 인벤토리로 가시화한다. 이후 TASK (127B) 에서 인벤토리 기반으로 일괄 정리 가능하도록 정보를 충분히 수집한다.

---

## 범위

### 검색 대상
- `.cowork/03_design_artifacts/adrs/` 전 ADR — Amendment / "예정" / "향후" / "MS-XXX 시점" 표현
- `.cowork/04_implementation/milestones/MS-*.md` 후속 진화 / Open Risks 섹션
- `.cowork/04_implementation/tasks/TASK-*.md` 상태 = Planned 이지만 의존이 모두 Done 인 것
- `.cowork/04_implementation/task_registry.md` Cancelled 결정의 잔존 행
- `.cowork/06_evolution/risk_register.md` Open Risk 중 처리 미정
- `.cowork/06_evolution/project_state.md` Open Issues / 핸드오프 메모
- `.cowork/06_evolution/knowledge_base.md` Pending 인사이트
- 메모리 `MEMORY.md` "예정 / pending / 갱신 예정" 표현

### 식별 항목 (각 부채마다)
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

## 산출물

- `.cowork/06_evolution/deferred_decisions_inventory.md` (신규) — 위 표 형식의 인벤토리
- 인벤토리 entry 수: **최소 5건 이상 식별** (현재 알려진 2건 + 추가 발굴)
- TASK-127B 시작에 충분한 정보 (위치 / 영향 / 처리 후보)

---

## 검증 기준

- [x] 알려진 2건 (TASK-081D Cancelled 잔재 = DD-001, adapter → interface deferred = DD-002) 인벤토리에 포함
- [x] cowork 전체 검색으로 추가 deferred 항목 ≥ 3건 발굴 — **DD-003 (slot-common) / DD-004 (Amendment 정책 적용 범위) / DD-005 (probe-device 분리 vs 유지 번복) / DD-006 (knowledge_base 인사이트 승격) 4건 추가, 총 6건**
- [x] 각 항목이 위치 / 영향 / 처리 후보까지 기록되어 127B 가 즉시 실행 가능 (8필드 + 정확 좌표)
- [x] Sage 리뷰 1회 (인벤토리 누락 점검) — Explore 서브에이전트 5영역 검증, 누락 0건. ADR-004:160 / ADR-011:121 좌표 보강, DD-006 메모리 위치 정정 (외부 auto memory)

## 결과 요약

- **DD-001~006 (6건)** 인벤토리화 완료
- **127B 시작 시 Human 결정 포인트 2개**: DD-002 (B1/B2/B3) + DD-004 (D1/D2/D3/D4)
- **즉시 처리 가능**: DD-001 / DD-005 (127B 에서 일괄 정리)
- **다음 MS 위임**: DD-003 / DD-006 (deferred 재확인 룰만 추가)
- **코드 변경**: 0
- **Human 승인**: 2026-04-25 #058

---

## 본 TASK 안에서 *하지 않는* 것

- **부채 처리 자체** — 127B 의 작업
- **ADR 재작성** — 127C 의 작업
- **device 크레이트 결정** — 127C 의 작업
- **TASK-086 진입** — 127D 의 작업

---

## 다음 단계

127A 완료 후 → **TASK-127B (Deferred Decision Resolution)** 즉시 착수
