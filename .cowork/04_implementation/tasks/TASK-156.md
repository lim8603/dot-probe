# TASK-156 — 로봇↔CAD 프레임 정합 (N-점 대응 SE(2) 강체변환)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-156 |
| 관련 Milestone | MS-012 (Advanced Localization Algorithms) |
| 관련 ADR | ADR-027 (로봇 프레임 → CAD 기준 프레임 정적 정합) |
| 담당 | Forge |
| 상태 | **Planned (#106 신설)** |
| 의존 | ADR-027 · ADR-011(LocalizationPort) · ADR-024(Map=CAD 프레임) · ADR-026(sans-IO) |

---

## 개요

각 localization 알고리즘이 자기 프레임에서 내는 pose를 **CAD 기준 프레임**(ADR-024 `Map`)으로 올리는 정적 정합 층. 맵 전역에 골고루 분포한 N개 제어점의 대응(CAD ↔ 로봇 프레임)에서 SE(2) 강체변환을 세워 저장하고, 입력 pose에 순수 변환으로 적용한다. A1 fusion(소스 선택)과 직교하며 그보다 선행하는 층. ADR-027 결정을 이행한다.

## 산출물 (제안 — 구현 시 확정)

**① 정합 값 객체 + 추정 (순수, sans-IO)**
- `FrameTransform2D { rotation: f64, translation: (f64, f64) }` — SE(2) 강체(스케일 1 고정). `apply(&self, pose: Pose) -> Pose` (`p' = R·p + t`, `θ' = θ + rotation`), `inverse()`, `identity()`.
- `estimate_rigid_se2(correspondences: &[(Point2, Point2)]) -> Result<FrameTransform2D, RegistrationError>` — 폐형 최소제곱(2D Umeyama/Kabsch: 중심화 → 2×2 상관행렬 SVD → `R`, 이어 `t`). 반복·난수 없는 결정론적 해(ADR-026).
- `RegistrationError` (`#[non_exhaustive]`, ADR-019): `TooFewPoints`(<3) · `Degenerate`(공선 근접, 조건수 임계) · …
- 잔차: `residual_rms(&transform, &correspondences) -> f64`.

**② 제어점 수집 + 점별 평균**
- `ControlPointSampler` — 점당 M샘플 누적, `PoseQuality::Tracking`만 채택, `k·σ` 이상치 게이팅 → 점당 1 대응 산출.
- (수집 트리거·운영자 UX는 MS-007/관제 연동 — 본 TASK는 도메인 계층까지)

**③ 정합 아티팩트 + 유효성**
- `FrameRegistration { transform, residual_rms, point_count, calibrated_at, source_frame, map_id }` — `(robot, algorithm-frame, map)` 키.
- `is_valid(&self, policy) -> bool` — 잔차 임계·점수·staleness. `Degenerate`/stale은 무효.
- 저장 바인딩(로봇 config vs 정합 store)은 구현 시 결정.

**④ 파이프라인 적용 지점**
- LocalizationPort 출력 후·fusion 전에 `transform.apply(pose)` 순수 단계 삽입. fusion 소스별로 프레임이 다를 수 있으므로 소스별 정합 적용 후 랭킹.

## 조각

| S | 무엇 |
|---|---|
| S1 | 여러 점의 짝에서 로봇 좌표와 도면 좌표 사이의 변환을 구한다(산출물 ①) |
| S2 | 기준점을 재서 평균 내고, 변환과 오차를 저장한다(산출물 ② · ③) |
| S3 | 위치 추정이 낸 값에 변환을 적용해 관제로 보낸다(산출물 ④) |

## 범위 경계

- **동적 드리프트 보정**(연속 앵커 기반 변환 갱신) = 범위 밖, 후속(ADR-027 Option D, fusion.rs 주석 나머지 절반).
- **3D 정합** = 범위 밖(실내 2D 비지리 CAD, ADR-023 범위).
- **무효/stale 정합 → 품질 강등 결선**(A1 "프레임 신선도" 축) = 후속(본 TASK는 `is_valid`까지, fusion 강등 결선은 별도).
- 제어점 수집 운영자 UX(관제/편집기 연동) = MS-007 후속.

## 수락 기준 (제안)

- `estimate_rigid_se2`가 알려진 합성 변환을 노이즈 없는 대응에서 정확 복원(회전+병진, 스케일 불변) · 노이즈 대응에서 잔차 최소화.
- 공선/2점 미만 대응 → `Degenerate`/`TooFewPoints` 거부(퇴화 방어).
- `apply`가 pose 위치+방향을 올바르게 변환(왕복 `apply`∘`inverse` = 항등, 부동소수 허용오차 내).
- 결정론: 동일 대응 → 동일 변환(반복 실행 diff=0, ADR-026 게이트 관용구).
- 점별 평균이 Tracking 외 샘플·이상치를 배제.

## 관련

- ADR-027(결정) · MS-012 · A1 fusion(#106 `fusion.rs`, 직교 선행 층) · #076 초기 위치 지정(상보) · KB(정합 관용구 승격 후보).
