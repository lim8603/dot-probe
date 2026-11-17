# 휴머노이드 · 사족보행 로봇 시뮬레이션 조사

Probe 가 바퀴 이동 로봇을 객체(기구학 · 가상 구동기 · 가상 장치)로 흉내 내듯, 휴머노이드 · 사족보행 로봇은 어떻게 흉내 낼지 정하기 위한 조사다. 업계가 보행 로봇을 어떻게 만들고 · 열고 · 시뮬레이션하는지를 모으고, Probe 의 시뮬레이션 구조에 어떻게 맞출지 권고한다.

- **조사 시점**: 2026-11-17 (Pulse #453 · Master 직접 지시 「대기하면서 휴머노이드 로봇의 시뮬레이션을 어떻게 할지 자료조사」)
- **기준이 되는 기존 계획**: [MS-009 Advanced Kinematics & Locomotion](../../.cowork/04_implementation/milestones/MS-009_Advanced_Kinematics_Locomotion.md) Phase 2(사족) · Phase 3(휴머노이드) — 상태 Planned. Probe 안에 `GaitController` · `BalanceController` · `WholeBodyController` · `JointCommands` 를 두는 방향이다.
- **이 문서가 정하지 않는 것**: MS-009 를 고칠지(Master 결정) · 구현 착수 시점.

---

## 0. 요약

1. **실물 보행 로봇은 보행 · 균형을 제조사 제어기가 쥐고, 바깥에는 「몸통 속도 · 목적지 · 동작」 수준의 고수준 API 만 연다.** Unitree 는 `Move(vx, vy, vyaw)`(m/s · rad/s), Spot 은 SDK 의 이동 명령, Agility Digit 은 JSON-over-WebSocket API 다. 관절 수준(저수준) API 는 연구용으로만, 그것도 제조사 고수준 제어를 끄고 써야 한다.
2. **보행 제어는 이제 대부분 강화학습 정책이다.** 업계 · 연구의 표준 흐름 = Isaac Lab(GPU)에서 학습 → MuJoCo 에서 검증(sim2sim) → 실물. 정책은 50 Hz 급으로 돌고 500 Hz 급 저수준 제어에 명령을 넘긴다.
3. **모델은 공개돼 있다.** MuJoCo Menagerie 에 Unitree G1 · H1 · Go2 · Boston Dynamics Spot 이 BSD-3-Clause 로, Booster 계열이 Apache-2.0 으로 있다. Unitree 는 MuJoCo 시뮬레이터(`unitree_mujoco` · SDK2 와 같은 통신)와 학습 도구(`unitree_rl_mjlab`)를 공개한다. Spot 은 일반 공개 시뮬레이터가 없다(연구 키트 한정).
4. **관제 표준은 보행 로봇을 아직 다루지 않는다.** VDA 5050 3.0 은 AMR 중심이고, 휴머노이드 제조사는 자사 관제(Agility Arc · BD Orbit)를 쓴다.
5. **안전 규격은 초안이다.** ISO 25785-1(능동적으로 균형을 잡는 산업용 이동 로봇 — 이족 · 사족 · 바퀴 균형형)은 2026 년 위원회 초안(CD) 단계다. 핵심 위험은 **넘어짐** 이다 — 바퀴 로봇은 「토크를 끊으면 선다」가 안전한 쪽이지만, 보행 로봇은 토크를 끊으면 쓰러진다.

**권고**: MS-009 Phase 2 · 3 을 **세 층**으로 고쳐 잡는다(§3). ① 관제 · 판 = 보행 로봇을 「몸통 속도 명령을 받는 전방향 이동체 + 보행 제원(속도 · 가감속 · 계단 · 넘어짐)」으로 Probe 객체로 흉내(지금 방식 그대로 · 200 대 판에 쓸 수 있음) ② 로봇 서버 경계 = 제조사 고수준 API 를 흉내 내는 가상 구동기(ADR-098 의 `WheelDrive` 와 같은 자리) ③ 물리 검증 = 바깥 물리 엔진(MuJoCo) + 공개 모델 + 공개 정책으로 한 대씩. **Probe 안에 보행 · 균형 · 전신 제어기를 직접 만드는 것은 권하지 않는다** — 실물에서 그 자리는 제조사 제어기라 시뮬레이션에서만 사는 코드가 되고, 실물로 넘어갈 때(ADR-069) 버려진다.

---

## 1. 업계 사실

### 1.1 제어 구조: 보행은 제조사가 쥔다

| 로봇 | 바깥에 여는 고수준 API | 저수준(관절) API | 비고 |
|---|---|---|---|
| Unitree Go2 · G1 · H1 | SDK2 의 스포츠 · 이동 서비스 — `Move(vx, vy, vyaw)` · `SetVelocity(vx, vy, ω, duration)`(지속 시간 기본 1 s) · 자세 · 앉기 · 서기 | DDS 의 관절 명령(Go2 · H1 = `unitree_go` · G1 = `unitree_hg` 메시지) | 저수준을 쓰려면 앱에서 스포츠 모드를 꺼야 한다(명령 충돌) |
| Boston Dynamics Spot | Spot SDK(gRPC) — 이동 명령 · 지도 기반 항법 · 미션 | 연구 키트(RL Researcher Kit)에서만 | 일반 공개 시뮬레이터 없음 · 연구 키트에 Isaac Lab 용 동역학 모델 + 연구 API 흉내 |
| Agility Digit | JSON-over-WebSocket API(고수준 · 저수준) · Python SDK | 저수준은 권한 요청 뒤 | 시뮬레이터 `ar-control`(로컬 JSON API 서버) · 공식 문서는 비공개 · 관제 = Arc(자사) |

- 공통점: **관제 · 상위 SW 가 주는 것은 몸통 속도 · 목적지 · 동작**이고, 다리를 어떻게 놓을지는 로봇이 정한다. 바퀴 로봇에서 Probe 런타임이 바퀴 목표를 내고 드라이브가 따르는 것(ADR-098)과 같은 경계가 한 층 위에 있다.
- G1 의 한 배치 예: 정책 50 Hz → 저수준 제어 500 Hz · 명령 전달 지연 18 – 30 ms.

### 1.2 시뮬레이션 도구

| 도구 | 쓰임 | 특징 |
|---|---|---|
| NVIDIA Isaac Sim / Isaac Lab | 보행 정책 **학습**(수천 개 환경 병렬) · 사진 같은 렌더링 | GPU(NVIDIA) 필수 · 무겁다 |
| MuJoCo(3.x · Apache-2.0) | 학습한 정책의 **검증**(sim2sim) · 접촉 동역학이 더 현실적이라는 평 | CPU 로 가볍게 돈다 · Rust 바인딩 `mujoco-rs`(1.4 대 · MuJoCo 3.3.5 대상 · 라이브러리 별도 설치) |
| Gazebo · Webots | ROS 연동 · 커뮤니티 Spot 모델 | Spot 처럼 보행 제어기가 없으면 SDK 를 붙여도 걷지 못한다(Webots 토론) |
| 제조사 시뮬레이터 | `unitree_mujoco`(SDK2 와 같은 통신으로 붙음) · Digit `ar-control` | 같은 SDK 코드를 실물 · 시뮬레이션에 그대로 — 단, `unitree_mujoco` 에서 고수준 스포츠 클라이언트가 안 붙었다는 보고가 있다(저수준은 잘 됨) |

- 최근 연구는 둘을 합친다(MuJoCo 동역학 + Isaac 렌더링 · 2026 SIMPLE).

### 1.3 모델 · 정책 공개

- **모델**: MuJoCo Menagerie — Unitree G1 · H1 · Go2 · Spot = BSD-3-Clause · Booster(23 자유도) = Apache-2.0. 자유도 수는 출처마다 다르다(G1 = 29 / 37) — 쓸 때 모델 README 로 확인.
- **정책**: Unitree 가 학습 · 배포 도구(`unitree_rl_mjlab` — Go2 · G1 · H1_2 등)를 공개한다. 공개 정책의 사용 허락(라이선스)은 이번에 확인하지 못했다.

### 1.4 관제 표준 · 상위 연동

- VDA 5050 3.0 은 AMR 중심이고 휴머노이드를 말하지 않는다. 휴머노이드 제조사가 VDA 5050 을 공개적으로 약속한 사례는 찾지 못했다(2 차 자료).
- Open-RMF 는 여러 관제 위에서 공용 설비를 나누는 층이고, 휴머노이드 어댑터 문서는 찾지 못했다.
- 현장 운영은 제조사 관제(Agility Arc · BD Orbit)가 쥔다 → **혼합 관제에서 Probe 는 제조사 API 를 감싸는 어댑터로 보행 로봇을 받게 된다**(도메인 원칙 「에이전트는 수행만」 · VDA 5050 은 Probe 쪽 번역).

### 1.5 안전 규격

- ISO 25785-1(위원회 초안 · 2026): 능동 안정 산업용 이동 로봇(이족 · 사족 · 바퀴 균형형) · 공공 장소 제외. 전원 · 감지 · 제어 · 접지력이 무너질 때 **쓰러지거나 · 발을 디디거나 · 기대는** 위험을 다룬다. 보호 정지를 어떻게 정하는지는 초안 원문을 보지 못했다.
- 미국 · 캐나다는 ANSI/A3 TR R15.108 이 같은 범위의 기술 보고서 트랙이라는 2 차 자료가 있다(미확인).

---

## 2. 이동 로봇과 달라지는 것 (Probe 쪽 영향)

| 자리 | 바퀴 이동 로봇(지금) | 보행 로봇 | Probe 에서 닿는 곳 |
|---|---|---|---|
| 명령 경계 | 바퀴 목표(`WheelVelocities`) → 드라이브 | **몸통 속도(vx, vy, ω) · 자세 · 동작** → 제조사 제어기 | 기구학 모델 하나 더(전방향 · 메카넘과 같은 몸통 꼴) · 가상 구동기 하나 더 |
| 정지 | 토크 차단(STO) + 브레이크 = 선다 | 토크 차단 = **쓰러진다** — 정지는 「선 채로 멈춤 → 앉기 → 차단」 같은 단계 | 안전 모델(ADR-079 정지 등급 · S4 정지 순서)이 보행 로봇용 정지 방식을 따로 가져야 한다 — 설계 필요 |
| 지도 | 평면 · 링크 | 계단 · 문턱 · 경사 · 층 이동을 **걸어서** 넘는다 | 링크 속성(계단 · 높이 차 · 보행 전용)과 모델 능력(`bipedal_locomotion` · `quadrupedal_locomotion` · `terrain_adaptation` — 요구사항 명세에 이름이 이미 있다) |
| 차지 면적 | 고정 사각 · 원 | 걸음마다 흔들리고 자세 · 동작(팔 뻗기)에 따라 바뀐다 | 교통 · 겹침 판정의 외곽선(여유를 크게) |
| 작업 | 이재 장치(리프트 · 컨베이어) | 팔로 집기 · 옮기기(동작이 길고 실패할 수 있다) | VDA 5050 동작 · 작업 시간 분포 |
| 넘어짐 | 해당 없음 | 사고 · 회복 불가 · 사람 개입 | 고장 주입(판에서 넘어짐 사건) · 알람 |
| 위치 추정 | 스캐너 · 반사판 | 제조사 상태 추정(다리 오도메트리 + IMU + 카메라 · 라이다) | 제조사 API 가 주는 자세를 받는다 |

---

## 3. 권고: 세 층

```mermaid
flowchart TB
  subgraph L1["① 관제 · 판 (지금 방식 · 200 대)"]
    F[관제 · 교통 · 오더] --> R1[로봇 런타임]
    R1 --> B1["보행 몸통 모델<br/>(vx, vy, ω 상한 · 가감속 · 걸음 흔들림 · 계단 · 넘어짐 사건)"]
  end
  subgraph L2["② 로봇 서버 경계 (실물 인계 자리)"]
    R2[로봇 런타임] --> S["보행 구동기 경계<br/>(ADR-098 WheelDrive 와 같은 자리)"]
    S --> V["가상: 제조사 API 흉내"]
    S --> A["실물: 제조사 SDK 어댑터<br/>(Unitree SDK2 · Spot SDK · Digit API)"]
  end
  subgraph L3["③ 물리 검증 (한 대씩 · 필요할 때)"]
    M["MuJoCo + 공개 모델(Menagerie)<br/>+ 공개 · 제조사 정책"] --> A3[제조사 SDK 와 같은 통신]
  end
  B1 -. 같은 경계 .- S
  A -. 시뮬레이터에 붙이기 .- A3
```

| 층 | 무엇 | 왜 | 언제 |
|---|---|---|---|
| ① 관제 · 판 | 보행 로봇을 **몸통 속도 명령을 받는 전방향 이동체**로 흉내 — 제원 = 속도 · 가감속 상한(보행 방식마다) · 걸음 흔들림(외곽선 여유) · 계단 · 높이 차를 넘는 링크 능력 · 정지 단계 시간 · 넘어짐 사건(고장 주입) · 배터리 · 동작 시간 분포 | 관제 · 교통 · 오더 시험에 필요한 것은 관절이 아니라 「얼마나 빨리 · 어디로 · 얼마나 오래」다. 지금 Probe 객체 방식 그대로이고 200 대 판에 쓸 수 있다 | MS-009 를 연다면 첫 조각 |
| ② 로봇 서버 경계 | `WheelDrive` 와 같은 경계를 보행 로봇용으로 하나 — 몸통 목표를 내고 제조사가 알려 온 자세 · 속도로 오도메트리를 만든다. 가상 구현 = 제조사 고수준 API 의 흉내(지연 · 상한 · 지속 시간 · 모드 전환), 실물 = SDK 어댑터 | 실물로 넘어갈 때 **경계 아래만** 바꾼다(ADR-069 · ADR-098). 제조사 API 가 사실상 몸통 속도 명령이라 경계가 단순하다 | 첫 보행 로봇 현장 · 시험 장비가 생길 때 |
| ③ 물리 검증 | 바깥 물리 엔진(MuJoCo)에 공개 모델 + 공개 · 제조사 정책을 올리고, ② 의 실물 어댑터를 그 시뮬레이터에 붙인다(`unitree_mujoco` 처럼 SDK 와 같은 통신) | 계단 · 경사 · 넘어짐 · 정지 단계처럼 몸통 모델이 못 보여 주는 것을 한 대로 확인. 업계 표준 도구라 모델 · 정책을 새로 만들 필요가 없다 | 필요할 때만 · 판 규모로는 돌리지 않는다 |

**하지 않는다**: Probe 안에 보행 패턴 생성기 · 균형 제어기 · 전신 제어기 · 관절 명령(`JointCommands`)을 만드는 것(MS-009 Phase 2 · 3 의 지금 문안). 실물 보행 로봇에서 그 자리는 제조사 제어기(강화학습 정책)이고 바깥에 열리지 않거나 연구용으로만 열린다. 만들면 시뮬레이션에서만 사는 코드가 되고, 그 시뮬레이션은 실물의 거동과도 다르다(실물은 학습 정책 · 우리는 손으로 짠 제어기).

### 3A. 게임은 이족 보행을 어떻게 하는가 — ① 층과 같은 꼴 (Master #453 「게임처럼 구현해도 괜찮겠다 · UI 만 3D 가 아닐 뿐」)

게임 캐릭터는 **다리로 균형을 잡지 않는다.** 몸통을 캡슐 하나로 움직이고(캐릭터 컨트롤러), 다리는 그 위에 애니메이션으로 입힌다. 물리 강체로 움직이면 「바로 서고 · 바로 도는」 반응이 안 나와 일부러 피한다(Unity 문서). ① 층 몸통 모델과 같은 생각이고, Probe 의 판은 이미 「틱마다 객체를 움직이는 게임 루프」이니 화면이 2D 일 뿐 같은 방식이 그대로 맞는다.

| 게임 기법 | 하는 일 | Probe ① 층에 옮기면 |
|---|---|---|
| 캐릭터 컨트롤러(캡슐) | 몸통 = 캡슐 · 스크립트가 속도를 주고 충돌이 막는다 · 물리 힘에 반응하지 않는다 | 몸통 = 2D 외곽선(원 · 사각) · 런타임이 몸통 속도를 준다 — 지금 로봇 객체와 같다 |
| 계단 높이(step offset) · 경사 한계(slope limit) | 넘을 수 있는 턱 높이 · 오를 수 있는 기울기 — 사람 크기면 턱 0.1 – 0.4 m | **링크 속성**(턱 높이 · 경사 · 계단)과 **모델 제원**(넘을 수 있는 높이 · 경사)을 대조해 그 링크를 갈 수 있는지 판정 |
| 루트 모션 · 블렌드 · 모션 매칭 | 걷기 · 뛰기 · 출발 · 정지 · 회전 동작을 데이터에서 골라 이어 붙인다 · 「얼마나 빨리 따르나 ↔ 얼마나 자연스러운가」를 가중치 몇 개로 조절(Ubisoft) | 보행 방식마다 **속도 · 가감속 · 회전 상한과 출발 · 정지 · 방향 전환에 드는 시간**을 표로 둔다 — 게임은 반응을 빠르게 맞추지만 Probe 는 **제조사 제원으로** 맞춘다 |
| 발 IK · 발자국 배치 | 발을 바닥 · 계단에 붙이는 보이는 몫 · 계단은 IK 만으로 안 되고 계단용 동작이 따로 | 판에는 필요 없다(관절이 없으니까). 3D 화면이 생기면 그때 보이는 몫으로 |
| 능동 래그돌(물리 캐릭터) | 맞거나 밀리면 물리로 비틀거리고 쓰러진다 | **넘어짐 = 사건**(고장 주입 · 조건 · 확률) — 쓰러진 뒤 로봇은 서고 사람 개입 알람. 넘어지는 과정 자체는 ③ 층(MuJoCo)의 몫 |

- **게임 방식의 한계**: 게임 캐릭터는 대본이 없으면 미끄러지거나 넘어지지 않는다. 그래서 ① 층으로는 **관제 · 교통 · 오더 · 작업 시간**을 시험하고, 넘어짐 · 계단에서의 거동 · 정지 단계처럼 **안전에 닿는 판단은 ③ 층과 제조사 자료로** 한다. ① 층의 숫자(속도 · 가감속 · 전환 시간)를 게임의 손맛으로 정하지 않고 제조사 제원 · ③ 층 측정으로 정한다.
- 출처 — [Unity Character Controller](https://docs.unity.com/en-us/engine/6000.7/manual/physics-section/physics-overview/character-control-section/class-character-controller.md) · [Unity Character Controller(2018.3 · 턱 높이 권장값)](https://docs.unity3d.com/ru/2018.3/Manual/class-CharacterController.html) · [Ubisoft Learned Motion Matching](https://www.ubisoft.com/en-us/studio/laforge/news/6xXL85Q3bF2vEj76xmnmIu/introducing-learned-motion-matching) · [모션 매칭 해설](https://sites.google.com/view/realtime-animation-tips/tutorials/animation-motion-matching) · [GDC 2016 애니메이션 기술 발표 모음](https://gamedeveloper.com/programming/most-inspiring-game-animation-tech-talks-of-2016) · [발 디딤 · 계단 해설](https://sites.google.com/view/realtime-animation-tips/tutorials/animation-stepping-stones) · [절차적 애니메이션](https://abratabia.com/game-animation/procedural-animation.php) · [애니메이션이 세상에 닿을 때(2026)](https://app.cinevva.com/blog/2026-09-13-animation-that-meets-the-world)

---

## 4. 결정이 필요한 것 (Master)

| 정할 것 | 권고 | 근거 |
|---|---|---|
| MS-009 Phase 2 · 3 의 방향 | **세 층으로 고친다** — Probe 안 보행 · 균형 제어기를 빼고 ① 몸통 모델 ② 제조사 API 경계 ③ 바깥 물리 엔진 | §1.1 · §3 — 실물에서 보행은 제조사가 쥔다 · 모델 · 정책 · 시뮬레이터가 공개돼 있다 |
| 보행 로봇의 정지 방식(넘어짐) | 지금 정하지 않는다 — ISO 25785-1 이 초안이고, 첫 보행 로봇 제조사의 정지 단계를 받은 뒤에 | §1.5 · §2 정지 |

- 물리 엔진(③)의 Rust 연동(`mujoco-rs` 로 프로세스 안 · 또는 제조사 시뮬레이터를 따로 띄우고 SDK 통신으로)은 ③ 착수 때 정한다 — 지금 정할 것이 아니다.

## 5. 확인하지 못한 것

- Unitree 고수준 명령의 속도 상한 공식 값(찾은 범위 값은 다른 회사 문서) · Spot · Digit 의 최고 속도 · 배터리 시간
- 공개 보행 정책의 사용 허락(라이선스)
- ISO 25785-1 초안의 보호 정지 · 넘어짐 조항 원문
- `unitree_mujoco` 에서 고수준 스포츠 클라이언트가 안 붙는 문제의 현재 상태
- Agility Digit 공식 API 문서(비공개 · 시뮬레이터 안 사용 설명서로만 제공)

## 출처

- 제어 · API — [Unitree G1 스포츠 서비스 인터페이스(사본)](https://unidocs.2vzdtw8.duckdns.org/doc/home_en_G1_developer_sport_services_interface.md) · [Unitree G1 RPC 루틴(사본)](https://unidocs.2vzdtw8.duckdns.org/doc/home_en_G1_developer_rpc_routine.md) · [unitree_sdk2_python 고수준 예제](https://deepwiki.com/unitreerobotics/unitree_sdk2_python/7.1-high-level-examples) · [Go2 Python SDK 실습(일본어)](https://dev.classmethod.jp/articles/go2-unitree-python-sdk/) · [unitree_ros2](https://github.com/unitreerobotics/unitree_ros2) · [Digit 저수준 API 예제(RAM Lab)](https://ramlab-robotics.github.io/ramlab/digit_lowlevel_api.html) · [Digit 시작하기(RAM Lab)](https://ramlab-robotics.github.io/ramlab/digit_getting_started.html) · [digitinterface](https://adubredu.github.io/digitinterface/) · [Agility Robotics API 현황(2 차)](https://providers.apievangelist.com/providers/agility-robotics/)
- 시뮬레이션 — [Isaac Lab → MuJoCo G1 실습](https://github.com/erachelson/humanoid-locomotion-lab) · [Sim-to-Real 운동 전이(arXiv 2502.10894)](https://arxiv.org/pdf/2502.10894) · [15 분 휴머노이드 보행 학습(arXiv 2512.01996)](https://arxiv.org/pdf/2512.01996) · [unitree_mujoco](https://github.com/westonrobot/unitree_mujoco) · [Go2 SDK2 를 MuJoCo 에서(포럼)](https://forum.mybotshop.de/t/unitree-go2-edu-run-sdk2-examples-on-mujoco-simulator/1118) · [Spot 시뮬레이션 도구(SoftServe)](https://www.softserveinc.com/de-de/blog/spot-simulation-tools) · [Spot RL Researcher Kit](https://bostondynamics.com/?p=8388) · [Spot 을 Isaac Lab 으로(NVIDIA)](https://developer.nvidia.com/blog/closing-the-sim-to-real-gap-training-spot-quadruped-locomotion-with-nvidia-isaac-lab.md) · [Webots 에서 Spot SDK(토론)](https://github.com/cyberbotics/webots/discussions/2677) · [mujoco-rs 1.4.2](https://docs.rs/crate/mujoco-rs/1.4.2/source/README.md)
- 모델 · 정책 — [MuJoCo Menagerie](https://www.Github.com/google-deepmind/mujoco_menagerie) · [MuJoCo 모델 문서](https://mujoco.readthedocs.io/en/3.3.7/models.html) · [unitree_rl_mjlab](https://github.com/unitreerobotics/unitree_rl_mjlab)
- 관제 · 표준 — [VDA 5050 3.0 교통 관리(블로그)](https://appscale.blog/en/blog/multi-robot-traffic-management-vda-5050-fleet-interoperability-2026) · [휴머노이드 관제 규모(2 차)](https://www.physicalaijournal.org/post/humanoid-robot-fleet-management) · [혼합 관제 플랫폼 고르기(2 차)](https://www.techbloat.com/physical-ai-platforms-for-mixed-robot-fleets-a-practical-selection-guide.html)
- 안전 — [ISO 25785-1 해설](https://www.i-scoop.eu/iso-25785-1-explained-and-what-it-means-for-humanoid-robot-safety/) · [ISO/CD 25785-1 범위 · 일정](https://humanoidversus.com/policy/iso-25785-1) · [휴머노이드 안전 규격 2026](https://biped.news/article/humanoid-robot-safety-standards-2026) · [휴머노이드 안전 근거 점검표](https://robotscomparison.com/news/2026-humanoid-robot-safety-standards/)
