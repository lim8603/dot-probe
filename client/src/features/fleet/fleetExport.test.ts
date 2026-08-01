import { describe, expect, it } from 'vitest';
import { csvCell, toCsv } from './fleetExport';

describe('csvCell', () => {
  it('평범한 값은 그대로 둔다', () => {
    expect(csvCell('AMR-001')).toBe('AMR-001');
    expect(csvCell('작업 실패')).toBe('작업 실패');
  });

  it('구분자·개행이 있으면 감싼다', () => {
    expect(csvCell('a,b')).toBe('"a,b"');
    expect(csvCell('a\nb')).toBe('"a\nb"');
  });

  // 감싸기만 하고 안의 따옴표를 안 두 번 적으면 칸이 조기 종료돼 이후 열이 밀린다.
  it('안의 따옴표는 두 번 적는다', () => {
    expect(csvCell('T-1: "link lost"')).toBe('"T-1: ""link lost"""');
  });
});

describe('toCsv', () => {
  it('헤더와 행을 CRLF 로 잇는다', () => {
    expect(toCsv(['시각', '로봇'], [['14:52', 'AMR-001'], ['14:47', 'AMR-002']])).toBe(
      '시각,로봇\r\n14:52,AMR-001\r\n14:47,AMR-002',
    );
  });

  it('행이 없어도 헤더는 남는다 (빈 파일이 아니라 빈 표다)', () => {
    expect(toCsv(['시각', '로봇'], [])).toBe('시각,로봇');
  });
});
