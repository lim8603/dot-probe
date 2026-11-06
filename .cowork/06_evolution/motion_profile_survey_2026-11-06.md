# 경로망 위 평소 주행 속도 프로파일 조사 (B149 근거)

작성: 2026-11-06 · 서브에이전트 조사 · 저장소는 읽기만 했고 빌드 · 시험은 돌리지 않았다.

> **메인 검증 (#413)**
> - §2 의 서는 거리 식 v²/(2D) + v·D/(2J) 를 1 ms 적분과 대조했다: v 1.5 · D 1.2 / 0.55 · J 1 / 2 네 경우 모두 0.1 mm 안에서 같다. §2 의 시간 비용 (A + D)/(2J) 도 메인 그림(10 m 링크 · J 1 = +1.00 s)과 같다.
> - §2 · §7-6 의 열린 질문(`stand_reach_m` 에는 어느 쪽이 보수적인가)의 답: **하한이 보수적이고, 그 하한은 구현과 무관하다.** 감속도 상한이 D 인 어떤 프로파일도 속도 v 에서 서는 데 v²/(2D) 보다 짧게 서지 못한다(물리). `stand_reach_m` 은 이 사다리꼴 거리를 빼므로, S 커브 · OTG 등 어떤 구현이 들어와도 D 만 그 구현의 감속도 상한이면 계산은 보수적으로 남는다(메인 계산: 감속 1.2 에서 사다리꼴 1.40 m · S 커브 J 1.0 = 1.24 m). 따라서 포트 계약 = 감속도 상한 D(하한 거리는 여기서 나온다) + 서는 거리 상한 식(정지 계획 · 제동 여유용) 둘이다.
> - 이 문서는 서브에이전트 조사이고, 출처 표기와 [추론] · [미확인] 구분은 원문 그대로 두었다.

표기: **[출처]** 는 끝의 URL 목록 번호로 확인한 사실이고, **[추론]** 은 내 판단이며, **[미확인]** 은 찾지 못한 것이다.
기호: A = 가속 한도(m/s²), D = 감속 한도(m/s²), J = 저크 한도(m/s³), v = 속도, a = 가속도, T = 제어 주기.

---

## 0. 결론 먼저

- **권고 기본값**: 1 차원 저크 제한 온라인 궤적 생성(7 구간 S 커브 · 매 주기 다시 계산)을 직접 구현한 것을 기본으로 둔다. 서는 거리 상한은 아래 §2 의 닫힌 식으로 매 주기 계산하고, 감속 시작 판단도 같은 식으로 한다. 기본 J 는 직진 2 m/s³ 를 출발점으로 두고, 모델 · 적재 상태별로 Pulse 의 S 커브 연구에서 고른다. **[추론]**
- **옵션**: (1) 지금 사다리꼴(J = 무한) · (2) Ruckig 계열(rsruckig, MIT) 구현을 1 자유도로 쓰는 판 · (3) 비 RT 스레드에서 내준 구간 전체를 미리 계획하는 시간 최적 경로 파라미터화(TOPP 계열)로 속도 천장을 만들고, RT 쪽은 여전히 (기본) 생성기가 그 천장을 따라가는 2 층 구조. NMPC 는 경로망 위 1 차원 속도 계획의 기본으로는 맞지 않는다. **[추론]**
- **가장 큰 미확인**: 상용 AGV · AMR 제어기(NDC8 · ANT · MiR · OMRON · KUKA)가 실제로 쓰는 프로파일과 기본 저크 값 · AMR 용 저크 표준 값 · 우리 바닥에서 저크가 슬립 · 캐스터 뜸을 얼마나 줄이는지의 실측.

---

## 1. 후보 방식 비교

### 1-1. 온라인 저크 제한 궤적 생성 (OTG: Reflexxes · Ruckig 계열)

- **원리**: 지금 상태(위치 · 속도 · 가속도)에서 목표 상태까지, 속도 · 가속 · 저크 한도 안에서 가장 빠른 궤적을 해석적으로 구한다. 매 제어 주기마다 다시 풀 수 있어서 목표가 바뀌어도 바로 따른다. **[출처 1]**
- **계산 시간**: Ruckig 논문(RSS 2021) 표 III 에서 7 자유도 기준 평균 19.8 µs · 최악 123 µs 였고, 같은 조건의 Reflexxes Type IV 는 평균 38.4 µs · 최악 155 µs 였다(Intel i7-8700K · 단일 스레드 · PREEMPT Linux). **[출처 1]** 공식 문서는 Apple M1 에서 자유도 하나당 평균 1 µs 미만 · 최악 25 µs 미만이라고 적는다. **[출처 2]** 이 값은 무작위 입력 분포에서 잰 실측 최악이지, 형식적으로 증명한 상한은 아니다. **[출처 1, 2]**
- **최악 시간 보장 방식**: 일부 경우 6 차 다항식의 근을 찾는데, Newton 법과 이분법 대체로 풀고 반복 횟수 상한을 정해 실시간성을 지킨다고 논문이 적는다. 정해진 후보 프로파일 집합을 차례로 검사하고 처음 맞는 것에서 끝난다. **[출처 1]** 따라서 반복 상한을 두면 최악 계산 시간이 상수로 묶인다. **[추론]**
- **1 자유도인 우리 경우**: 경로망 위 진행 방향 하나만 다루면 다자유도 시간 맞춤이 필요 없다. 1 자유도 최소 시간 저크 제한 속도 계획은 4 차 방정식의 양의 실근 찾기로 줄어든다는 대수 해법이 있다(Lini · Piazzi · Consolini). **[출처 9]** 그래서 Ruckig 전체를 가져오지 않고 7 구간 S 커브를 직접 짜도 되고, 계산은 마이크로초 단위일 것이다. **[추론]**
- **주행 중 목표 변경**: 입력이 바뀌면 궤적 전체를 다시 계산하고, 바뀌지 않으면 적분만 한다. **[출처 1]** 속도 상한이 내려오면(MS-015 T8) 새 상한을 목표 속도로 넣으면 저크를 지키며 내려가고, 정지 지점이 당겨지면 새 위치 목표로 다시 푼다. 다만 정지 지점이 서는 거리 상한보다 가까우면 저크 한도 안에서는 해가 없으므로, 그때는 저크를 풀고 D 로 바로 감속하는 정책(또는 비상정지 경로)이 따로 있어야 한다. **[추론]**
- **서는 거리 상한**: 닫힌 식으로 줄 수 있다(§2). 시간 최적 OTG 가 v = 0 을 목표로 풀 때 내놓는 궤적이 바로 그 식의 궤적이다. **[추론: 식은 내가 유도했고 §2 에 검산을 적었다]**
- **슬립 대응에 필요한 것**: OTG 는 모델이 없으므로 슬립을 스스로 알지 못한다. 휠 오도메트리와 IMU 또는 위치 추정 속도를 비교하는 슬립 감지기를 따로 두고, 감지되면 A · J 를 낮춰 다시 계산하는 식으로 붙인다. **[추론]** 휠 속도를 차체 운동 상태와 비교해 미끄러지는 바퀴의 토크를 줄이는 방식은 특허에 나온다. **[출처 18]**

### 1-2. NMPC · MPC 속도 계획

- **원리**: 차량 모델을 앞으로 N 단계 예측하면서 비용(시간 · 저크 · 추종 오차)을 최소화하는 최적화 문제를 매 주기 푼다. 제약(속도 · 가속 · 저크 · 마찰)을 직접 넣을 수 있다.
- **계산 시간과 최악 보장**: SQP · QP 반복 풀이라 반복 횟수가 문제마다 달라 최악 시간이 일정하지 않다. 반복 횟수를 고정(실시간 반복, RTI)하면 시간은 묶이지만 최적성 · 수렴은 보장되지 않는다. **[추론]** ek robotics 석사 논문(2024)은 acados 로 3 륜(tricycle) AGV 의 궤적 추종 · 회피용 MPC 를 시험 차량에서 검증했다. **[출처 10]** 같은 공고는 경로 추종 제어가 전통적으로 PID 로 구현된다고 적는다. **[출처 10]**
- **주행 중 목표 변경**: 자연스럽게 받는다(다음 주기 문제의 제약만 바꾸면 된다).
- **서는 거리 상한**: 최적화 결과 자체에는 닫힌 식이 없다. 보장하려면 종단 제약(예측 끝에서 정지 가능 집합 안에 들기)을 넣거나, 결국 별도 제동 프로파일의 닫힌 식에 기대야 한다. **[추론]**
- **슬립 대응**: 마찰 계수 · 바퀴별 수직 하중이 모델에 있으면 견인 한도를 제약으로 넣을 수 있다는 점이 MPC 의 진짜 장점이다. 바퀴의 견인 한도는 마찰 계수와 그 바퀴가 받는 하중에 달렸다는 연구가 있다. **[출처 19]** 그러나 마찰 계수 추정이 필요하고, 현장 바닥마다 다르다. **[추론]**
- **「NMPC 가 고속 AGV 주행의 주류」 주장**: 찾은 근거는 학술 연구(MPC 궤적 추종 · 회피 · 다중 AGV 경로 계획)뿐이고, 상용 제어기가 정해진 경로 위 속도 계획에 NMPC 를 쓴다는 문서는 찾지 못했다. **[미확인]** 정해진 경로 위에서는 횡방향(조향) 추종에 MPC 가 쓸모 있지만, 진행 방향 속도 계획은 1 차원이라 OTG · 볼록 최적화로 충분하다는 것이 내 판단이다. **[추론]** Probe 는 경로를 벗어나는 회피만 MPPI 로 정했으므로(ADR-010), 이 판단과 겹치지 않는다.

### 1-3. 시간 최적 경로 파라미터화 (TOPP · TOPP-RA)

- **원리**: 정해진 기하 경로 q(s) 위에서 s(t) 를 정해 이동 시간을 최소화한다. 경로 곡률에서 나오는 횡가속 한도를 진행 속도 한도로 바꿔 넣기에 좋다.
- **계산 시간**: TOPP-RA 는 제약 수 m 과 격자 수 N 에 대해 O(mN) 이다. **[출처 6]** Rust 크레이트 copp 의 측정에서 TOPP2-RA 는 7 자유도 · 1000 구간에서 평균 0.67 ms 였다. **[출처 7]**
- **저크**: 원래 TOPP-RA 는 볼록 제약만 다뤄 저크 한도를 넣지 못한다고 논문이 직접 적는다. **[출처 6]** 저크를 넣은 3 차 문제는 비볼록이 되고, Parma 대학 그룹은 창고 LGV 를 대상으로 순차 볼록 근사(SCA)로 푼다. 이 논문의 실험 값은 경로 90 m · 최고 15 m/s · 접선 가속 1.5 m/s² · 법선 가속 1 m/s² · 저크 1 m/s³ 였다. **[출처 8]** copp 의 TOPP3-SOCP 는 평균 300 ms 대였다. **[출처 7]**
- **주행 중 목표 변경 · 최악 시간**: 경로 전체를 다시 푸는 오프라인 성격이라 20 ms 주기 안에서 매번 돌리기는 맞지 않는다. 반복 해법이라 최악 시간도 일정하지 않다. **[추론]**
- **우리에게 맞는 쓰임**: VDA5050 에서 이미 내준 구간은 바뀌지 않으므로, 구간을 받을 때 비 RT 스레드에서 곡률 · 노드 정지 · 구간 속도 상한을 합친 「속도 천장 곡선」을 한 번 만들고, RT 쪽 OTG 가 그 천장을 앞을 내다보며 따라가게 하는 2 층 구조가 맞다. **[추론]** Autoware 의 속도 다듬개도 이런 식으로 경로 전체의 속도를 최적화한다(JerkFiltered · L2 · Linf · Analytical 중 고르고 OSQP 로 푼다). **[출처 13]**

### 1-4. 다항식 · 스플라인 기반

- **원리**: 속도 또는 위치를 다항식(5 차 최소 저크 등) · 베지에 · B 스플라인으로 잇는다. 매끄럽지만 한도(A · J)를 지키면서 최소 시간을 얻으려면 최적화나 반복 조정이 필요하다. 베지에 곡선으로 속도 · 가속 · 저크 한도 아래 최소 시간 궤적을 구하는 바퀴 이동 로봇 연구가 있다. **[출처 17]**
- **평가**: 목표가 바뀌면 다시 맞춰야 하고, 서는 거리 상한을 닫힌 식으로 주기 어렵다. 경로 모양(기하)을 매끄럽게 하는 데는 쓸모 있지만 속도 프로파일 기본으로는 OTG 보다 나을 것이 없다. **[추론]**

### 1-5. 그 밖의 최근 흐름 (2020 년 이후)

- Ruckig(RSS 2021): 임의 목표 상태 · 저크 제한 · 오픈소스 시간 최적 OTG. 50 억 개 무작위 궤적 검증을 README 에 적는다. **[출처 1, 3]**
- Consolini · Locatelli · Minari(IEEE TASE 2021): 창고 LGV 의 저크 제한 최소 시간 속도 계획. 작업 중에도 계속 다시 계획하므로 빨라야 한다고 적는다. **[출처 8]**
- Artuñedo · Villagra · Godoy(IEEE T-ITS 2021): 정해진 경로 위 사람 같은 저크 제한 속도 계획. **[출처 9]**
- Shimizu 외(2022): 저크 제약 속도 계획을 선형 계획으로 푼다. 의사 저크(pseudo-jerk)를 비용에만 넣는 방식은 가속도가 나쁘게 나온다고 지적한다. **[출처 12]**
- 정리하면, 최근 흐름은 「사다리꼴 + 다듬기」에서 「저크를 제약으로 직접 넣기」로 옮겨 가는 중이다. **[추론]**

### 1-6. 비교 표

| 방식 | 20 ms 주기 매번 계산 | 최악 계산 시간 | 주행 중 목표 변경 | 서는 거리 상한 | 슬립 대응 |
|---|---|---|---|---|---|
| 사다리꼴(지금) | 된다 | 상수 | 된다 | v²/2D 닫힌 식 | 감지기 + 한도 낮춤 |
| 1 차원 저크 제한 OTG(직접 구현) | 된다 | 상수(반복 상한) | 된다 | 닫힌 식(§2) | 감지기 + 한도 낮춤 |
| Ruckig 계열(rsruckig) | 된다 | 실측 µs 대 · 상한 반복 | 된다 | 닫힌 식(§2)으로 따로 계산 | 감지기 + 한도 낮춤 |
| NMPC | 가능하나 무겁다 | 일정하지 않음(RTI 면 묶임) | 된다 | 따로 증명 필요 | 모델에 넣을 수 있음(마찰 추정 필요) |
| TOPP-RA · TOPP3 | 맞지 않음(구간 단위) | 일정하지 않음 | 다시 풀어야 | 없음 | 견인 한도를 제약으로 |
| 다항식 · 스플라인 | 맞지 않음 | 경우별 | 다시 맞춰야 | 어렵다 | 없음 |

---

## 2. 서는 거리 상한: 저크 제한 S 커브의 닫힌 식

진행 방향으로 v ≥ 0 · a 는 가속이 양수인 부호로 둔다. 감속 한도 D · 저크 J 로 서는 경우다. **[추론: 내가 유도했다]**

1. a > 0 이면 먼저 가속을 0 까지 내린다. 시간 a/J 동안 속도는 a²/(2J) 만큼 더 오르고, 거리 s_r = v·a/J + a³/(3J²) 를 간다. 그 뒤 속도 v' = v + a²/(2J) 에서 다음 식을 쓴다. a ≤ 0 이면 s_r = 0 · v' = v 로 둔다(이미 감속 중이면 실제 거리는 이보다 짧다).
2. 가속도 0 에서 시작하면 서는 거리 = **v'²/(2D) + v'·D/(2J)** 이다. v' ≥ D²/J 이면 정확히 같고, 그보다 느려서 D 에 닿기 전에 서는 경우(삼각형)에는 실제 거리 v'^(3/2)/√J 보다 크므로 상한이다(산술 · 기하 평균 부등식으로 확인했다).
3. 전체 상한 = s_r + v'²/(2D) + v'·D/(2J) + (명령 지연 몫 v·T 등).

- 사다리꼴에 비해 늘어나는 몫은 v·D/(2J) 다. 최고 1.5 m/s · D 1.2 m/s² 에서 J = 1 이면 0.90 m · J = 2 이면 0.45 m · J = 3 이면 0.30 m · J = 5 이면 0.18 m 가 늘어난다. 사다리꼴 거리는 0.94 m 다. 따라서 J 를 고르면 정지 예측 · 안전 필드 크기 · `stand_reach_m` 이 함께 움직인다. **[추론]**
- 계산은 사칙연산 몇 번이라 최악 시간이 상수다. 지금 셰이퍼의 감속 예측이 저크 램프를 세지 않는 문제(ADR-099 D8 · TASK-230 S3)는 이 식으로 감속 시작 지점을 잡으면 풀린다. **[추론]**
- 주의: `FieldSetConfig::stand_reach_m`(`core/probe-robot/src/field_set.rs:758`)은 「아직 남은 서는 거리」 v²/(2d) 를 빼서 앞으로 뻗는 길이를 구한다. 이 소비처에는 서는 거리가 길게 잡힐수록 결과가 짧아지므로, 상한이 아니라 하한이 보수적인 쪽일 수 있다. 포트는 상한과 하한(또는 정확한 값)을 둘 다 내주도록 정하는 것이 안전하다. 소비처마다 어느 쪽이 보수적인지는 메인이 확인해야 한다. **[추론 · 코드 의미는 미확인]**
- 비상정지(스캐너 보호 필드 · 고장)는 이 프로파일을 거치지 않고 지금처럼 바로 D(또는 구동기 안전 감속)로 서는 경로를 유지하는 것이 맞다. S 커브는 평소 정지에만 쓴다. **[추론]**
- 시간 비용: 한 번 출발하고 서는 동안 늘어나는 시간은 (A + D)/(2J) 다. A 0.8 · D 1.2 에서 J = 2 면 0.5 s · J = 1 이면 1.0 s 다. **[추론: 유도]**

---

## 3. 실제 쓰임

### 3-1. 상용 제어기

- **Kollmorgen(서보 · KAS)**: 저크 입력이 0 이 아니면 S 커브, 0 이면 사다리꼴이다. 가속 입력은 S 커브의 최대 가속이고 저크 입력은 그 최대 가속으로 들고 나는 일정한 변화율이다. **[출처 14]** 이것은 서보 모션 문서이지 NDC8 AGV 제어기 문서가 아니다. NDC8 의 프로파일 · 저크 값은 **[미확인]**.
- **SEW-EURODRIVE(MOVIKIT)**: 저크 시간(ms)으로 저크를 정하고, 위치 결정은 설정한 저크 시간의 두 배만큼 늘어난다고 적는다. 「가변 저크」 기능도 있다. **[출처 15]** AGV 용 MAXOLUTION 의 기본 저크 값은 **[미확인]**.
- **BlueBotics ANT · MiR · OMRON · KUKA**: 공개 문서에서 속도 프로파일 방식이나 저크 값을 찾지 못했다. **[미확인]**
- 산업 서보 · PLC 쪽은 「사다리꼴 = 저크 0 설정, S 커브 = 저크 > 0 설정」이 표준 관례이고, 우리 `DriveProfile` 의 `linear_jerk` 의미와 같다. **[출처 14 + 추론]**

### 3-2. 오픈소스

- **Nav2 속도 다듬개**: 속도 · 가속 한도만 있고 저크 한도는 없다. **[출처 4]** Ruckig 로 저크를 넣으려던 Nav2 PR #2816 은 2023 년 이후 열린 채 충돌로 멈춰 있다. 관리자는 운동학 한도를 끌 수 있게 하라고 했고, 저크 한도는 다듬개로 옮기자는 의견이 있었다. **[출처 5]**
- **MoveIt**: Ruckig 으로 팔 궤적에 저크 한도를 거는 다듬기가 있다(팔이지 이동 로봇이 아니다). **[출처 4 검색 결과]**
- **Autoware(자율주행차)**: 경로 전체의 속도를 OSQP 로 최적화하는 속도 다듬개가 있고, 기본 JerkFiltered 는 저크와 한도 위반을 비용에 넣는다. **[출처 13]**
- 정리하면, ROS 계 이동 로봇 오픈소스는 아직 저크를 기본으로 다루지 않고, 자율주행차 쪽은 저크를 넣은 최적화를 쓴다. **[출처 4, 5, 13 + 추론]**

---

## 4. 저크 · 가속 기본값의 근거 수치

| 근거 | 가속 | 저크 | 출처 |
|---|---|---|---|
| 철도: 잡지 않고 선 승객 | 0.6 m/s² | 1 m/s³ | 출처 16 |
| 철도: 손잡이를 잡고 선 승객 | 2.0 m/s² | 3 m/s³ | 출처 16 |
| 철도 곡선 횡방향 | 0.1 g | 0.03 g/s(≈ 0.3 m/s³) | 출처 16 |
| 자동 차량 승차감 ISO 인용(20 · 5 m/s) | +2 / −3.5 m/s² | −5 / −2.5 m/s³ | 출처 16(근거 없는 값이라고 지적) |
| 버스 출발 실측 | 0.8 – 2.5 m/s² | 최대 15.7 m/s³ | 출처 16 |
| 창고 LGV 최소 시간 계획 실험 | 1.5 m/s²(법선 1) | 1 m/s³ | 출처 8 |
| 승강기 승차감(메인 1 차 조사) | | 0.7 – 1.4 m/s³ | 메인 |
| 창고 로봇 시뮬레이션(적재 / 빈 차) | 0.25 / 0.5 m/s² | 없음 | 출처 11 |

- AGV · AMR 전용 표준 저크 값과 제품 기본값은 찾지 못했다. **[미확인]**
- 짐: 짐이 미끄러지지 않으려면 가속이 짐과 바닥판 사이 마찰 μ·g 보다 작아야 하므로 짐을 지키는 것은 주로 가속 한도이고, 저크는 짐 · 차체의 흔들림(진동)을 덜 일으키는 쪽으로 작용한다. **[추론]**
- 슬립: 바퀴 견인 한도는 마찰 계수와 바퀴가 받는 하중으로 정해진다. **[출처 19]** 가속이 바뀌는 순간 차체가 앞뒤로 기울며 바퀴 하중이 옮겨 가므로, 저크가 무한이면 그 하중 이동이 순간적으로 일어나 캐스터 뜸 · 구동륜 하중 감소가 생긴다. S 커브는 이 이동을 램프 시간에 걸쳐 나눠 차체 진동을 덜 일으킨다. **[추론 · 캐스터 뜸과 저크의 정량 관계는 미확인]** 사다리꼴은 저크가 무한이라 슬립 · 진동 · 마모를 낳고 무거운 AGV 에서 슬립을 막는 데 S 커브가 중요하다는 설명 글이 있다. **[출처 20 · 업체 해설 수준]**
- **권고 출발값 [추론]**: 직진 J = 2 m/s³ 를 기본으로 둔다. 이 값이면 A 0.8 까지 0.4 s · D 1.2 까지 0.6 s 에 닿아 20 ms 주기로 20 – 30 주기의 램프가 되고, 서는 거리는 0.45 m 늘며, 출발 · 정지 한 번에 0.5 s 가 늘어난다. 철도 손잡이 기준(3)과 선 승객 기준(1) 사이이고, 자동 차량 ISO 인용(2.5 – 5)보다 부드럽다. 적재 시 · 바닥이 나쁜 현장은 1 – 1.5, 가벼운 소형 모델은 3 – 5 를 옵션으로 둔다. 최종 값은 Pulse 의 S 커브 연구와 현장 실측으로 정한다.

---

## 5. Rust 구현

| 크레이트 | 내용 | 라이선스 | 상태(crates.io · 2026-11-06 조회) | 비고 |
|---|---|---|---|---|
| `rsruckig` | Ruckig 의 Rust 이식 | MIT | 3.0.1 · 2026-08-29 갱신 · 내려받기 약 10.5 만 | no_std 지원하나 `alloc` 필요 · 배열은 스택 또는 힙 선택 · 자유도 수 컴파일 때 고정 가능 · 추적 루프의 할당 수 검사 시험이 있다 · 클라우드 · Pro 대부분은 이식 안 함 · 경유점은 자체 해법(최적 아님 · 평균 1.4 % 길다) · 별 29 · 관리자 1 명 **[출처 21, 22]** |
| `ruckig` | Ruckig 공식 저장소(pantor)가 올린 크레이트 | MIT | 0.19.4 · 2026-07-15 · 내려받기 약 1.8 천 | C++ 약 2.2 만 줄 + Rust 약 340 줄로 보아 C++ 감싸기로 보인다 **[출처 21 · 감싸기 여부는 추론]** |
| `ferromotion-ruckig` | Ruckig Community S 커브를 Rust 로 옮겼다고 적은 크레이트 | MIT 또는 Apache-2.0 | 0.73.0 · 2026-09-15 · 내려받기 약 1.7 천 · 별 2 | 품질 정보 없음 **[출처 21, 23]** |
| `copp` | TOPP2-RA · TOPP3 · COPP 계열 | MIT | 0.2.x · 2026 첫 판 | clarabel · rayon · nalgebra 의존 · RT 루프에는 맞지 않음 · 비 RT 천장 계산 후보 **[출처 7]** |
| `caliper-motion` | S 커브 프로파일 · 재시간화(팔용) | 미확인 | 0.2.1 · 2026-07 | **[출처 21 · 품질 미확인]** |

- 원본 Ruckig 에 대한 사실: Community 판은 학술 프로젝트의 최종 상태이고 수치 안정성 · 견고성 문제가 알려져 있으며, 실서비스에는 Pro 를 권한다고 공식 문서가 적는다. **[출처 2]** 경유점은 Community 에서 클라우드 API 로만 되고 실시간이 아니다. **[출처 3]**
- **[추론]** 1 자유도 S 커브는 수백 줄이면 직접 짤 수 있고, 지금 `VelocityShaper` 에 이미 `ramp_with_jerk` · `slowing_jerk` 가 있다. 외부 크레이트에 RT 경로를 맡기면 할당 · 반복 상한 · 유지 관리(관리자 1 명) 위험을 진다. 그래서 기본은 직접 구현하고, `rsruckig` 는 dev-dependency 로 두어 「직접 구현한 궤적이 시간 최적에 맞는가」를 대조하는 시험 오라클로 쓰는 것을 권한다.

---

## 6. 권고

### 6-1. 기본값 (첫 구현 다음 판)

**1 차원 저크 제한 OTG 를 직접 구현한 「S 커브」** 를 기본으로 권한다. **[추론]**

- 입력: 지금 (v, a) · 앞의 정지 지점까지 남은 거리 · 속도 천장(구간 속도 · 곡률 · 관제 상한) · A · D · J.
- 매 주기: §2 의 닫힌 식으로 「지금 감속을 시작해야 하는가」를 판단하고, 아니면 천장을 향해 저크 제한으로 가속 · 유지한다. 반복이 없거나 상한이 있어 최악 계산 시간이 상수다.
- 포트 약속: `stop_distance_upper(v, a)`(그리고 필요하면 하한)를 닫힌 식으로 내준다. 정지 예측 · 기동 검사 · 안전 필드 크기가 이 하나에 기댄다.
- 근거: (1) 1 차원이라 OTG 로 충분하고 계산이 µs 대다 **[출처 1, 9 + 추론]** · (2) 서는 거리 상한을 닫힌 식으로 낸다 **[추론]** · (3) 관제의 주행 중 상한 변경을 매 주기 그대로 받는다 **[출처 1 + 추론]** · (4) 현장의 S 커브 관행 · 슬립 · 캐스터 뜸 문제에 맞는다(Master 현장 사실) · (5) 산업 서보 관례(저크 0 = 사다리꼴)와 같은 매개변수 뜻이라 사다리꼴과 한 구현에 담을 수도 있다 **[출처 14]**.
- 비상정지는 이 경로를 거치지 않고 지금처럼 바로 선다.

### 6-2. 옵션 후보

1. **사다리꼴(지금 구현 · J = 무한)**: 첫 구현이자 강성 높은 소형 모델 · 시험용으로 남긴다.
2. **Ruckig 계열(`rsruckig`)을 1 자유도로 쓰는 구현**: 같은 포트 약속(§2 식)을 지키는 조건으로 옵션에 둔다. 다만 RT 루프에 넣기 전에 할당 0 · 최악 시간을 RT PC 에서 재야 한다.
3. **2 층 구조의 위층(비 RT · 구간을 받을 때)**: 곡률 · 횡가속 · 노드 정지에서 속도 천장을 미리 만든다. TOPP-RA 계열(저크 없는 2 차)이면 충분하고, 기본 OTG 가 그 천장을 따른다. 포트의 다른 칸이 아니라 기본 구현의 입력을 만드는 단계로 두는 것이 맞다.
4. **슬립 적응(나중)**: 슬립 감지기가 A · J 를 낮춰 주는 장치. 프로파일 구현과 따로 두면 어느 구현에도 붙는다.
5. **NMPC**: 경로망 위 속도 계획의 옵션으로는 권하지 않는다. 최악 시간과 서는 거리 상한을 따로 증명해야 하고, 얻는 것(마찰 모델 제약)은 마찰 추정이 있어야 의미가 있다. 회피 쪽 MPPI(ADR-010)에 맡긴다.

---

## 7. 미확인 목록

1. 상용 AGV · AMR 제어기(Kollmorgen NDC8 · BlueBotics ANT · SEW MAXOLUTION · MiR · OMRON · KUKA)가 경로 위 속도에 쓰는 프로파일 방식과 기본 저크 값.
2. AGV · AMR 전용 저크 표준 값 또는 업계 관행 수치. ISO 3691-4 에 제동 저크 규정이 있는지(공개 자료로는 못 찾음).
3. 저크 값과 슬립 · 캐스터 뜸 · 자세 안정 시간의 정량 관계(우리 바닥 · 휠 실측 필요).
4. 「NMPC 가 고속 AGV 주행에서 주류」 주장의 산업 근거.
5. `rsruckig` 의 RT 루프 최악 시간 · 할당 0 여부(우리 RT PC 실측 필요) · `ruckig` 크레이트가 C++ 감싸기인지.
6. `stand_reach_m` 등 각 소비처에서 서는 거리를 길게 잡는 쪽이 보수적인지 짧게 잡는 쪽이 보수적인지.
7. Ruckig 논문 외 Consolini 등 2021 논문의 실제 계산 시간(본문 실험 절을 다 읽지 못함).

---

## 출처 URL

1. Berscheid · Kröger, "Jerk-limited Real-time Trajectory Generation with Arbitrary Target States", RSS 2021: https://arxiv.org/html/2105.04830v2
2. Ruckig benchmark 문서: https://docs.ruckig.com/benchmark.html
3. Ruckig GitHub README: https://github.com/pantor/ruckig
4. Nav2 velocity smoother: https://docs.ros.org/en/ros2_packages/kilted/api/nav2_velocity_smoother · MoveIt Ruckig smoothing: https://moveit.picknik.ai/main/api/html/classtrajectory__processing_1_1RuckigSmoothing.html
5. Nav2 PR #2816: https://github.com/ros-navigation/navigation2/pull/2816
6. Pham · Pham, "A New Approach to Time-Optimal Path Parameterization based on Reachability Analysis": https://arxiv.org/pdf/1707.07239
7. copp 크레이트: https://docs.rs/crate/copp/0.1.0
8. Consolini · Locatelli · Minari, "A sequential approach for speed planning under jerk constraints" (IEEE TASE 2021): https://ar5iv.arxiv.org/html/2105.15095
9. Artuñedo · Villagra · Godoy, "Jerk-Limited Time-Optimal Speed Planning for Arbitrary Paths" (IEEE T-ITS 2021): https://portal.effra.eu/result/show/250529 · Lini · Piazzi · Consolini, "Algebraic Solution to Minimum-Time Velocity Planning": https://typeset.io/pdf/algebraic-solution-to-minimum-time-velocity-planning-48zwdpfohx.pdf
10. "Model Predictive Control for Trajectory following of Automated Guided Vehicles" (ek robotics · Freiburg syscop): https://www.syscop.de/event/model-predictive-control-trajectory-following-automated-guided-vehicles · https://www.syscop.de/files/job_offers/MPC_for_Trajectory_Following_of_Automated_Guided_Vehicles.pdf
11. "Multi-Agent Path Finding with Real Robot Dynamics and Interdependent Tasks for Automated Warehouses": https://arxiv.org/pdf/2408.14527
12. Shimizu 외, "Jerk Constrained Velocity Planning for an Autonomous Vehicle: Linear Programming Approach": https://arxiv.org/pdf/2202.10029
13. Autoware motion velocity smoother 설계 문서: https://tier4.github.io/autoware.iv/pulls/2117/planning/scenario_planning/common/motion_velocity_smoother/motion_velocity_smoother-design · https://autowarefoundation.github.io/autoware.universe/pr-8298/planning/autoware_velocity_smoother
14. Kollmorgen KAS, "S-curve and Trapezoidal Acceleration / Deceleration": https://webhelp.kollmorgen.com/KAS/Content/3.UnderstandKAS/S-curve-Trapezoidal-Acceleration-Deceleration.htm
15. SEW-EURODRIVE MOVIKIT 저크 매개변수: https://download.sew-eurodrive.com/download/html/30585562/en-EN/42804843531.html · https://download.sew-eurodrive.com/download/html/27785068/en-EN/31561455627.html · https://download.sew-eurodrive.com/download/html/27785432/en-EN/35952552075.html
16. 승객 승차감 수치(철도 · 버스 · 자동 차량): https://link.springer.com/10.1007/s40864-015-0012-y · https://the-contact-patch.com/book/general/g0216-passengers-in-motion · https://frontiersin.org/articles/10.3389/fbioe.2021.680883/full · https://repository.tudelft.nl/file/File_e43765bf-dcb9-4358-9f33-0e76ad3a707c?preview=1
17. "Minimum-Time Trajectory Generation for Wheeled Mobile Systems Using Bézier Curves with Constraints on Velocity, Acceleration and Jerk": https://www.ncbi.nlm.nih.gov/pmc/articles/PMC9959204/
18. 휠 슬립 토크 제어 특허(그리드 짐 처리 로봇): https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/12578738
19. 바퀴 견인 한도 · 하중 이동(Málaga 논문 · 차동 구동 견인 논문): https://core.ac.uk/download/322386083.pdf · https://core.ac.uk/download/215331193.pdf
20. 업체 해설(사다리꼴 무한 저크 · S 커브): https://chipsilicon.pages.dev/technology/motion_profiling_in_robots.html
21. crates.io 검색 "ruckig": https://crates.io/api/v1/crates?q=ruckig · https://crates.io/api/v1/crates/ruckig
22. rsruckig: https://github.com/petrikosk/rsruckig
23. ferromotion: https://github.com/dcharlot-physicalai-bmi/ferromotion
24. ISO 3691-4 목차(DIN): https://www.din.de/de/mitwirken/normenausschuesse/nam/veroeffentlichungen/wdc-beuth:din21:314659241/toc-3213812/download
