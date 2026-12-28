import { describe, expect, it } from 'vitest';
import reducer, {
  alarmGradeRank,
  alarmsAcknowledged,
  connectionStatusChanged,
  displayPose,
  eventRowKeys,
  feedFilterChanged,
  filterTimeline,
  fleetUpdateReceived,
  filterRoster,
  fleetReached,
  liveViewChanged,
  poseSource,
  robotSelected,
  robotsSelectors,
  selectActiveAlarms,
  rewindAdvanced,
  rewindEntered,
  rewindEventMarksToggled,
  rewindExited,
  isRewinding,
  mergedFeed,
  notHeld,
  OLDER_LIMIT,
  rewindFrame,
  rewindLoadStarted,
  rewindModeSet,
  rewindScrubbed,
  rewindSpeedSet,
  rewindWindowLoaded,
  seedPoseCleared,
  seedPoseSet,
  orderWaitsForRobot,
  orderIsOpen,
  statusFilterToggled,
  timelineCleared,
  opsMoreFailed,
  opsMoreLoading,
  opsMorePageLoaded,
  opsMoreReset,
  TIMELINE_LIMIT,
  TRAIL_LIMIT,
  type FleetState,
  severityOf,
} from './fleetSlice';
import type { FleetEvent, FleetUpdate, OrderLive } from './fleetTypes';
import { loggedOut } from '../auth/authSlice';
import { newestFirst, recordedWallMs } from './fleetOpsHistory';

const ROBOT = 'robot-1';

function initialState(): FleetState {
  return reducer(undefined, { type: '@@INIT' });
}

function robot(state: FleetState, id: string) {
  return robotsSelectors.selectById({ fleet: state }, id);
}

function update(
  x: number,
  y: number,
  theta: number,
  simTimeMs = 1000,
  localized = true,
): FleetUpdate {
  return {
    sim_time_ms: simTimeMs,
    wall_time_ms: 0,
    robots: [
      {
        robot_id: ROBOT,
        serial_number: 'AMR-001',
        x,
        y,
        theta,
        velocity: 0,
        mode: 'Idle',
        battery: 0.8,
        localized,
        status: 'Ready',
        route: [],
      },
    ],
    events: [],
    missions: [],
    orders: [],
    zones: [],
    chargers: [],
    alarms: [],
  };
}

function event(
  kind: string,
  category: FleetEvent['category'],
  simTimeMs = 1000,
): FleetEvent {
  return {
    sim_time_ms: simTimeMs,
    kind,
    category,
    robot_id: null,
    mission_id: null,
    order_id: null,
    severity: null,
    detail: null,
  };
}

describe('fleet slice — seed pose vs measured pose precedence', () => {
  it('seedPoseSet creates a robot with unknown position and source seed', () => {
    const state = reducer(initialState(), seedPoseSet({ robotId: ROBOT, pose: { x: 3, y: 4, theta: 0.5 } }));
    const r = robot(state, ROBOT)!;
    expect(r.seedPose).toEqual({ x: 3, y: 4, theta: 0.5 });
    expect(r.livePose).toBeNull();
    expect(poseSource(r)).toBe('seed');
    expect(displayPose(r)).toEqual({ x: 3, y: 4, theta: 0.5 });
  });

  it('a measurement (fleetUpdateReceived) switches the displayed pose at once and keeps the seed', () => {
    let state = reducer(initialState(), seedPoseSet({ robotId: ROBOT, pose: { x: 3, y: 4, theta: 0.5 } }));
    state = reducer(state, fleetUpdateReceived(update(10, 20, 1.2)));
    const r = robot(state, ROBOT)!;
    // Precedence: live always wins when present.
    expect(poseSource(r)).toBe('live');
    expect(displayPose(r)).toEqual({ x: 10, y: 20, theta: 1.2 });
    // The seed is not lost.
    expect(r.seedPose).toEqual({ x: 3, y: 4, theta: 0.5 });
    expect(r.lastFrameMs).toBe(1000);
  });

  it('consecutive measurements update livePose and leave seedPose intact', () => {
    let state = reducer(initialState(), seedPoseSet({ robotId: ROBOT, pose: { x: 3, y: 4, theta: 0 } }));
    state = reducer(state, fleetUpdateReceived(update(1, 1, 0, 1000)));
    state = reducer(state, fleetUpdateReceived(update(2, 2, 0, 1200)));
    const r = robot(state, ROBOT)!;
    expect(displayPose(r)).toEqual({ x: 2, y: 2, theta: 0 });
    expect(r.seedPose).toEqual({ x: 3, y: 4, theta: 0 });
    expect(state.simTimeMs).toBe(1200);
  });

  it('seedPoseCleared clears only the seed (the measurement stays)', () => {
    let state = reducer(initialState(), fleetUpdateReceived(update(5, 5, 0)));
    state = reducer(state, seedPoseSet({ robotId: ROBOT, pose: { x: 9, y: 9, theta: 0 } }));
    state = reducer(state, seedPoseCleared({ robotId: ROBOT }));
    const r = robot(state, ROBOT)!;
    expect(r.seedPose).toBeNull();
    expect(poseSource(r)).toBe('live');
    expect(displayPose(r)).toEqual({ x: 5, y: 5, theta: 0 });
  });

  it('an unlocalized frame (localized: false) does not become livePose and the seed stays visible', () => {
    let state = reducer(initialState(), seedPoseSet({ robotId: ROBOT, pose: { x: 3, y: 4, theta: 0.5 } }));
    // Unlocalized robots report the origin; accepting it would let (0,0) beat the seed.
    state = reducer(state, fleetUpdateReceived(update(0, 0, 0, 1000, false)));
    const r = robot(state, ROBOT)!;
    expect(r.livePose).toBeNull();
    expect(poseSource(r)).toBe('seed');
    expect(displayPose(r)).toEqual({ x: 3, y: 4, theta: 0.5 });
    // That the server knows the robot is still recorded (roster and status stay live).
    expect(r.lastFrameMs).toBe(1000);
    expect(r.status).toBe('Ready');
  });

  it('once localized, the measurement beats the seed from that moment', () => {
    let state = reducer(initialState(), seedPoseSet({ robotId: ROBOT, pose: { x: 3, y: 4, theta: 0 } }));
    state = reducer(state, fleetUpdateReceived(update(0, 0, 0, 1000, false)));
    state = reducer(state, fleetUpdateReceived(update(7, 8, 0.2, 1200, true)));
    const r = robot(state, ROBOT)!;
    expect(poseSource(r)).toBe('live');
    expect(displayPose(r)).toEqual({ x: 7, y: 8, theta: 0.2 });
    expect(r.seedPose).toEqual({ x: 3, y: 4, theta: 0 });
  });

  it('an unlocalized robot leaving the frame does not linger as a ghost (lastFrameMs discriminator)', () => {
    // Judged by livePose, this robot would look seed-only and stay forever.
    let state = reducer(initialState(), fleetUpdateReceived(update(0, 0, 0, 1000, false)));
    expect(robot(state, ROBOT)).toBeDefined();
    state = reducer(state, fleetUpdateReceived({ sim_time_ms: 1200, wall_time_ms: 0, robots: [], events: [], missions: [], orders: [], zones: [], chargers: [], alarms: [] }));
    expect(robot(state, ROBOT)).toBeUndefined();
  });

  it('clearing the seed of an unlocalized robot keeps the entity (the server knows it)', () => {
    let state = reducer(initialState(), fleetUpdateReceived(update(0, 0, 0, 1000, false)));
    state = reducer(state, seedPoseSet({ robotId: ROBOT, pose: { x: 2, y: 2, theta: 0 } }));
    state = reducer(state, seedPoseCleared({ robotId: ROBOT }));
    const r = robot(state, ROBOT)!;
    expect(r).toBeDefined();
    expect(r.seedPose).toBeNull();
    expect(poseSource(r)).toBe('unknown');
  });

  it('poseSource is unknown when there is no position at all', () => {
    const state = reducer(initialState(), seedPoseCleared({ robotId: 'ghost' }));
    expect(robot(state, 'ghost')).toBeUndefined();
  });

  it('clearing the seed of a seed-only robot removes the entity (no zombies)', () => {
    let state = reducer(initialState(), seedPoseSet({ robotId: ROBOT, pose: { x: 1, y: 1, theta: 0 } }));
    expect(robot(state, ROBOT)).toBeDefined();
    state = reducer(state, seedPoseCleared({ robotId: ROBOT }));
    expect(robot(state, ROBOT)).toBeUndefined();
  });

  it('ignores a frame without robots without crashing', () => {
    const state = reducer(initialState(), fleetUpdateReceived({ sim_time_ms: 5 } as unknown as FleetUpdate));
    expect(state.simTimeMs).toBe(5);
    expect(robotsSelectors.selectAll({ fleet: state })).toHaveLength(0);
  });

  it('applies connectionStatusChanged', () => {
    const state = reducer(initialState(), connectionStatusChanged('connected'));
    expect(state.connectionStatus).toBe('connected');
  });

  it('a live frame also carries roster status and serial', () => {
    const state = reducer(initialState(), fleetUpdateReceived(update(1, 1, 0)));
    const r = robot(state, ROBOT)!;
    expect(r.status).toBe('Ready');
    expect(r.serialNumber).toBe('AMR-001');
    expect(r.battery).toBe(0.8);
  });

  it('maps an unknown status to null so a value outside the color table cannot crash the screen', () => {
    const frame = update(1, 1, 0);
    const strange = { ...frame, robots: [{ ...frame.robots[0], status: 'Navigating' as never }] };
    const state = reducer(initialState(), fleetUpdateReceived(strange));
    expect(robot(state, ROBOT)!.status).toBeNull();
  });
});

describe('fleet slice — unified timeline', () => {
  function frameWith(events: FleetEvent[], simTimeMs = 1000): FleetUpdate {
    return { ...update(0, 0, 0, simTimeMs), events };
  }

  it('stacks newest events first, reversing the order within one tick', () => {
    const state = reducer(
      initialState(),
      fleetUpdateReceived(
        frameWith([event('MissionStarted', 'Mission'), event('TaskStarted', 'Robot')]),
      ),
    );
    expect(state.timeline.map((e) => e.kind)).toEqual(['TaskStarted', 'MissionStarted']);
  });

  it('stamps a live event with its frame wall clock, so a restarted run orders above the run before', () => {
    const W = Date.UTC(2026, 10, 24, 11, 0, 0);
    // An earlier run five hours in, then the same fleet restarted: sim time is back near zero.
    let state = reducer(
      initialState(),
      fleetUpdateReceived({ ...frameWith([event('Before', 'Robot', 18_000_000)], 18_000_000), wall_time_ms: W }),
    );
    state = reducer(
      state,
      fleetUpdateReceived({ ...frameWith([event('After', 'Robot', 5_000)], 5_000), wall_time_ms: W + 120_000 }),
    );
    expect(state.timeline.map((e) => recordedWallMs(e))).toEqual([W + 120_000, W]);
    // An older row pulled by "show more" joins them; the newest still leads at any offset.
    const older = { ...event('Pulled', 'Robot', 1), wall_ms: W - 60_000 } as FleetEvent;
    const offset = W + 120_000 - 5_000;
    expect(newestFirst([...state.timeline, older], offset).map((e) => e.kind)).toEqual(['After', 'Before', 'Pulled']);
  });

  it('orders a 2x run by arrival, not by its sim clock read as wall time', () => {
    const W0 = Date.UTC(2026, 10, 24, 10, 0, 0);
    // Five wall minutes into a 2x run: sim time is ten minutes.
    const state = reducer(
      initialState(),
      fleetUpdateReceived({ ...frameWith([event('Early', 'Robot', 600_000)], 600_000), wall_time_ms: W0 + 300_000 }),
    );
    const earlierRun = { ...event('EarlierRun', 'Robot', 1), wall_ms: W0 - 600_000 } as FleetEvent;
    // An hour later the offset has drifted an hour behind; the stamped event does not move.
    const driftedOffset = W0 + 3_600_000 - 7_200_000;
    expect(newestFirst([...state.timeline, earlierRun], driftedOffset).map((e) => e.kind)).toEqual([
      'Early',
      'EarlierRun',
    ]);
  });

  it('never exceeds the timeline cap; unbounded growth on a 5 Hz channel is a leak', () => {
    let state = initialState();
    for (let tick = 0; tick < 40; tick += 1) {
      const batch = Array.from({ length: 10 }, (_, i) => event(`E${tick}-${i}`, 'Robot', tick));
      state = reducer(state, fleetUpdateReceived(frameWith(batch, tick)));
    }
    expect(state.timeline).toHaveLength(TIMELINE_LIMIT);
    // The newest events remain.
    expect(state.timeline[0].kind).toBe('E39-9');
  });

  /** `count` events, one per frame, `E<from>` first. */
  function fed(state: FleetState, from: number, count: number): FleetState {
    let next = state;
    for (let n = from; n < from + count; n += 1) next = reducer(next, fleetUpdateReceived(frameWith([event(`E${n}`, 'Robot', n)], n)));
    return next;
  }
  const feed = (state: FleetState) => mergedFeed(state.timeline, state.opsMore.older, null).map((e) => e.kind);

  it('events past the cap stay on the list, so none is missing between it and the pages before', () => {
    const page = { rows: [event('Before', 'Alarm', 1)], nextCursor: 42, first: true };
    const state = fed(reducer(initialState(), opsMorePageLoaded(page)), 100, TIMELINE_LIMIT + 50);
    const kinds = Array.from({ length: TIMELINE_LIMIT + 50 }, (_, i) => `E${100 + i}`).reverse();
    expect(feed(state)).toEqual([...kinds, 'Before']);
    expect(state.opsMore).toMatchObject({ nextCursor: 42, exhausted: false });
  });

  it('an event a page brought before its frame came is still listed once past the cap', () => {
    const page = { rows: [event('E100', 'Robot', 100)], nextCursor: null, first: true };
    const state = fed(reducer(initialState(), opsMorePageLoaded(page)), 100, TIMELINE_LIMIT + 10);
    expect(feed(state).filter((kind) => kind === 'E100')).toHaveLength(1);
  });

  it('the list of a long connection is bounded, and what it lets go of is there to pull again', () => {
    const page = { rows: [event('Before', 'Alarm', 1)], nextCursor: null, first: true };
    const count = TIMELINE_LIMIT + OLDER_LIMIT * 3;
    const state = fed(reducer(initialState(), opsMorePageLoaded(page)), 100, count);
    const kinds = feed(state);
    expect(kinds.length).toBeLessThan(TIMELINE_LIMIT + OLDER_LIMIT * 1.5);
    expect(kinds).toEqual(Array.from({ length: kinds.length }, (_, i) => `E${100 + count - 1 - i}`));
    // No cursor points at where the list now ends, so paging starts over from the newest page.
    expect(state.opsMore).toMatchObject({ nextCursor: null, exhausted: false });
  });

  it('keeps as many as a person pulled, and lets none go while a page is on its way', () => {
    const pulled = Array.from({ length: OLDER_LIMIT * 2 }, (_, i) => event(`P${i}`, 'Alarm', OLDER_LIMIT * 2 - i));
    let state = reducer(initialState(), opsMorePageLoaded({ rows: pulled, nextCursor: 42 }));
    state = fed(state, 10_000, TIMELINE_LIMIT + 10);
    expect(state.opsMore.older).toHaveLength(OLDER_LIMIT * 2 + 10);
    expect(state.opsMore.nextCursor).toBe(42);
    // A page read from the cursor of before would otherwise leave out the rows let go of meanwhile.
    state = fed(reducer(state, opsMoreLoading()), 20_000, OLDER_LIMIT * 2);
    expect(state.opsMore.older).toHaveLength(OLDER_LIMIT * 4 + 10);
    expect(state.opsMore.nextCursor).toBe(42);
  });

  it('tells the rows of a page the feed does not hold yet', () => {
    const [a, b, c] = ['A', 'B', 'C'].map((kind, i) => event(kind, 'Alarm', i));
    expect(notHeld([a, b, c], [a], [b])).toEqual([c]);
    expect(notHeld([a, b], [a], [b])).toEqual([]);
  });

  it('the alarm badge counts only the alarm lane and clears when the alarm chip opens', () => {
    let state = reducer(
      initialState(),
      fleetUpdateReceived(
        frameWith([event('AlarmRaised', 'Alarm'), event('TaskStarted', 'Robot')]),
      ),
    );
    expect(state.unreadAlarms).toBe(1);
    state = reducer(state, feedFilterChanged('alarm'));
    expect(state.unreadAlarms).toBe(0);
  });

  it('the alarm badge does not count AlarmCleared (a raise plus its clear is one unread alarm)', () => {
    const state = reducer(
      initialState(),
      fleetUpdateReceived(
        frameWith([event('AlarmRaised', 'Alarm'), { ...event('AlarmCleared', 'Alarm'), severity: 'Danger' }]),
      ),
    );
    expect(state.unreadAlarms).toBe(1);
    // The clear stays in the timeline as history.
    expect(state.timeline.map((e) => e.kind)).toEqual(['AlarmCleared', 'AlarmRaised']);
  });

  it('the alarm badge does not count a stop let go of nor the resume, which are not alarms', () => {
    const lane = ['EstopEngaged', 'EstopReleased', 'EstopReleased', 'EstopResumed'].map((kind) => event(kind, 'Alarm'));
    const state = reducer(initialState(), fleetUpdateReceived(frameWith(lane)));
    expect(state.unreadAlarms).toBe(1);
    expect(state.timeline).toHaveLength(4);
  });

  it('mark-all-read clears the badge and keeps the timeline', () => {
    let state = reducer(initialState(), fleetUpdateReceived(frameWith([event('AlarmRaised', 'Alarm')])));
    state = reducer(state, alarmsAcknowledged());
    expect(state.unreadAlarms).toBe(0);
    expect(state.timeline).toHaveLength(1);
    state = reducer(state, timelineCleared());
    expect(state.timeline).toHaveLength(0);
  });

  it('clearing the feed takes the pages pulled from the server too, and leaves them to be pulled again', () => {
    let state = reducer(initialState(), opsMorePageLoaded({ rows: [event('A', 'Alarm', 1000)], nextCursor: null, first: true }));
    state = reducer(state, fleetUpdateReceived(frameWith([event('B', 'Alarm', 2000)], 2000)));
    state = reducer(state, timelineCleared());
    expect(mergedFeed(state.timeline, state.opsMore.older, null)).toEqual([]);
    expect(state.opsMore).toMatchObject({ nextCursor: null, exhausted: false });
  });

  it('an event the list brought before its frame came is shown once', () => {
    const e = event('E', 'Alarm', 2000);
    let state = reducer(initialState(), opsMorePageLoaded({ rows: [e, event('Old', 'Alarm', 1000)], nextCursor: null, first: true }));
    state = reducer(state, fleetUpdateReceived(frameWith([e], 2000)));
    expect(mergedFeed(state.timeline, state.opsMore.older, null).map((x) => x.kind)).toEqual(['E', 'Old']);
    // Two of a kind in one tick are two events, listed or live.
    expect(mergedFeed([e, e], [], null)).toHaveLength(2);
    expect(mergedFeed([], [e, e], null)).toHaveLength(2);
    expect(mergedFeed([e], [e, e], null)).toHaveLength(2);
  });

  it('filters by lane, and all also passes System', () => {
    const timeline = [
      event('OrderReceived', 'Order'),
      event('MissionStarted', 'Mission'),
      event('SimulationStarted', 'System'),
    ];
    expect(filterTimeline(timeline, 'all')).toHaveLength(3);
    expect(filterTimeline(timeline, 'order').map((e) => e.kind)).toEqual(['OrderReceived']);
    expect(filterTimeline(timeline, 'alarm')).toHaveLength(0);
  });

  // "Show more" accumulates server pages.
  it('opsMorePageLoaded appends older events newest first and stores cursor and exhaustion', () => {
    let state = reducer(
      initialState(),
      opsMorePageLoaded({
        rows: [event('A', 'Alarm', 3000), event('B', 'Alarm', 1000)],
        nextCursor: 42,
      }),
    );
    expect(state.opsMore.older.map((e) => e.kind)).toEqual(['A', 'B']);
    expect(state.opsMore.nextCursor).toBe(42);
    expect(state.opsMore.exhausted).toBe(false);
    // The next (older) page; the last one marks exhaustion.
    state = reducer(state, opsMorePageLoaded({ rows: [event('C', 'Alarm', 500)], nextCursor: null }));
    expect(state.opsMore.older.map((e) => e.kind)).toEqual(['A', 'B', 'C']);
    expect(state.opsMore.exhausted).toBe(true);
  });

  it('opsMorePageLoaded dedups boundary events that overlap the live timeline', () => {
    // The event already in the timeline (2000) is dropped from the server page.
    let state = reducer(initialState(), fleetUpdateReceived(frameWith([event('Dup', 'Alarm', 2000)], 2000)));
    state = reducer(
      state,
      opsMorePageLoaded({ rows: [event('Dup', 'Alarm', 2000), event('Older', 'Robot', 1000)], nextCursor: null }),
    );
    expect(state.opsMore.older.map((e) => e.kind)).toEqual(['Older']);
  });

  it('the first page read again fills in what came while away, and paging goes on from where it was', () => {
    const held = { rows: [event('A', 'Alarm', 3000), event('B', 'Alarm', 1000)], nextCursor: 42 };
    let state = reducer(initialState(), opsMorePageLoaded(held));
    const again = [event('Away', 'Alarm', 5000), event('A', 'Alarm', 3000)];
    state = reducer(state, opsMorePageLoaded({ rows: again, nextCursor: 77, first: true }));
    expect(state.opsMore.older.map((e) => e.kind)).toEqual(['Away', 'A', 'B']);
    expect(state.opsMore.nextCursor).toBe(42);
  });

  it('a first page that does not reach what is held is paged on from, so no stretch between is missed', () => {
    let state = reducer(initialState(), opsMorePageLoaded({ rows: [event('A', 'Alarm', 1000)], nextCursor: null }));
    state = reducer(state, opsMorePageLoaded({ rows: [event('Away', 'Alarm', 5000)], nextCursor: 77, first: true }));
    expect(state.opsMore.older.map((e) => e.kind)).toEqual(['Away', 'A']);
    expect(state.opsMore).toMatchObject({ nextCursor: 77, exhausted: false });
  });

  it('the first page sets the paging though the live events overlap it', () => {
    let state = reducer(initialState(), fleetUpdateReceived(frameWith([event('Now', 'Alarm', 5000)], 5000)));
    state = reducer(state, opsMorePageLoaded({ rows: [event('Now', 'Alarm', 5000), event('A', 'Alarm', 1000)], nextCursor: null, first: true }));
    expect(state.opsMore).toMatchObject({ nextCursor: null, exhausted: true });
  });

  it('opsMoreReset clears the accumulated pages', () => {
    let state = reducer(initialState(), opsMorePageLoaded({ rows: [event('A', 'Alarm', 1)], nextCursor: 5 }));
    state = reducer(state, opsMoreReset());
    expect(state.opsMore.older).toEqual([]);
    expect(state.opsMore.nextCursor).toBeNull();
  });

  it('a page that failed keeps its reason until the next try, and leaves the list open for one', () => {
    let state = reducer(initialState(), opsMoreLoading());
    state = reducer(state, opsMoreFailed('the history is off'));
    expect(state.opsMore).toMatchObject({ loading: false, exhausted: false, error: 'the history is off' });
    expect(reducer(state, opsMoreLoading()).opsMore.error).toBeNull();
  });

});

describe('fleet slice — pruning robots missing from the frame', () => {
  function frameWithRobot(id: string, serial: string): FleetUpdate {
    const base = update(1, 1, 0);
    return { ...base, robots: [{ ...base.robots[0], robot_id: id, serial_number: serial }] };
  }

  it('removes robots that disappeared; a Fleet restart issues new ids', () => {
    let state = reducer(initialState(), fleetUpdateReceived(frameWithRobot('old-1', 'A')));
    expect(robotsSelectors.selectAll({ fleet: state })).toHaveLength(1);
    // Restart: the same robot arrives with a new id; keeping the old entry would count two robots.
    state = reducer(state, fleetUpdateReceived(frameWithRobot('new-1', 'A')));
    const ids = robotsSelectors.selectAll({ fleet: state }).map((r) => r.robotId);
    expect(ids).toEqual(['new-1']);
  });

  // Seed-only robots are client-owned; being absent from frames is normal for them.
  it('keeps a robot that only has a manual seed even though frames lack it', () => {
    let state = reducer(initialState(), seedPoseSet({ robotId: 'seed-only', pose: { x: 5, y: 3, theta: 0 } }));
    state = reducer(state, fleetUpdateReceived(frameWithRobot('live-1', 'A')));
    const ids = robotsSelectors.selectAll({ fleet: state }).map((r) => r.robotId).sort();
    expect(ids).toEqual(['live-1', 'seed-only']);
  });

  // Selection is dropped when a robot actually disappears, not when a frame lacks it.
  it('keeps a selected seed-only robot selected on the next tick', () => {
    let state = reducer(initialState(), seedPoseSet({ robotId: 'seed-only', pose: { x: 5, y: 3, theta: 0 } }));
    state = reducer(state, robotSelected('seed-only'));
    state = reducer(state, fleetUpdateReceived(frameWithRobot('live-1', 'A')));
    expect(state.selectedRobotId).toBe('seed-only');
  });

  it('drops the selection when the selected robot actually disappears', () => {
    let state = reducer(initialState(), fleetUpdateReceived(frameWithRobot('old-1', 'A')));
    state = reducer(state, robotSelected('old-1'));
    state = reducer(state, fleetUpdateReceived(frameWithRobot('new-1', 'A')));
    expect(state.selectedRobotId).toBeNull();
  });
});

describe('fleet slice — secondary filter (stat cells)', () => {
  it('pressing the same value again clears it', () => {
    let state = reducer(initialState(), statusFilterToggled('Fault'));
    expect(state.statusFilter).toBe('Fault');
    state = reducer(state, statusFilterToggled('Fault'));
    expect(state.statusFilter).toBeNull();
  });

  // Each chip has its own vocabulary (robots = status, alarms = severity), so switching chips clears it.
  it('switching chips clears the secondary filter', () => {
    let state = reducer(initialState(), statusFilterToggled('Fault'));
    state = reducer(state, feedFilterChanged('alarm'));
    expect(state.statusFilter).toBeNull();
  });

  it('filterRoster keeps only the chosen status', () => {
    const state = reducer(initialState(), fleetUpdateReceived(update(1, 1, 0)));
    const robots = robotsSelectors.selectAll({ fleet: state });
    expect(filterRoster(robots, null)).toHaveLength(1);
    expect(filterRoster(robots, 'Ready')).toHaveLength(1);
    expect(filterRoster(robots, 'Fault')).toHaveLength(0);
  });

  it('narrows the alarm lane by severity', () => {
    const alarms: FleetEvent[] = [
      { ...event('AlarmRaised', 'Alarm'), severity: 'Critical' },
      { ...event('AlarmRaised', 'Alarm'), severity: 'Warning' },
      { ...event('AlarmRaised', 'Alarm'), severity: null },
    ];
    expect(filterTimeline(alarms, 'alarm', 'critical')).toHaveLength(1);
    expect(filterTimeline(alarms, 'alarm', 'warning')).toHaveLength(1);
    // Alarms without a severity fold into info; matching no filter would make them look gone.
    expect(filterTimeline(alarms, 'alarm', 'info')).toHaveLength(1);
  });

  // The severity chips count raised alarms only, so the list a chip opens leaves clears out too.
  it.each([
    [null, 'info'],
    ['Danger', 'critical'],
  ] as const)('keeps AlarmCleared of grade %s in the alarm lane but out of every severity narrowing', (severity, chip) => {
    const lane: FleetEvent[] = [
      { ...event('AlarmRaised', 'Alarm'), severity },
      { ...event('AlarmCleared', 'Alarm'), severity },
    ];
    expect(filterTimeline(lane, 'alarm')).toHaveLength(2);
    expect(filterTimeline(lane, 'alarm', chip).map((e) => e.kind)).toEqual(['AlarmRaised']);
  });

  it('tells the end of an alarm as information, whatever grade the alarm stood at', () => {
    for (const severity of ['Critical', 'Danger', 'Warning', null]) {
      expect(severityOf({ ...event('AlarmCleared', 'Alarm'), severity })).toBe('info');
    }
    expect(severityOf({ ...event('AlarmRaised', 'Alarm'), severity: 'Danger' })).toBe('critical');
  });
});

describe('fleet slice — planned route, trail, zones, chargers', () => {
  function updateWith(
    x: number,
    y: number,
    extra: Partial<FleetUpdate> = {},
    route: string[] = [],
    localized = true,
  ): FleetUpdate {
    const base = update(x, y, 0, 1000, localized);
    base.robots[0].route = route;
    return { ...base, ...extra };
  }

  it('replaces route with the server value every frame', () => {
    let state = reducer(initialState(), fleetUpdateReceived(updateWith(1, 1, {}, ['N-A', 'N-B'])));
    expect(robot(state, ROBOT)!.route).toEqual(['N-A', 'N-B']);
    state = reducer(state, fleetUpdateReceived(updateWith(2, 1, {}, [])));
    expect(robot(state, ROBOT)!.route).toEqual([]);
  });

  it('accumulates measured positions in the trail without joining jitter while standing', () => {
    let state = reducer(initialState(), fleetUpdateReceived(updateWith(0, 0, {})));
    state = reducer(state, fleetUpdateReceived(updateWith(1, 0, {})));
    // A 0.05 m move is below the minimum step (0.15 m), so no point is added.
    state = reducer(state, fleetUpdateReceived(updateWith(1.05, 0, {})));
    state = reducer(state, fleetUpdateReceived(updateWith(2, 0, {})));
    expect(robot(state, ROBOT)!.trail).toEqual([[0, 0], [1, 0], [2, 0]]);
  });

  it('an unlocalized frame does not extend the trail (placeholder coordinates)', () => {
    let state = reducer(initialState(), fleetUpdateReceived(updateWith(3, 3, {})));
    state = reducer(state, fleetUpdateReceived(updateWith(0, 0, {}, [], false)));
    expect(robot(state, ROBOT)!.trail).toEqual([[3, 3]]);
  });

  it('drops the oldest trail points beyond the cap', () => {
    let state = initialState();
    for (let i = 0; i <= TRAIL_LIMIT + 10; i += 1) {
      state = reducer(state, fleetUpdateReceived(updateWith(i, 0, {})));
    }
    const trail = robot(state, ROBOT)!.trail;
    expect(trail.length).toBe(TRAIL_LIMIT);
    expect(trail[trail.length - 1]).toEqual([TRAIL_LIMIT + 10, 0]);
  });

  it('replaces zones and chargers wholesale every frame, since they are state', () => {
    const zones = [{ zone_id: 'Z-1', occupants: [ROBOT], reserved: [] }];
    const chargers = [{ charger_id: 'EQ-CH1', status: 'Charging', robot_id: ROBOT }];
    let state = reducer(initialState(), fleetUpdateReceived(updateWith(1, 1, { zones, chargers })));
    expect(state.zones).toEqual(zones);
    expect(state.chargers).toEqual(chargers);
    state = reducer(state, fleetUpdateReceived(updateWith(2, 2, { zones: [], chargers: [] })));
    expect(state.zones).toEqual([]);
    expect(state.chargers).toEqual([]);
  });
});

describe('fleet slice — standing active alarms (ADR-054)', () => {
  const alarm = (source: string, grade: string, code: string) => ({
    code,
    grade,
    message: `${code} on ${source}`,
    raised_at_ms: 1000,
    recovery: 'Manual',
    origin: 'Robot',
    source,
    params: {},
  });

  it('replaces FleetUpdate.alarms wholesale every frame, since they are state', () => {
    const base = update(1, 1, 0);
    let state = reducer(
      initialState(),
      fleetUpdateReceived({ ...base, alarms: [alarm(ROBOT, 'Emergency', 'estop_activated')] }),
    );
    expect(selectActiveAlarms({ fleet: state })).toHaveLength(1);
    expect(selectActiveAlarms({ fleet: state })[0].grade).toBe('Emergency');
    // A resolved alarm leaves with the next frame; there is no acknowledgement.
    state = reducer(state, fleetUpdateReceived({ ...base, alarms: [] }));
    expect(selectActiveAlarms({ fleet: state })).toEqual([]);
  });

  it('alarmGradeRank ranks Critical above Emergency', () => {
    expect(alarmGradeRank('Critical')).toBeGreaterThan(alarmGradeRank('Emergency'));
    expect(alarmGradeRank('Emergency')).toBeGreaterThan(alarmGradeRank('Warning'));
    expect(alarmGradeRank('None')).toBe(0);
    expect(alarmGradeRank(undefined)).toBe(0);
  });
});

describe('fleet slice — Live Rewind (player, ADR-042)', () => {
  // Track = 0 s to 20 s, large enough to show the rule values (enter at -6 s, snap within 1 s), all of
  // it recorded by one run. The wall clock here counts from 0 like the sim clock, to keep the numbers short.
  const whole = [{ runId: 1, fromMs: 0, toMs: 20_000 }];
  function loadedState(times: number[] = [0, 5_000, 10_000, 20_000]): FleetState {
    const frames = times.map((t) => ({ t, wall: t, update: update(0, 0, 0, t) }));
    let state = reducer(initialState(), rewindLoadStarted());
    state = reducer(state, rewindEntered({ fromMs: 0, toMs: 20_000, spans: whole }));
    return reducer(state, rewindWindowLoaded({ frames, events: [], truncated: false }));
  }

  it('entry stands on the manifest timeline (right end minus 6 s, paused) and the window only fills the buffer', () => {
    // Entry needs no frames; the shape of the recording is enough (ADR-042).
    let state = reducer(initialState(), rewindLoadStarted());
    state = reducer(state, rewindEntered({ fromMs: 0, toMs: 20_000, spans: whole }));
    expect(state.rewind.mode).toBe('paused');
    expect(state.rewind.windowStartMs).toBe(0);
    expect(state.rewind.windowEndMs).toBe(20_000);
    expect(state.rewind.playheadMs).toBe(14_000);
    expect(state.rewind.loading).toBe(true);

    // Entry by clicking the track stands at that time.
    let clicked = reducer(initialState(), rewindEntered({ fromMs: 0, toMs: 20_000, spans: whole, atMs: 3_000 }));
    expect(clicked.rewind.playheadMs).toBe(3_000);
    clicked = reducer(clicked, rewindWindowLoaded({ frames: [], events: [], truncated: false }));
    // An empty window is not an error; nothing was recorded in that range.
    expect(clicked.rewind.mode).toBe('paused');
    expect(clicked.rewind.error).toBeNull();
    expect(clicked.rewind.loading).toBe(false);

    // Loading a window leaves the playhead alone; a buffer swap while scrubbing must not drag it.
    const loaded = loadedState();
    expect(loaded.rewind.playheadMs).toBe(14_000);
    expect(loaded.rewind.frames).toHaveLength(4);
  });

  it('is rewinding from entry to return, with or without a frame to show', () => {
    expect(isRewinding({ fleet: initialState() })).toBe(false);
    // The manifest is on its way: the screen is still live.
    let state = reducer(initialState(), rewindLoadStarted());
    expect(isRewinding({ fleet: state })).toBe(false);
    state = reducer(state, rewindEntered({ fromMs: 0, toMs: 20_000, spans: whole }));
    expect(rewindFrame({ fleet: state })).toBeNull();
    expect(isRewinding({ fleet: state })).toBe(true);
    state = reducer(state, rewindWindowLoaded({ frames: [], events: [], truncated: false }));
    expect(rewindFrame({ fleet: state })).toBeNull();
    expect(isRewinding({ fleet: state })).toBe(true);
    expect(isRewinding({ fleet: reducer(state, rewindExited()) })).toBe(false);
  });

  it('a robot leaving the live fleet does not close the past one being looked at, until the return to live', () => {
    let state = reducer(loadedState(), fleetUpdateReceived(update(0, 0, 0, 21_000)));
    state = reducer(state, robotSelected(ROBOT));
    state = reducer(state, fleetUpdateReceived({ ...update(0, 0, 0, 22_000), robots: [] }));
    expect(state.selectedRobotId).toBe(ROBOT);
    expect(reducer(state, rewindExited()).selectedRobotId).toBeNull();
    // One that is still there stays selected over the return.
    const there = reducer(state, fleetUpdateReceived(update(0, 0, 0, 23_000)));
    expect(reducer(there, rewindExited()).selectedRobotId).toBe(ROBOT);
  });

  it('alarms raised now stay unread while the alarm lane shows the past', () => {
    const raised = { ...update(0, 0, 0, 21_000), events: [event('AlarmRaised', 'Alarm', 21_000)] };
    let state = reducer(loadedState(), fleetUpdateReceived(raised));
    state = reducer(state, feedFilterChanged('alarm'));
    expect(state.unreadAlarms).toBe(1);
    state = reducer(reducer(state, rewindExited()), feedFilterChanged('alarm'));
    expect(state.unreadAlarms).toBe(0);
  });

  it('clamps scrubbing into the window and snaps to live within 1 s of the right end', () => {
    let state = loadedState();
    state = reducer(state, rewindScrubbed(7_000));
    expect(state.rewind.playheadMs).toBe(7_000);
    state = reducer(state, rewindScrubbed(-50));
    expect(state.rewind.playheadMs).toBe(0);
    state = reducer(state, rewindScrubbed(19_500)); // within 1 s of the right end
    expect(state.rewind.mode).toBe('live');
    expect(state.rewind.frames).toHaveLength(0);
  });

  it('advances playback by speed and returns to live on reaching the right end', () => {
    let state = loadedState();
    state = reducer(state, rewindScrubbed(5_000));
    state = reducer(state, rewindModeSet('playing'));
    state = reducer(state, rewindSpeedSet(2));
    state = reducer(state, rewindAdvanced(500)); // +1000ms
    expect(state.rewind.playheadMs).toBe(6_000);
    expect(state.rewind.mode).toBe('playing');
    state = reducer(state, rewindAdvanced(60_000)); // past the right end
    expect(state.rewind.mode).toBe('live');
  });

  it('keeps the playhead on what was recorded: a gap moves to the next stretch, play pauses at a stretch end', () => {
    // Run 1 recorded 0 – 8 s, the fleet was down 8 – 12 s, run 2 recorded 12 – 20 s.
    const split = [
      { runId: 1, fromMs: 0, toMs: 8_000 },
      { runId: 2, fromMs: 12_000, toMs: 20_000 },
    ];
    let state = reducer(initialState(), rewindEntered({ fromMs: 0, toMs: 20_000, spans: split, atMs: 10_000 }));
    expect(state.rewind.playheadMs).toBe(12_000);
    state = reducer(state, rewindScrubbed(9_000));
    expect(state.rewind.playheadMs).toBe(12_000);

    state = reducer(state, rewindScrubbed(7_000));
    state = reducer(state, rewindModeSet('playing'));
    state = reducer(state, rewindSpeedSet(2));
    state = reducer(state, rewindAdvanced(1_000)); // +2 s would run past the end of run 1
    expect(state.rewind.playheadMs).toBe(8_000);
    expect(state.rewind.mode).toBe('paused');
    expect(state.rewind.atSpanEnd).toBe(true);

    // Playing again starts the next stretch.
    state = reducer(state, rewindModeSet('playing'));
    expect(state.rewind.playheadMs).toBe(12_000);
    expect(state.rewind.atSpanEnd).toBe(false);
    expect(state.rewind.mode).toBe('playing');
  });

  it('pauses at the end of the last stretch when nothing records after it, and plays on into live from there', () => {
    // The fleet stopped recording at 8 s; the track runs on to now, 20 s.
    const ended = [{ runId: 1, fromMs: 0, toMs: 8_000 }];
    let state = reducer(initialState(), rewindEntered({ fromMs: 0, toMs: 20_000, spans: ended, atMs: 7_000 }));
    state = reducer(state, rewindModeSet('playing'));
    state = reducer(state, rewindAdvanced(1_000));
    expect(state.rewind.playheadMs).toBe(8_000);
    expect(state.rewind.mode).toBe('paused');
    expect(state.rewind.atSpanEnd).toBe(true);
    state = reducer(state, rewindModeSet('playing'));
    expect(state.rewind.mode).toBe('live');
  });

  it('plays the run still recording on past where the manifest saw it end', () => {
    // The manifest saw run 1 reach 18 s; it went on recording while the track was read.
    const recording = [{ runId: 1, fromMs: 0, toMs: 18_000 }];
    let state = reducer(
      initialState(),
      rewindEntered({ fromMs: 0, toMs: 20_000, spans: recording, liveRunId: 1, atMs: 17_000 }),
    );
    state = reducer(state, rewindModeSet('playing'));
    state = reducer(state, rewindSpeedSet(1));
    state = reducer(state, rewindAdvanced(1_500));
    expect(state.rewind.playheadMs).toBe(18_500);
    expect(state.rewind.mode).toBe('playing');
  });

  it('drops a window that lands after returning to live, or one read from another run than the playhead is in', () => {
    const frames = [{ t: 1_000, wall: 1_000, update: update(0, 0, 0, 1_000) }];
    let state = loadedState();
    state = reducer(state, rewindExited());
    state = reducer(state, rewindWindowLoaded({ frames, events: [], truncated: false }));
    expect(state.rewind.frames).toHaveLength(0);

    const split = [
      { runId: 1, fromMs: 0, toMs: 8_000 },
      { runId: 2, fromMs: 12_000, toMs: 20_000 },
    ];
    state = reducer(initialState(), rewindEntered({ fromMs: 0, toMs: 20_000, spans: split, atMs: 2_000 }));
    state = reducer(state, rewindWindowLoaded({ frames, events: [], truncated: false, runId: 1 }));
    expect(state.rewind.frames).toHaveLength(1);
    // Scrubbed into run 2 while run 1's window was on its way.
    state = reducer(state, rewindScrubbed(15_000));
    state = reducer(state, rewindWindowLoaded({ frames, events: [], truncated: false, runId: 1 }));
    expect(state.rewind.frames).toHaveLength(0);
  });

  it('displays the replayed frame during rewind and restores live on exit', () => {
    let state = loadedState();
    state = reducer(state, rewindScrubbed(7_000));
    expect(rewindFrame({ fleet: state })?.t).toBe(5_000);
    // Live frames keep arriving without disturbing the replayed frame.
    state = reducer(state, fleetUpdateReceived(update(9, 9, 0, 999_000)));
    expect(rewindFrame({ fleet: state })?.t).toBe(5_000);
    state = reducer(state, rewindExited());
    expect(state.rewind.mode).toBe('live');
    expect(rewindFrame({ fleet: state })).toBeNull();
    expect(state.rewind.frames).toHaveLength(0);
  });

  it('keeps the event marker toggle after returning to live', () => {
    let state = loadedState();
    expect(state.rewind.showEventMarks).toBe(true);
    state = reducer(state, rewindEventMarksToggled());
    expect(state.rewind.showEventMarks).toBe(false);
    state = reducer(state, rewindExited());
    expect(state.rewind.showEventMarks).toBe(false);
  });
});

describe('orders', () => {
  function order(state: string): OrderLive {
    return {
      order_id: '11111111-1111-4111-8111-111111111111',
      external_id: 'OSIM-000001',
      source: 'OrderSimulator',
      state,
      origin: 'N-WH-N',
      destination: 'N-SHIP',
      payload_type: 'pallet',
      priority: 1,
      priority_by: 'order',
      mission_ids: [],
    };
  }

  it('replaces frame orders wholesale every tick (state, not events)', () => {
    let state = reducer(undefined, connectionStatusChanged('connected'));
    state = reducer(state, fleetUpdateReceived({ ...update(1, 0, 0), orders: [order('Received')] }));
    expect(state.orders).toHaveLength(1);
    state = reducer(state, fleetUpdateReceived({ ...update(2, 0, 0), orders: [] }));
    expect(state.orders).toHaveLength(0);
  });

  it('counts only open orders; finished ones stay on screen briefly but leave the count', () => {
    const open = [order('Received'), order('Processing')];
    const closed = [order('Completed'), order('PartiallyCompleted'), order('Failed')];
    expect([...open, ...closed].filter(orderIsOpen)).toHaveLength(2);
  });

  // ADR-034 added two states. `orderIsOpen` is an allow-list, so new states count as finished;
  // a deny-list would silently count them as open and show orders that never end.
  it('rejected and cancelled are finished', () => {
    expect([order('Rejected'), order('Cancelled')].filter(orderIsOpen)).toHaveLength(0);
  });

  it('an order waits for a robot until each of its missions has one, Processing or not', () => {
    const taken = { ...order('Processing'), mission_ids: ['m-1'] };
    const waiting = { ...order('Processing'), mission_ids: ['m-1', 'm-2'] };
    const pending = new Set(['m-2']);
    expect(orderWaitsForRobot(taken, pending)).toBe(false);
    expect(orderWaitsForRobot(waiting, pending)).toBe(true);
    // Received has no mission yet, so no robot either.
    expect(orderWaitsForRobot(order('Received'), pending)).toBe(true);
  });
});

describe('fleet slice — floor switch', () => {
  function floorAWithState(): FleetState {
    let state = reducer(initialState(), liveViewChanged('floor-a'));
    state = reducer(state, fleetReached('ws://floor-a/ws'));
    state = reducer(state, connectionStatusChanged('connected'));
    state = reducer(state, fleetUpdateReceived({ ...update(1, 2, 0), events: [event('AlarmRaised', 'Alarm')] }));
    state = reducer(state, robotSelected(ROBOT));
    state = reducer(state, feedFilterChanged('robot'));
    state = reducer(state, statusFilterToggled('Ready'));
    state = reducer(state, opsMorePageLoaded({ rows: [event('X', 'Order', 10)], nextCursor: 5 }));
    state = reducer(state, rewindEventMarksToggled());
    state = reducer(state, rewindEntered({ fromMs: 0, toMs: 60_000, spans: [{ runId: 1, fromMs: 0, toMs: 60_000 }] }));
    return state;
  }

  it('the first floor of a session does not wait for a frame', () => {
    const state = reducer(initialState(), liveViewChanged('floor-a'));
    expect(state.shownLiveId).toBe('floor-a');
    expect(state.awaitingFirstFrame).toBe(false);
  });

  it('drops everything the previous floor sent and keeps the view choices', () => {
    const before = floorAWithState();
    const state = reducer(before, liveViewChanged('floor-b'));

    expect(robotsSelectors.selectAll({ fleet: state })).toEqual([]);
    expect(state.timeline).toEqual([]);
    expect(state.unreadAlarms).toBe(0);
    expect(state.alarms).toEqual([]);
    expect(state.missions).toEqual([]);
    expect(state.orders).toEqual([]);
    expect(state.simTimeMs).toBeNull();
    expect(state.fleetWsUrl).toBeNull();
    expect(state.selectedRobotId).toBeNull();
    expect(state.opsMore.older).toEqual([]);
    expect(state.opsMore.nextCursor).toBeNull();
    expect(state.rewind.mode).toBe('live');
    expect(state.rewind.windowEndMs).toBe(0);

    expect(state.feedFilter).toBe('robot');
    expect(state.statusFilter).toBe('Ready');
    expect(state.rewind.showEventMarks).toBe(before.rewind.showEventMarks);
    expect(state.connectionStatus).toBe('connected');

    expect(state.shownLiveId).toBe('floor-b');
    expect(state.awaitingFirstFrame).toBe(true);
  });

  it('the first frame of the new fleet ends the wait', () => {
    let state = reducer(floorAWithState(), liveViewChanged('floor-b'));
    state = reducer(state, fleetUpdateReceived(update(5, 5, 0)));
    expect(state.awaitingFirstFrame).toBe(false);
  });

  it('picking the same floor again keeps its state', () => {
    const before = floorAWithState();
    const state = reducer(before, liveViewChanged('floor-a'));
    expect(state).toBe(before);
  });

  it('the same floor answered from a new fleet address drops what the old fleet sent and waits', () => {
    const before = floorAWithState();
    const state = reducer(before, liveViewChanged('floor-a', true));
    expect(robotsSelectors.selectAll({ fleet: state })).toEqual([]);
    expect(state.timeline).toEqual([]);
    expect(state.feedFilter).toBe('robot');
    expect(state.rewind.showEventMarks).toBe(before.rewind.showEventMarks);
    expect(state.shownLiveId).toBe('floor-a');
    expect(state.awaitingFirstFrame).toBe(true);
  });

  // The next person on a shared console must not see the last session's floor, even when they
  // open the same floor (which would otherwise keep the state, as above).
  it('signing out drops the whole fleet state', () => {
    let state = reducer(floorAWithState(), seedPoseSet({ robotId: ROBOT, pose: { x: 3, y: 4, theta: 0 } }));
    state = reducer(state, loggedOut());

    expect(state).toEqual(initialState());
    expect(reducer(state, liveViewChanged('floor-a')).awaitingFirstFrame).toBe(false);
  });
});

// A 5 Hz frame lists every robot; values a frame did not change must keep their identity, so the
// screen's memos and rows skip them.
describe('fleet slice — unchanged values keep their identity', () => {
  const selfCheck = {
    occasion: 'Boot',
    finished: true,
    steps: [{ item: 'FirstPose', state: 'Passed', code: null, waiting_for: [], elapsed_ms: null, limit_ms: null }],
  };
  function frame(x: number, simTimeMs: number, battery = 0.8, route = ['N-A', 'N-B'], signalDbm = -62): FleetUpdate {
    const base = update(x, 0, 0, simTimeMs);
    const one = {
      ...base.robots[0],
      battery,
      route: [...route],
      self_check: structuredClone(selfCheck),
      link: { medium: 'wifi', signal_dbm: signalDbm, quality_db: 28, band: 'ch36', retries: 3, failures: null },
    };
    const two = { ...base.robots[0], robot_id: 'robot-2', serial_number: 'AMR-002', x: 9, route: ['N-C'] };
    return {
      ...base,
      robots: [one, two],
      missions: [{ mission_id: 'm1', state: 'Running' } as never],
      orders: [{ order_id: 'o1', state: 'Processing' } as never],
      zones: [{ zone_id: 'z1', occupants: ['robot-2'], reserved: [] } as never],
      chargers: [{ charger_id: 'c1', status: 'Available' } as never],
      alarms: [{ code: 'A1', grade: 'Warning', source: 'robot-2', params: { n: 1 } } as never],
    };
  }

  it('a robot the frame did not change keeps its object, and the entity table its ids', () => {
    const first = reducer(initialState(), fleetUpdateReceived(frame(1, 1000)));
    const next = reducer(first, fleetUpdateReceived(frame(1, 1200)));
    expect(robot(next, ROBOT)).toBe(robot(first, ROBOT));
    expect(robot(next, 'robot-2')).toBe(robot(first, 'robot-2'));
    expect(next.robots.ids).toBe(first.robots.ids);
    expect(next.robots.entities).toBe(first.robots.entities);
  });

  it('a changed robot gets a new object while its unchanged route, self-check and trail keep theirs', () => {
    const first = reducer(initialState(), fleetUpdateReceived(frame(1, 1000)));
    const next = reducer(first, fleetUpdateReceived(frame(1.05, 1200, 0.79)));
    const before = robot(first, ROBOT)!;
    const after = robot(next, ROBOT)!;
    expect(after).not.toBe(before);
    expect(after.battery).toBe(0.79);
    expect(after.livePose).toEqual({ x: 1.05, y: 0, theta: 0 });
    expect(after.route).toBe(before.route);
    expect(after.selfCheck).toBe(before.selfCheck);
    // Below the trail's minimum step, so the trail is the same array.
    expect(after.trail).toBe(before.trail);
    expect(robot(next, 'robot-2')).toBe(robot(first, 'robot-2'));
  });

  it('keeps an unchanged link as it was and takes a changed one; a robot that reports none has null', () => {
    const first = reducer(initialState(), fleetUpdateReceived(frame(1, 1000)));
    expect(robot(first, ROBOT)!.link).toMatchObject({ medium: 'wifi', signal_dbm: -62, failures: null });
    expect(robot(first, 'robot-2')!.link).toBeNull();
    const moved = reducer(first, fleetUpdateReceived(frame(1.05, 1200)));
    expect(robot(moved, ROBOT)!.link).toBe(robot(first, ROBOT)!.link);
    const weaker = reducer(moved, fleetUpdateReceived(frame(1.05, 1400, 0.8, ['N-A', 'N-B'], -78)));
    expect(robot(weaker, ROBOT)).not.toBe(robot(moved, ROBOT));
    expect(robot(weaker, ROBOT)!.link?.signal_dbm).toBe(-78);
  });

  it('keeps an unchanged redirect as it was, drops it when the frame clears it, and leaves an older frame unknown', () => {
    const sent = (simTimeMs: number, redirect: unknown): FleetUpdate => {
      const base = frame(1, simTimeMs);
      return { ...base, robots: [{ ...base.robots[0], redirect } as never, base.robots[1]] };
    };
    const first = reducer(initialState(), fleetUpdateReceived(sent(1000, { place: 'P-4', by: 'u-1' })));
    expect(robot(first, ROBOT)!.redirect).toEqual({ place: 'P-4', by: 'u-1' });
    const again = reducer(first, fleetUpdateReceived(sent(1200, { place: 'P-4', by: 'u-1' })));
    expect(robot(again, ROBOT)).toBe(robot(first, ROBOT));
    const done = reducer(again, fleetUpdateReceived(sent(1400, null)));
    expect(robot(done, ROBOT)!.redirect).toBeNull();
    // A rewind segment recorded before the field: not "none", just not known.
    expect(robot(done, 'robot-2')!.redirect).toBeUndefined();
  });

  it('a changed route replaces the route only', () => {
    const first = reducer(initialState(), fleetUpdateReceived(frame(1, 1000)));
    const next = reducer(first, fleetUpdateReceived(frame(1, 1200, 0.8, ['N-B'])));
    expect(robot(next, ROBOT)!.route).toEqual(['N-B']);
    expect(robot(next, ROBOT)!.selfCheck).toBe(robot(first, ROBOT)!.selfCheck);
  });

  it('lists equal to the previous frame keep their arrays; a changed one is replaced', () => {
    const first = reducer(initialState(), fleetUpdateReceived(frame(1, 1000)));
    const same = reducer(first, fleetUpdateReceived(frame(1, 1200)));
    expect(same.missions).toBe(first.missions);
    expect(same.orders).toBe(first.orders);
    expect(same.zones).toBe(first.zones);
    expect(same.chargers).toBe(first.chargers);
    expect(same.alarms).toBe(first.alarms);

    const changedFrame = frame(1, 1400);
    changedFrame.alarms = [{ code: 'A1', grade: 'Warning', source: 'robot-2', params: { n: 2 } } as never];
    const changed = reducer(same, fleetUpdateReceived(changedFrame));
    expect(changed.alarms).not.toBe(same.alarms);
    expect(changed.alarms[0].params).toEqual({ n: 2 });
    expect(changed.orders).toBe(first.orders);
  });

  it('row keys stay with their event when newer events come in front, and repeats get distinct keys', () => {
    const a = event('MissionStarted', 'Mission', 1000);
    const b = event('MissionCompleted', 'Mission', 2000);
    const before = eventRowKeys([b, a]);
    const after = eventRowKeys([event('OrderReceived', 'Order', 3000), b, a]);
    expect(after.slice(1)).toEqual(before);
    const twice = eventRowKeys([a, { ...a }]);
    expect(new Set(twice).size).toBe(2);
  });

  it('a robot that keeps its object still counts as known to the server', () => {
    const first = reducer(initialState(), fleetUpdateReceived(frame(1, 1000)));
    const next = reducer(first, fleetUpdateReceived(frame(1, 1200)));
    expect(robot(next, ROBOT)!.lastFrameMs).not.toBeNull();
  });
});
