# TASK-196 — 알람 · 거부 사유를 사용자 언어로

| 항목 | 값 |
|---|---|
| 상태 | **Planned (#219)** — 방향 확정(Master #219 「확정」) · 스케줄 = TASK-193 R12 다음 |
| 담당 | Forge + Lux |
| Milestone | MS-007 · MS-005 |
| Intent | INT-002 · INT-006 |
| 유래 | #219 Master 「관제 알람 문구는 로그인한 사용자 언어로 처리 가능하지 않아?」 — Fleet 하위 축 거부 사유(「N mission(s) under way …」)가 영문, 알람 문장은 서버가 만든 한국어라 화면 언어와 따로 논다 |

## 실사 (#219)

- 등급 · 복구 방식은 서버가 코드만 보내고 콘솔이 번역한다(`fleet.json` `alarm.grade` · `alarm.recovery`).
- 알람 문장은 서버가 한국어로 만든다(`raise_fleet_alarm` · `raise_order_alarm` 발행 9곳 · `wire.rs` `AlarmLive.message`) → 콘솔 `OperationsPanel.tsx` 가 `alarm.message` 를 그대로 찍는다.
- 화면 언어는 머리의 전환기(`LanguageSwitcher`)로 바뀌지만 저장되지 않는다(`i18n.ts` `lng: 'ko'` · 감지 없음) — 새로 고침하면 한국어.
- 하위 축 거부 사유(`SafetyVerdict.reason`)는 자유 글 한 칸이다(ADR-048 §5 「운영자가 그대로 읽는다」).

## 결정 (Master #219 확정)

1. **알람 = 코드 + 값, 번역은 콘솔.** 서버는 `code` · `params`(주문 · 로봇 · 호스트 · 시각 등)를 보내고 콘솔이 현재 언어의 로캘 문장으로 채운다. 서버 문장은 키가 없을 때의 대체 문구로 남긴다.
2. **언어 = 로그인한 사용자의 설정.** 사용자 레코드에 언어를 저장하고 로그인 때 그 언어로 연다. 없으면 한국어.
3. **번역할 수 없는 글은 원문.** 로봇이 보고한 고장 문구 · 타사 SW 거부 사유는 원문 그대로. 우리 Fleet 의 거부 사유는 하위 축 계약에 **선택 칸 `reason_code` + 값**을 더해 번역한다(ADR-048 개정 2 · 채우지 않은 업체는 원문).

## 슬라이스

| # | 범위 | 게이트 |
|---|---|---|
| L1 | Fleet 알람에 `params` · 발행 9곳 코드 + 값 · openapi · 로캘 세 벌 문장 · 콘솔 「키 있으면 번역 · 없으면 원문」 | fleet 스위트 · tsc · eslint · vitest · 로캘 테스트 |
| L2 | 사용자 언어 저장 — Solution 사용자 레코드 칸 · 마이그레이션 · 로그인 응답 · 전환기가 저장 | solution 스위트 · e2e |
| L3 | 하위 축 `reason_code` + 값(ADR-048 Am.2) · Fleet 채움 · 에이전트 → Solution → 콘솔 전달 · order-sim 거부 사유도 | agent · solution 스위트 · 드릴 |
