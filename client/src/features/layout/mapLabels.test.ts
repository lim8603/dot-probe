import { describe, expect, it } from 'vitest';

import { sharedLabelHead } from './mapLabels';

describe('sharedLabelHead', () => {
  it('drops the site head robots share, up to its last separator', () => {
    expect(
      sharedLabelHead(['secondary_battery_050-roll_lift-005', 'secondary_battery_050-small_lift-006']),
    ).toBe('secondary_battery_050-');
  });

  it('cuts at a separator, never inside a word or number', () => {
    expect(sharedLabelHead(['lift-006', 'lift-009'])).toBe('lift-');
    expect(sharedLabelHead(['AMR10', 'AMR11'])).toBe('');
  });

  it('shares nothing with a single label or without a common head', () => {
    expect(sharedLabelHead(['site-lift-001'])).toBe('');
    expect(sharedLabelHead(['a-1', 'b-1'])).toBe('');
    expect(sharedLabelHead([])).toBe('');
  });

  it('leaves every label a part of its own', () => {
    expect(sharedLabelHead(['site-', 'site-lift'])).toBe('');
  });
});
