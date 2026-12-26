import { describe, expect, it } from 'vitest';
import { FINDING_MS, SHOWN_MS, offBy, poseStage, type PoseRequestLive } from './poseRequest';

const SENT = 1_000_000;
const request = (state: PoseRequestLive['state'], answered_ms: number | null = SENT + 500): PoseRequestLive => ({
  request_id: 'r1',
  x: 1,
  y: 2,
  theta: 0,
  by: 'u1',
  sent_ms: SENT,
  answered_ms,
  state,
});

describe('offBy', () => {
  it('gives the distance and the heading apart, and nothing when the robot gave no distance', () => {
    expect(offBy({ ...request('refused'), off_mm: 3240, off_mrad: 1571 })).toEqual({ m: '3.2', deg: '90' });
    expect(offBy({ ...request('refused'), off_mm: 3240 })).toEqual({ m: '3.2', deg: '0' });
    expect(offBy(request('refused'))).toBeNull();
  });
});

describe('poseStage', () => {
  it('says nothing when none was sent, or the fleet says a state this console does not know', () => {
    expect(poseStage(null, false, SENT)).toBeNull();
    expect(poseStage(request('queued' as PoseRequestLive['state']), false, SENT)).toBeNull();
  });

  it('keeps an unanswered request in view however long it takes', () => {
    expect(poseStage(request('sent', null), true, SENT + SHOWN_MS * 2)).toBe('sent');
    expect(poseStage(request('working', null), false, SENT + SHOWN_MS * 2)).toBe('working');
  });

  it('does not read "taken" as found until the robot knows its position', () => {
    expect(poseStage(request('taken'), false, SENT + 1_000)).toBe('finding');
    expect(poseStage(request('taken'), false, SENT + 501 + FINDING_MS)).toBe('lost');
    expect(poseStage(request('taken'), true, SENT + 1_000)).toBe('found');
  });

  it('drops an ended request after a while, unless the robot still does not know its position', () => {
    const late = SENT + 501 + SHOWN_MS;
    expect(poseStage(request('taken'), true, late)).toBeNull();
    expect(poseStage(request('refused'), true, late)).toBeNull();
    expect(poseStage(request('refused'), false, late)).toBe('refused');
    // No answer has no time of its own; it is counted from the sending.
    expect(poseStage(request('no_answer', null), true, late)).toBeNull();
    expect(poseStage(request('no_answer', null), false, late)).toBe('noAnswer');
  });
});
