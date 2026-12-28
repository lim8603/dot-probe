# 안전 규격 리서치 (Safety)

기계·기능 안전 규격이 Probe 에 요구하는 것을 모아 두는 폴더.

| 문서 | 내용 |
|------|------|
| [machine_safety_requirements.md](machine_safety_requirements.md) | 이동로봇·산업로봇 운영 모드와 모드 선택기 요구 조사 (#148, TASK-166) |

---

## 이 폴더를 읽는 법

**`docs/security/` 와 다른 축이다.** 그쪽은 *사이버보안*(CRA · IEC 62443 · SBOM)이고
여기는 *기계·기능 안전*(ISO 3691-4 · IEC 60204-1 · ISO 10218)이다. 두 축이 만나는 자리가
하나 있는데 — **EU 기계류 규정 2023/1230** — 그 규정의 **사이버 조항**은
[global_cybersecurity_requirements.md](../security/global_cybersecurity_requirements.md) 가
들고 있고, **안전 조항은 아직 조사되지 않았다**(§미조사).

**이 폴더가 답하는 질문은 하나다** — *"현장의 관행처럼 보이는 것이 실은 규격 요구인가."*
#148 에서 Master 가 *"제조사들이 전원키·자동·수동을 다 키버튼으로 만드는 건 이유가 있을
거야"* 라고 했고, 찾아보니 **요구였다**. 그런 항목을 여기 모은다.

## 상태

**TASK-166**(로봇 상태 축 분리)이 이 조사의 첫 소비자다 — 조사 결과가 계약 어휘와
작업 할당 판정을 직접 바꿨다. 상세는
[.cowork/04_implementation/tasks/TASK-166.md](../../.cowork/04_implementation/tasks/TASK-166.md).

⚠ **AI 웹 조사 결과이지 안전 인증 판단이 아니다.** 규격 본문은 유료라 **전부 2차 출처**이고,
조항 번호까지 확인된 것은 IEC 60204-1 두 건뿐이다. 인증 서면에 인용하려면 원문이 필요하다.
