# TASK-036: LocalizationFusion 프레임워크 (다중 소스 선택/퓨전 구조)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-036 |
| 관련 Milestone | MS-004 (Phase 4) |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-09 |
| 세션 | #020 |
| 의존 | TASK-035 |
| 관련 ADR | ADR-011 (LocalizationPort Contract) |

---

## 의도

여러 `LocalizationPort` 구현체 (반사판, SLAM, 오도메트리 등)를 입력받아 하나의 fused 포즈를 출력하는 프레임워크. 자체도 `LocalizationPort`를 구현하여 런타임에 투명하게 교체 가능.

**현재 스코프**: priority-based source selection (PoseQuality 기반 fallback 체인)
**이후 확장 (MS-012 이후)**: SLAM + 반사판 가중 퓨전, drift 보정, Dynamic TF

## 재정의 배경

원래 SBRH 하이브리드 (반사판 주 + SLAM 보조)였으나:
- "반사판 + SLAM" (반사판 주) 방향은 인프라 종속 → 기각
- "SLAM + 반사판" (SLAM 주) 방향이 실용적이나, SLAM 구현체가 MS-012에 있어 순환 의존
- 프레임워크 구조만 먼저 구현하고, 실제 퓨전은 MS-012 이후

## 핵심 스코프

### 1. LocalizationFusion 구현체
- `Vec<Box<dyn LocalizationPort>>` 소스 목록 (우선순위 순)
- 매 사이클: 모든 소스에 input 전달 → PoseQuality 기반 best 선택
- Tracking > Degraded > Lost 우선순위
- 동일 Quality면 우선순위 순서 사용

### 2. FusionConfig
- fallback 정책 (strict: 최고 quality만 / relaxed: 일정 시간 이전 소스 유지)
- source timeout: 특정 소스가 N 사이클 Lost이면 건너뛰기

### 3. 진단 출력
- 현재 active source 이름
- 각 소스별 최신 PoseQuality

## 스코프 밖

| 항목 | 시점 |
|------|------|
| SLAM 구현체 | MS-012 (TASK-042/043/113/114) |
| 가중 퓨전 (EKF/complementary filter) | MS-012 이후 |
| Dynamic TF (SLAM↔반사판 프레임 보정) | MS-012 이후 |
| TransformTree (map→odom→base_link) | TASK-038 |

## 산출물

- `algorithms/probe-localization/src/fusion.rs` — LocalizationFusion
- 단위 테스트: source selection, fallback, timeout
