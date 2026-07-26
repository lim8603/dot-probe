# Architecture Decision Record — ADR-027

## ADR ID
`ADR-027`

## 제목
로봇 프레임 → CAD 기준 프레임 정적 정합 — N-점 대응 SE(2) 강체변환(점별 평균, 저장·적용)

## 상태
Accepted

## 날짜
2026-07-23

## 결정자
lim8603 (Master)

---

## Context (맥락)

각 localization 알고리즘(반사판 삼각측량·SLAM 등)은 **자기 프레임**에서 pose를 낸다 — 센서 장착 위치와 알고리즘 내부 원점(반사판 맵 원점·SLAM 맵 원점)에 종속된 좌표계다. 반면 시스템의 권위 프레임은 **CAD 기준 프레임**(ADR-024의 `Map` — 운영자가 레이아웃·존·노드를 그리는 좌표계)이다.

localization pose를 항법·교통 관제·화면 표시에 쓰려면 그 pose를 CAD 프레임으로 올려야 한다. 두 프레임 사이에는 **(준)정적 강체 변환**이 존재한다. 지금까지 이 변환은 암묵(원점 일치 가정)으로 남아 있었고, [fusion.rs](../../plugins/strategies/localizations/probe-localization-reflector/src/fusion.rs)의 future-extension 주석이 *"Dynamic TF between SLAM and reflector frames"* · *"Drift correction with absolute anchors"* 를 MS-012+ 미래 확장으로만 표기해 두었다.

#106의 A1(fusion 소스 랭킹)은 "여러 소스 중 **어느 것을 신뢰**하냐"를 다룬다. 그러나 **프레임 정합이 틀어지면 랭킹이 아무리 옳아도 pose가 틀린다** — 정합은 랭킹과 직교하되 **선행하는 층**이다. 본 ADR은 그 정합 층을 정적 방식으로 확정한다.

산업 AGV 현장 관용(반사판/SLAM 초기 정합)은 맵 전역에 분포한 **다점 대응 최소제곱**으로 프레임 변환을 세운다. Master가 기술한 방식이 정확히 이것이다: CAD 기준좌표계를 고정하고, 맵 전역에 골고루 분포한 8개 제어점에서 로봇/센서 프레임 좌표를 수집→점별 평균(노이즈 저감)→저장했다가, 로봇좌표가 올라오면 CAD 프레임으로 변환.

## Decision Drivers (결정 요인)

- 기준정보(CAD) SSOT와 로봇 실측 프레임의 정합은 항법·교통·표시 정확도의 **전제 조건**이다.
- Simulation-First(INT-002) + sans-IO(ADR-026): 프레임 변환을 순수 함수로 두면 재생·타임트래블·property 테스트가 공짜다.
- 두 프레임 모두 **metric(미터)** — 스케일 자유도는 물리적으로 불필요하며 오히려 센서 오차를 흡수해 문제를 가린다.
- 폐형(closed-form) 최소제곱은 결정론적(반복·난수 없음)이라 ADR-026 규율과 정합한다.

## Options Considered (검토한 옵션)

### Option A: 정적 N-점 대응 SE(2) 강체변환 (채택)
맵 전역 분포 N개(권장 ≥8) 제어점에서 CAD 좌표 ↔ 로봇 프레임 좌표 대응을 수집(점별 M샘플 평균), 폐형 최소제곱으로 SE(2) 강체변환(회전+병진, 스케일 1 고정)을 추정·저장. 입력 pose에 순수 변환으로 적용.

### Option B: Similarity 변환 (스케일 자유) — 기각
스케일 d.o.f.를 추정하면 계통 스케일 오차를 흡수하지만, 두 프레임이 모두 metric이라 스케일=1이 물리적으로 옳다. 스케일 자유는 **센서/오도메트리 이상을 정상 정합으로 위장**시켜 진단을 가린다.

### Option C: Affine/Shear 포함 — 기각
전단(shear)은 강체 로봇의 프레임 관계로 비물리적. 과적합으로 잔차만 줄고 외삽이 틀어진다.

### Option D: 동적 드리프트 보정 (연속 앵커 기반) — 범위 밖(후속)
본 ADR은 **정적 정합**만 확정한다. 주행 중 연속 앵커로 변환을 갱신하는 동적 보정(fusion.rs 주석의 나머지 절반)은 후속 확장으로 남긴다.

---

## Decision (결정)

**로봇 프레임 → CAD 기준 프레임 변환을 정적 N-점 대응 SE(2) 강체변환으로 세운다.**

1. **변환 클래스** = SE(2) 강체(회전 `R` + 병진 `t`, **스케일 1 고정**). 적용: `p_cad = R · p_robot + t`, 방향은 `θ_cad = θ_robot + angle(R)`. probe-robot `Pose { x, y, theta }` 와 정합.
2. **대응 수집** = 맵 전역에 **골고루 분포**한 `N`개(권장 ≥8, **최소 비공선 3점**) 제어점. 각 점에서 `M`개 샘플을 평균해 점당 1 대응(CAD_i ↔ robot_i) 생성. 샘플은 `PoseQuality::Tracking`만 채택하고 `k·σ` 이상치를 게이팅.
3. **추정** = 폐형 최소제곱(2D Umeyama/Kabsch — 중심화 → 상관행렬 SVD → `R`, 이어 `t`). 반복·난수 없는 결정론적 해. **잔차 RMS·점수·타임스탬프**를 정합 아티팩트에 함께 저장.
4. **아키텍처 위치** = LocalizationPort 출력 **후**, fusion/소비 **전**에 적용하는 **순수 변환 단계**(sans-IO, ADR-026 — `apply(transform, pose) → pose` 는 I/O·시계·난수 없는 순수 함수). 정합 아티팩트(변환 + 메타)는 로봇-localization 조립부가 소유. **A1 fusion과 직교**(정합=프레임 정렬, fusion=소스 선택).
5. **저장 스코프** = `(측위 프로파일, map)` 키 — **ADR-031 로 정정**(원안은 `(robot, algorithm-frame, map)`). 정합을 로봇마다 두면 8점 방문이 로봇 수에 비례해 현장 절차가 실행 불가능해진다. 같은 센서·알고리즘을 쓰는 로봇들은 같은 프레임 위에 있으므로 한 번 재서 집단이 공유한다. 준정적이라 센서 교체·측위 맵 재배포·드리프트 감지 시에만 재정합.
6. **유효성/재정합 트리거** = 잔차 RMS 임계 초과 · 제어점 분포 조건수 불량(**공선 근접 = 퇴화 → 거부**) · staleness(센서 변경·경과). 무효/stale 정합에서 나온 pose는 **품질 강등** 대상(A1의 "프레임 신선도" 축과 연결 — 강등 결선은 후속).
7. **좌표계 범위** = 2D SE(2) 실내 비지리 CAD(ADR-023 결정 범위와 정합). 3D 정합은 범위 밖.

## Consequences (영향)

- **긍정**: CAD SSOT와 실측 프레임이 명시적으로 정합되어 항법·교통·표시 정확도의 전제가 확보된다. 변환이 순수 함수라 재생·property 테스트가 공짜(ADR-026). fusion.rs의 미래 확장 주석 중 **정적 절반이 구체화**된다.
- **비용**: 현장 정합 절차(N점 방문·샘플 수집)와 정합 아티팩트의 저장/조회 배선이 필요. 제어점 분포 퇴화(공선) 방어 로직 필요.
- **경계**: 동적 드리프트 보정·다맵 연속 정합·3D 정합은 범위 밖(후속). #076 "초기 위치 지정"(단일 pose seeding)은 본 정합과 **상보** — 정합이 서면 초기 pose를 정합에서 유도할 수도 있으나 본 ADR 범위 아님.

## 관련

- **정정**: **ADR-031**(#113) 이 §5 저장 스코프의 키를 `robot` 에서 **측위 프로파일**로 옮겼다. 본 ADR 의 변환 클래스·추정 방식·적용 위치는 전부 유효하다(Superseded 아님).
- **구현**: TASK-156(MS-012 Advanced Localization). 구현 파라미터(`N`·`M`·잔차 임계·아티팩트 저장 바인딩)는 TASK 수준에서 확정.
- **선행/직교**: ADR-011(LocalizationPort quality 계약) · ADR-024(`Map` = CAD 기준 프레임) · ADR-026(sans-IO 순수 변환) · ADR-023(실내 2D 비지리 CAD 범위) · A1 fusion(#106, 직교 선행 층) · [fusion.rs](../../plugins/strategies/localizations/probe-localization-reflector/src/fusion.rs) future-extension(구체화) · #076 초기 위치 지정(상보).
