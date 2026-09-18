-- ADR-074 — a payload type's handling and identification are closed vocabularies.
--
-- 0049 opened both as free text ("site vocabulary" · suggested from existing
-- rows). Two costs: the same meaning spelled three ways, and a translated label
-- stored as the value — switch the UI language and the row no longer matches
-- any option. Master (#206): both columns are codes from a fixed set; widening
-- the set is an ADR amendment plus a CHECK change here, never free text again.
--
-- Existing values: the known mockup / locale strings map to their code; anything
-- else is kept in `handling_notes` (the row's free-text field) rather than
-- dropped, and the column goes NULL.

UPDATE payloads SET handling_notes = CONCAT_WS(E'\n', handling_notes,
           '(이전 적재 방식: ' || handling || ')')
 WHERE handling IS NOT NULL
   AND handling NOT IN ('standard_single', 'standard_stacked', 'fork_stacked',
                        '표준 슬롯 · 단일 적재', 'Standard slot · single load', '标准槽位 · 单件装载',
                        '표준 슬롯 · 다단 적재', 'Standard slot · stacked load', '标准槽位 · 多层装载',
                        '포크 슬롯 · 다단 적재', 'Fork slot · stacked load', '叉槽 · 多层装载');

UPDATE payloads SET handling = CASE
    WHEN handling IN ('standard_single', '표준 슬롯 · 단일 적재', 'Standard slot · single load', '标准槽位 · 单件装载') THEN 'standard_single'
    WHEN handling IN ('standard_stacked', '표준 슬롯 · 다단 적재', 'Standard slot · stacked load', '标准槽位 · 多层装载') THEN 'standard_stacked'
    WHEN handling IN ('fork_stacked', '포크 슬롯 · 다단 적재', 'Fork slot · stacked load', '叉槽 · 多层装载') THEN 'fork_stacked'
    ELSE NULL END
 WHERE handling IS NOT NULL;

UPDATE payloads SET handling_notes = CONCAT_WS(E'\n', handling_notes,
           '(이전 인식 방식: ' || label_rule || ')')
 WHERE label_rule IS NOT NULL
   AND label_rule NOT IN ('qr', 'barcode', 'rfid', 'nfc', 'none',
                          'QR', '바코드', 'Barcode', '条码',
                          'RFID 태그', 'RFID tag', 'RFID 标签',
                          'NFC 태그', 'NFC tag', 'NFC 标签',
                          '없음 (타입만 추적)', 'None (type only)', '无（仅按类型追踪）');

UPDATE payloads SET label_rule = CASE
    WHEN label_rule IN ('qr', 'QR') THEN 'qr'
    WHEN label_rule IN ('barcode', '바코드', 'Barcode', '条码') THEN 'barcode'
    WHEN label_rule IN ('rfid', 'RFID 태그', 'RFID tag', 'RFID 标签') THEN 'rfid'
    WHEN label_rule IN ('nfc', 'NFC 태그', 'NFC tag', 'NFC 标签') THEN 'nfc'
    WHEN label_rule IN ('none', '없음 (타입만 추적)', 'None (type only)', '无（仅按类型追踪）') THEN 'none'
    ELSE NULL END
 WHERE label_rule IS NOT NULL;

ALTER TABLE payloads
    ADD CONSTRAINT payloads_handling_check
        CHECK (handling IS NULL OR handling IN ('standard_single', 'standard_stacked', 'fork_stacked')),
    ADD CONSTRAINT payloads_label_rule_check
        CHECK (label_rule IS NULL OR label_rule IN ('qr', 'barcode', 'rfid', 'nfc', 'none'));
