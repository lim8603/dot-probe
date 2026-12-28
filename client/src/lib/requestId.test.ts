import { describe, expect, it } from 'vitest';
import { newRequestId } from './requestId';

describe('newRequestId', () => {
  it('is a version 4 UUID the server parses', () => {
    expect(newRequestId()).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
  });

  it('differs on every call', () => {
    expect(new Set(Array.from({ length: 50 }, newRequestId)).size).toBe(50);
  });
});
