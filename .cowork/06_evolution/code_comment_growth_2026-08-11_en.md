# Code Comment Growth — 762 Commits of Comments
### AI-Human Cowork · Code Metric (2026-03-30 to 08-10)

> Sampling the **762-commit** history at each week’s end, counting **comment-only lines** in `.rs / .ts / .tsx`.

| Cumulative comments | Code (comments excl.) | Comment ratio | Rust : TS |
|:--:|:--:|:--:|:--:|
| **29,545 lines** (**18×** vs 4/5) | **112,555 lines** | **20.8%** (steady ~20%) | **23,965 : 5,580** |

---

## 1. Weekly Cumulative Comment Lines (lines: Total / Rust — the gap = TS)

```mermaid
xychart-beta
  title "Cumulative comment lines (Total vs Rust)  ·  May=no commits (flat)  ·  7/19 TS frontend lands"
  x-axis [w4/5, w4/12, w4/19, w4/26, w5/3, w5/10, w5/17, w5/24, w5/31, w6/7, w6/14, w6/21, w6/28, w7/5, w7/12, w7/19, w7/26, w8/2, w8/9, "w8/16"]
  y-axis "comment lines" 0 --> 30000
  line [1620, 3441, 6982, 10190, 10190, 10190, 10190, 10190, 10190, 10190, 10190, 11065, 13065, 14559, 14570, 16740, 20168, 23804, 28694, 29545]
  line [1590, 3411, 6952, 10160, 10160, 10160, 10160, 10160, 10160, 10160, 10160, 11035, 13034, 14271, 14282, 15072, 16816, 19353, 23262, 23965]
```

*Upper line = Total, lower line = Rust. The gap between them is TS/TSX comments.*

---

## 2. Weekly Data (cumulative)

| Week (end) | Rust cmt | TS cmt | **Total cmt** | Code | Ratio | Weekly add |
|---|--:|--:|--:|--:|--:|--:|
| 4/5  | 1,590 | 30 | 1,620 | 10,242 | 13.7% | +1,620 |
| 4/12 | 3,411 | 30 | 3,441 | 18,280 | 15.8% | +1,821 |
| 4/19 | 6,952 | 30 | 6,982 | 29,122 | 19.3% | +3,541 |
| **4/26 ▲** | 10,160 | 30 | 10,190 | 36,190 | **22.0%** | +3,208 |
| May (flat) | 10,160 | 30 | 10,190 | 36,190 | 22.0% | +0 |
| 6/21 | 11,035 | 30 | 11,065 | 39,202 | 22.0% | +875 |
| 6/28 | 13,034 | 31 | 13,065 | 47,556 | 21.6% | +2,000 |
| 7/5  | 14,271 | 288 | 14,559 | 54,414 | 21.1% | +1,494 |
| 7/12 | 14,282 | 288 | 14,570 | 54,426 | 21.1% | +11 |
| **7/19 ▼** | 15,072 | 1,668 | 16,740 | 70,470 | **19.2%** | +2,170 |
| 7/26 | 16,816 | 3,352 | 20,168 | 82,805 | 19.6% | +3,428 |
| 8/2  | 19,353 | 4,451 | 23,804 | 95,034 | 20.0% | +3,636 |
| 8/9  | 23,262 | 5,432 | 28,694 | 111,265 | 20.5% | +4,890 |
| **8/16** | 23,965 | 5,580 | **29,545** | 112,555 | 20.8% | +851 |

▲ peak ratio · ▼ trough right after the TS frontend inflow.

---

## 3. Reading

1. **Comments grew 18×** (1,620 → 29,545) — but code grew 11× too (10k→112k). Read the **ratio**, not the absolute count.
2. **The ratio held steady at ~20%.** It rose from 13.7% to 22% by late April, then flattened. That volume exploded without the ratio inflating reads as the **comment-brevity discipline (#121·#139)** holding it down.
3. **The ratio dipped (→19.2%) when the TS frontend landed in July.** TS comment density (~16.7%) is lower than Rust’s (~22.1%), pulling the average down.
4. **May is flat = no commits** — the same gap window as the defect retrospective.

---

