# 이동로봇 운영 모드 · 모드 선택기 — 안전 규격 조사

> **조사 배경 (2026-08-09 #148)** — TASK-166(로봇 상태 축 분리) 착수 전 Master 지시:
> *"ISO 에 이동로봇의 운영에 관한 항목이 있을 것 같은데 먼저 검색해 보고 단어든,
> 운영 방안이든 다시 생각해 볼까?"* · *"보통 이동로봇 제조사들이 전원키, 자동, 수동을
> 모두 키버튼으로 만드는 건 다 이유가 있을 거야."*
>
> **둘 다 맞았다.** 어휘는 ISO 3691-4 가 이미 정해 놓았고, 열쇠는 IEC 60204-1 이 요구한다.
>
> ⚠ **전부 2차 출처다**(규격 본문 유료). 조항 번호까지 확인된 것은 **IEC 60204-1 두 건**뿐이다.

---

## 1. ISO 3691-4 — 무인 산업 트럭 (AGV · AMR)

**정식 명칭** — *Industrial trucks — Safety requirements and verification — Part 4:
Driverless industrial trucks and their systems*
**판** — 2020(초판) → **2023(2판, 현행)** · 개정 진행 중(ISO/CD 3691-4)
**대상** — automated guided vehicles(AGV) · **autonomous mobile robots(AMR)** 및 그 시스템.
AMR 을 **명시적으로** 든다 — 우리 제품이 관제하는 기계가 정확히 이 범주다.

### 1-1. 운영 모드 — 세 가지를 이름으로 든다

| 규격 어휘 | 내용 | 확인 수준 |
|---|---|---|
| **automatic mode** | 자동 운전. 개시·허가에 **운영자의 조작이 필요할 수 있다** | 내용 확인 · 조항 번호 미확인 |
| **manual mode** | *"모든 조작이 **운영자의 통제** 아래 있는 운영 상태"* | 내용 확인 · 조항 번호 미확인 |
| **maintenance mode** | *"**정비를 위해** 트럭 기능을 **수동 조작**하게 하는 모드"* | 내용 확인 · 조항 번호 미확인 |

그리고 규격은 **모드 전환과 허가(enabling) 규칙**을 함께 둔다. 2023 판은
**hybrid(수동 + 자동) 트럭**을 명시적으로 다룬다.

⚠ **`maintenance` 는 고장이 아니다** — 정의 자체가 *"정비 목적의 수동 조작"* 이다.
정비 모드를 오류로 보고하는 구현은 **규격 어휘를 어긴다**(TASK-166 결함 ⓑ).

### 1-2. 인체 감지 · 속도 — 모드가 안전 기능의 강도를 정한다

| 요구 | 내용 |
|---|---|
| **인체 감지 무효화(override)** | **manual · maintenance 모드에서만 허용** |
| **자동 모드의 muting** | **0.3 m/s 이하**에서만 허용 |
| **과속 감지** | 제조사가 정한 정격 속도를 넘으면 **정지를 개시**해야 한다 (2023 판) |
| **enabling device** | *"기동 제어와 함께 쓰이는 추가 수동 조작 장치로, **연속 작동 중일 때만** 기계가 기능하게 한다"* |

**이 한 줄이 우리 설계에서 가장 무겁다** — 수동·정비 모드 로봇은 **인체 감지가 꺼져 있을 수
있다.** 즉 그 로봇 주변에 사람이 보호장치 없이 있을 수 있다.

### 1-3. 적용 제외 (normative exclusions)

순수 기계적 유도만 받는 트럭 · **원격조작 트럭** · 폭발성 분위기 · 공로(public roads) ·
원자력 · 극한 기후 환경.

---

## 2. IEC 60204-1:2016 — 기계류 전기장비 안전

**정식 명칭** — *Safety of machinery — Electrical equipment of machines — Part 1: General
requirements*

### 2-1. §9.2.3.5 — 모드 선택기 (조항 번호 확인됨)

여러 모드로 동작하는 기계에 요구되는 것 셋:

1. **각 위치에서 잠글 수 있는(lockable) 모드 선택기**를 갖춰야 한다
2. **각 위치는 식별 가능**해야 하고 **정확히 하나의 운영 모드**에 대응해야 한다
3. **모드 선택 그 자체가 기계 동작을 개시해서는 안 된다** — 별도의 조작이 더 필요하다

**→ 「자동/수동 열쇠 스위치」의 근거가 여기다.** 잠글 수 있어야 하니 열쇠이고, 위치마다
하나의 모드여야 하니 배타적 셀렉터다.

### 2-2. §5.3 — 전원 차단기 (조항 번호 확인됨)

전원 차단(격리) 장치는 **OFF 위치에서 잠글 수 있어야** 한다(패드락 등). 의도치 않은 ·
잘못된 투입을 막는 수단을 두어야 한다.

**목적은 정비·수리 중 예기치 않은 기동을 막는 것**이다 — 즉 **전원 열쇠는 모드 열쇠와
다른 안전 기능**이다(격리/LOTO).

**→ 열쇠 세 개는 취향이 아니라 세 가지 안전 기능의 물리적 구현이다:**
격리(전원) · 모드 선택 잠금 · 위치별 단일 모드.

---

## 3. ISO 10218-1 — 산업용 로봇 (고정 로봇)

**정식 명칭** — *Robotics — Safety requirements for robots and robot systems* (2025 개정판)

**이동로봇이 아닌데 왜 여기 있나** — Master 질문(*"고정 로봇들도 배차라고 할 거야?"*)에서
확인한 것: **모드 축은 형상을 넘어 같은 모양**이다.

| 모드 | 내용 |
|---|---|
| **automatic mode** | 태스크 프로그램을 실행하는 모드 |
| **manual reduced speed (T1)** | jogging · 티칭 · 프로그래밍 · 프로그램 검증용. **TCP 속도 250 mm/s 이하**. 자동 모드가 금지된 상태 |
| **manual high speed (T2)** | 250 mm/s 를 넘는 속도로 조작. 고속 프로그램 검증용 |

**모드 전환 수단 = 티치펜던트의 열쇠 스위치.**
**2025 개정** — T2 는 **방호구역 밖으로 제한**되고, 구역 내에서는 **T1 만** 허용된다.

**→ 결론 2건**
- *"자동이 아닌 모드는 사람이 열쇠로 잠가 고른다"* 는 **로봇 형상과 무관한 규칙**이다.
- 그래서 우리 어휘도 **형상 중립**이어야 한다 — 「배차」가 아니라 **작업 할당**.

---

## 4. Probe 설계에 미친 것 (TASK-166)

| | 규격이 말하는 것 | 계약에 미친 결론 |
|---|---|---|
| 가 | 모드 선택기는 **잠긴다** (IEC 60204-1 §9.2.3.5) | **모드는 소프트웨어가 바꿀 수 없다** — 계약에서 읽기 전용. 「자동으로 되돌리기」 기능은 만들 수 없다 |
| 나 | 각 위치 = **정확히 하나의** 모드 (같은 조항) | enum 이 배타적이어야 한다. *"작업을 가진 상태의 수동"* 은 **모드 × 활동** 조합이므로 **한 칸에 담을 수 없다** |
| 다 | manual·maintenance 에서 **인체 감지 무효화 허용** (ISO 3691-4) | **수동·정비 로봇에 작업을 할당하면 안 된다.** 편의 문제가 아니라 **보호장치가 꺼져 있을 수 있는 자리로 로봇을 보내는 일** |
| 라 | **모드 선택만으로 기동 금지** (IEC 60204-1 §9.2.3.5) | 〔관찰〕 `Manual → Automatic` 복귀가 **곧 작업 재개는 아니다.** 기계 층 요구이나 관제 층에도 같은 질문이 선다 |
| 마 | `maintenance` 정의 = **정비 목적의 수동 조작** (ISO 3691-4) | **정비는 고장이 아니다** — 로스터가 「오류」라 말하면 사람이 헛걸음한다 |
| 바 | 세 규격이 같은 3모드 구조 (ISO 3691-4 · ISO 10218-1) | 어휘를 **규격에서 가져온다**: `Automatic` · `Manual` · `Maintenance`. 우리가 지어낼 것이 아니었다 |

---

## 5. 미조사 — 후속 후보

| 규격 | 왜 필요할 수 있나 |
|---|---|
| **ISO 3691-4 조항 번호** | 위 §1 은 **내용만** 확인됐다. 인증 서면에 인용하려면 원문 필요 |
| **ISO 13850** 비상정지 | `RobotFault::EmergencyStop` 의 규격 근거. 정지 카테고리(0/1/2)와 복귀 요구 |
| **ISO 14118** 예기치 않은 기동 방지 | IEC 60204-1 §5.3 의 상위 개념. LOTO 절차 |
| **ISO 13849-1** 안전 관련 제어부 (PL) | 이미 프로젝트에 등장(RSK-014 · ADR-012 §ProtectiveStopPort). 우리가 안전 기능을 **구현**하게 되면 직접 걸린다 |
| **ISO 12100** 위험성 평가 | 위 전부의 상위 방법론 |
| **ISO/TS 15066** 협동 로봇 | 협동 작업이 요구로 들어올 때 |
| **ISO 8373** 로보틱스 용어 | 조사했으나 모드 정의 발췌 실패 — 용어 SSOT 로 쓸 수 있는지 미확인 |
| **ANSI/ITSDF B56.5** | ISO 3691-4 의 미주 대응 규격. 미주 조달 시 |
| **EU 기계류 규정 2023/1230 안전 조항** | [사이버 조항만 조사돼 있다](../security/global_cybersecurity_requirements.md) — *"AMR 은 감독자에게 실시간 정보를 주고 정지·재배치·시작으로 개입할 수 있어야 한다"* 는 이미 확인된 요구이고, **그 나머지 안전 조항은 미조사** |

⚠ **우리는 지금 안전 기능을 구현하지 않는다** — 인체 감지·비상정지·속도 제한은 로봇
제조사의 안전 PLC 가 든다. 우리 쪽 요구는 **그 상태를 정확히 읽고, 사람 손에 있는 로봇에
작업을 주지 않는 것**까지다. 그 경계가 흐려지면(우리가 안전 판정을 하게 되면)
**ISO 13849-1 PL 이 그때 직접 걸린다.**

---

## 출처

- [ISO 3691-4:2023](https://www.iso.org/standard/83545.html) · [ISO 3691-4:2020](https://www.iso.org/standard/70660.html) · [ISO/CD 3691-4 (개정 중)](https://www.iso.org/standard/88615.html)
- [ISO 3691-4:2023 개요 — ANSI Blog](https://blog.ansi.org/ansi/iso-3691-4-2023-driverless-industrial-trucks/)
- [TÜV Rheinland — ISO 3691-4:2020 백서](https://www.tuv.com/content-media-files/master-content/services/industrial-services/pdf/tuv-rheinland-automatic-guided-vehicles-whitepaper-en_neu.pdf)
- [Pilz — ISO 3691-4 개정판 발행](https://www.pilz.com/en-GB/company/news/articles/238928)
- [IEC 60204-1:2016](https://webstore.iec.ch/en/publication/26037) · [§9 해설 (Gt-Engineering)](https://www.gt-engineering.it/en/technical-standards/en-iec-standards/en-iec-60204-1-safety-of-machinery-electrical-equipment-of-machines/9-control-circuits-and-control-functions1229364355/) · [§5 해설](https://www.gt-engineering.it/en/technical-standards/en-iec-standards/en-iec-60204-1-safety-of-machinery-electrical-equipment-of-machines/5-incoming-supply-conductor-terminations-and-devices-for-disconnecting-and-switching-off655225309/)
- [ISO 10218-1:2025 개요 — ANSI Blog](https://blog.ansi.org/ansi/iso-10218-1-2025-robots-and-robotic-devices-safety/) · [ISO 10218-2 개정 해설 (CMS)](https://www.cobotsmachinerysafety.co.uk/10218-2-update)
- [ISO 8373 (Robotics — Vocabulary)](https://www.iso.org/standard/55890.html)
