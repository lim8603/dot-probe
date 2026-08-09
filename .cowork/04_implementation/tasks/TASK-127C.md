# TASK-127C — Device Crate Architecture Hard Reset (긴급 스프린트)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-127C |
| 관련 Milestone | MS-010 (Device & Attachment Framework) |
| 관련 Intent | INT-003 |
| Phase 시리즈 | 127A → 127B (선행) → **127C (본)** → 127D |
| 담당 | Forge + Sage |
| 상태 | **Cancelled (2026-04-25 #060)** — TASK-128 (Architecture Refactoring) 산하로 흡수 |
| 의존 | TASK-127A (인벤토리), TASK-127B (부채 정리) |
| 시작 시점 | 127B 완료 직후 (취소됨) |
| Cancel 시점 | 2026-04-25 #060 |
| 참조 세션 | #057 (계획 수립), #060 (Cancel) |
| Cancel 사유 | device 크레이트 구조 결정 (F vs G) 의 전제가 본 TASK 진입 전 무너짐 — Probe Variant Hexagonal 룰북 미정 상태에서 4단 동치 (1 Port = 1 crate) 의 적용 범위 + 예외 정책 (probe-device 12 port 통합) 자체가 룰북 결정 항목. TASK-128 룰북 확정 후 재정의. |

---

## 의도

**deferred 부채가 정리된 깨끗한 토대 위에서** device 크레이트 구조 최종 결정 + ADR hard reset.

세션 #057 에서 비교한 옵션:

- **Option F** (현행 ADR-013 Amendment 2026-04-25) — 단일 `probe-device` + 12 슬롯 모듈. 운영 룰 가드 미명문화 → R-1 (heavy-dep 전파) / R-2 (숨은 결합) latent 위험
- **Option G** — 그룹별 7~8 크레이트 분할 (`probe-device` core + power/sensor/vision/actuator/io/safety/network). adapter precedent 인용은 deferred 결정 위에 있어 무효 → 127B 결과에 따라 정당화 재평가 필요

본 TASK 안에서 **F vs G 최종 결정** + **ADR-013 hard reset** (amendment 누적 trail 제거).

---

## Hard Reset 원칙 (Human 명시 지시)

- **이전 amendment 흔적 보존 X** — "원래부터 이 결정이었던 것처럼" ADR 재작성
- 보존 대상: 최종 결정 + 근거 + 운영 룰
- 제거 대상: Amendment 2026-04-18 / 2026-04-25 박스, 결정 변경 이력 trail
- ADR 번호: 결정 결과에 따라
  - **F 채택**: ADR-013 본문 hard reset (amendment 박스 제거 → 본문에 최종 룰 통합)
  - **G 채택**: 새 ADR 발행 + 기존 ADR-013 supersede 표기 1줄 / 또는 ADR-013 v3 hard rewrite

---

## 본질 결정 (착수 시 Essence Q&A 로 확정)

### Q1. F vs G 최종 결정
- (F) 단일 `probe-device` + 운영 룰 강제
- (G) 그룹별 분할 (7~8 크레이트)
- (F') F 기반 + 부분 분리 (특정 슬롯만 별도 크레이트로 빼는 hybrid)

### Q2. (G 또는 F' 채택 시) 그룹 / 분리 boundary
- 어떤 슬롯이 어느 그룹인가 (charger / wireless-charger / motor / mcu 같은 모호 슬롯 처리)
- 신규 카테고리 추가 시 그룹 결정 책임자 / 절차

### Q3. 운영 룰 (F 또는 G 모두 필요)
- Heavy-dep 화이트리스트 / 블랙리스트
- 슬롯 간 직접 참조 visibility 룰 (`pub(crate)` 활용)
- 모듈/크레이트 추가 절차

### Q4. ADR Hard Reset 형식
- ADR-013 본문 in-place rewrite vs 신규 ADR (예: ADR-016) 발행 + supersede
- 이전 Amendment 박스 (2026-04-18, 2026-04-25) 처리 방식

### Q5. 코드 mv 작업 본 TASK 안 vs 분리
- F 채택 시: 코드 mv 0 (현 구조 유지)
- G 채택 시: 12 슬롯 모듈 → 7~8 그룹 크레이트 mv. 호출처 import 경로 갱신.
- 본 TASK 안에서 mv 까지 완료 vs 별도 TASK 분리

### Q6. device 27 카테고리 → Probe Port 매핑 표
- 미매핑 12+ 카테고리 (AccessPoints, MotorControlUnits, Motors, PLC, Chargers, CCTV, Fans, ValveControllers, WirelessChargers, etc.) 의 향후 Port 흡수 계획
- 본 결정의 만숙기 비용 추정 (15~20 슬롯 가정)

### Q7. 다른 카테고리 (alarm, interface, localization 등) 와의 일관성
- 127B 의 adapter → interface 결정 결과 반영
- 단일 Port 카테고리 (localization/perception/navigation) vs 복수 Port 카테고리 (device, interface) 룰 차이 명문화

---

## 산출물

### 결정 산출물
- 최종 device 크레이트 구조 결정 (F / G / F')
- 운영 룰 명문화

### 문서 산출물
- ADR hard reset 결과:
  - F 채택: ADR-013 본문 in-place rewrite (Amendment 박스 제거, 본문 통합)
  - G 채택: 신규 ADR (예: ADR-016 Device Crate Architecture) + ADR-013 supersede 표기
- `coding_convention.md` Appendix D (운영 룰)
- `core/probe-device/Cargo.toml` INVARIANT 코멘트 (heavy-dep 가드)
- 메모리 `project_slot_common_pattern.md` 갱신 (또는 폐기)

### 코드 산출물 (G 채택 시)
- 12 슬롯 모듈 → 7~8 그룹 크레이트 mv
- 호출처 import 경로 갱신
- workspace member 갱신

---

## 검증 기준

- [ ] F / G / F' 중 하나 최종 결정 (재검토 X)
- [ ] ADR hard reset 완료 — Amendment trail 제거, 최종 결정만 본문에 기재
- [ ] 운영 룰 (Q3) 명문화 — `coding_convention.md` Appendix D + Cargo.toml INVARIANT
- [ ] (G 채택 시) workspace 빌드/테스트 회귀 0 (1432 tests 유지)
- [ ] clippy 0 / fmt clean
- [ ] 메모리 stale 정리

---

## 본 TASK 안에서 *하지 않는* 것

- **TASK-086 본 작업** — 127D 의 작업
- **DeviceFactory 구현** — 127D 의 작업
- **127B 처리 결과 재검토** — 127B 의 결정을 입력으로 사용

---

## 다음 단계

127C 완료 후 → **TASK-127D (TASK-086 DeviceFactory)** 즉시 착수
