# kinematics/

In-tree builtin implementations of `ForwardKinematics` (ADR-013).

This is a **category=slot** category (ADR-013): the category contains a single
Port trait, so implementation crates live directly under `kinematics/` (step 2
exception, no nested slot folder).

## Trait crate (planned — populated in MS-009)

`core/probe-port-kinematics/` — `ForwardKinematics` trait + common types.

## Existing implementations

The four kinematics models currently live in `core/probe-robot/src/kinematics.rs`
as part of the domain crate. They will be migrated to per-model crates here in
MS-009 (ADR-013 §점진 마이그레이션 매핑):

- `probe-kinematics-diff` — differential drive
- `probe-kinematics-doublesteer` — double-steer with ICC
- `probe-kinematics-singlesteer` — single-steer with eccentric offset
- `probe-kinematics-mecanum` — mecanum (omnidirectional)

Future MS-009 additions: quad-steer (MobED), quadruped, humanoid.

## Naming pattern

`probe-kinematics-{name}` — flat, no nested slot folder.

See ADR-013 for the full directory layout policy.
