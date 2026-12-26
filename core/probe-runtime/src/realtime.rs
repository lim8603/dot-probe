//! Real-time process settings: memory locking, fixed-priority scheduling and
//! CPU pinning for the real-time threads (safety, device I/O, control).
//!
//! The settings switch on only where they can hold. [`prepare`] runs once at
//! start-up, before the robot threads spawn: it checks for a `PREEMPT_RT` kernel,
//! locks memory and probes that the scheduling and pinning are permitted, then
//! installs the resulting [`RealtimePlan`] for the process. Each real-time
//! thread applies it to itself on entry ([`enter_or_stop`]).
//!
//! The same code runs on a development machine or in simulation, where the
//! plan comes out inactive and the threads run as ordinary threads. A field
//! robot sets [`RealtimeMode::Required`], so a missing real-time kernel or a
//! refused setting stops the start instead of running quietly without real
//! time. See ADR-078.

use std::io;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::thread::ShutdownSignal;

/// How the process treats real-time settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RealtimeMode {
    /// Apply the settings on a `PREEMPT_RT` kernel when all of them take hold;
    /// otherwise warn and run as an ordinary process.
    #[default]
    Auto,
    /// Refuse to start unless the kernel is `PREEMPT_RT` and every setting takes
    /// hold. For field robots.
    Required,
    /// Never touch scheduling or memory locking.
    Off,
}

/// The real-time threads, each with its own fixed priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreadClass {
    /// A fieldbus master's cyclic exchange.
    Bus,
    Safety,
    DeviceIo,
    Control,
}

impl std::fmt::Display for ThreadClass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Bus => "bus",
            Self::Safety => "safety",
            Self::DeviceIo => "device I/O",
            Self::Control => "control",
        })
    }
}

/// The `[realtime]` section of a model config.
///
/// Priorities are `SCHED_FIFO` levels (1–99, higher runs first). The defaults
/// sit above the `PREEMPT_RT` interrupt threads (50) and below the kernel's own
/// per-CPU threads (99), with the bus above safety above device I/O above
/// control: a bus cycle is the shortest deadline, and the safety thread's inputs
/// and outputs ride on it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RealtimeConfig {
    pub mode: RealtimeMode,
    pub safety_priority: i32,
    pub device_io_priority: i32,
    pub control_priority: i32,
    pub bus_priority: i32,
    /// CPUs the real-time threads are pinned to. Empty means the real-time
    /// core: the first thread of the first isolated physical core, which is the
    /// lowest CPU in the kernel's isolated list (`isolcpus`). Its SMT sibling
    /// and the later isolated cores stay free for the bus master and algorithm
    /// threads. No pinning when nothing is isolated.
    ///
    /// CPUs named here or in [`bus_cpus`](Self::bus_cpus) must be isolated: on a
    /// CPU the kernel has not isolated, the threads share their time with every
    /// other process. `required` refuses to start; `auto` warns and runs on them.
    /// See ADR-078.
    pub cpus: Vec<usize>,
    /// CPUs a fieldbus master is pinned to. Empty means the bus core: the first
    /// thread of the next isolated physical core after the real-time core. With
    /// no such core, or when the kernel does not say which CPUs are SMT siblings,
    /// the bus shares the real-time CPUs.
    pub bus_cpus: Vec<usize>,
}

impl Default for RealtimeConfig {
    fn default() -> Self {
        Self {
            mode: RealtimeMode::Auto,
            safety_priority: 80,
            device_io_priority: 75,
            control_priority: 70,
            bus_priority: 85,
            cpus: Vec::new(),
            bus_cpus: Vec::new(),
        }
    }
}

/// Why the real-time settings could not be put in force.
#[derive(Debug, thiserror::Error)]
pub enum RealtimeError {
    #[error("invalid [realtime] config: {0}")]
    InvalidConfig(String),
    #[error(
        "realtime mode is `required` but the kernel is not PREEMPT_RT (/sys/kernel/realtime is not 1)"
    )]
    NotRealtimeKernel,
    #[error(
        "realtime mode is `required` but [realtime] names CPUs {cpus:?} the kernel has not isolated (isolated: {isolated:?})"
    )]
    NotIsolated {
        cpus: Vec<usize>,
        isolated: Vec<usize>,
    },
    #[error("locking the process memory failed: {0}")]
    MemoryLock(io::Error),
    #[error("real-time scheduling or CPU pinning was refused: {0}")]
    Scheduling(io::Error),
    #[error("the real-time plan is already installed for this process")]
    AlreadyPrepared,
}

/// The settings this process runs under, decided once by [`prepare`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RealtimePlan {
    active: bool,
    required: bool,
    safety_priority: i32,
    device_io_priority: i32,
    control_priority: i32,
    bus_priority: i32,
    cpus: Vec<usize>,
    bus_cpus: Vec<usize>,
    /// The CPUs a thread that steps down runs on: online, not isolated and not
    /// [`cpus`](Self::cpus). Empty when the online list could not be read.
    housekeeping: Vec<usize>,
}

impl RealtimePlan {
    /// A plan that changes nothing. What every thread sees until [`prepare`]
    /// installs one, and what tests run under.
    #[must_use]
    pub fn inactive() -> Self {
        Self {
            active: false,
            required: false,
            safety_priority: 0,
            device_io_priority: 0,
            control_priority: 0,
            bus_priority: 0,
            cpus: Vec::new(),
            bus_cpus: Vec::new(),
            housekeeping: Vec::new(),
        }
    }

    /// Whether the real-time settings are in force.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// The CPUs the real-time threads are pinned to (empty = not pinned).
    #[must_use]
    pub fn cpus(&self) -> &[usize] {
        &self.cpus
    }

    /// The CPUs a thread of `class` is pinned to (empty = not pinned).
    #[must_use]
    pub fn cpus_for(&self, class: ThreadClass) -> &[usize] {
        match class {
            ThreadClass::Bus => &self.bus_cpus,
            _ => &self.cpus,
        }
    }

    /// The CPUs a thread runs on after [`step_down_or_stop`] (empty = left where it was).
    #[must_use]
    pub fn housekeeping(&self) -> &[usize] {
        &self.housekeeping
    }

    #[must_use]
    pub fn priority(&self, class: ThreadClass) -> i32 {
        match class {
            ThreadClass::Bus => self.bus_priority,
            ThreadClass::Safety => self.safety_priority,
            ThreadClass::DeviceIo => self.device_io_priority,
            ThreadClass::Control => self.control_priority,
        }
    }
}

impl std::fmt::Display for RealtimePlan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if !self.active {
            return f.write_str("off");
        }
        write!(
            f,
            "on (SCHED_FIFO bus={} safety={} device_io={} control={}, cpus={:?}, bus_cpus={:?}, housekeeping={:?})",
            self.bus_priority,
            self.safety_priority,
            self.device_io_priority,
            self.control_priority,
            self.cpus,
            self.bus_cpus,
            self.housekeeping
        )
    }
}

static PLAN: OnceLock<RealtimePlan> = OnceLock::new();

/// Decides the real-time settings for this process, puts the process-wide
/// ones in force (memory locking) and installs the plan the real-time threads
/// apply on entry. Call once at start-up, before [`RobotProcess::spawn`].
///
/// [`RobotProcess::spawn`]: crate::process::RobotProcess::spawn
///
/// # Errors
/// In [`RealtimeMode::Required`], any setting that cannot be put in force.
/// In every mode other than `Off`, an out-of-range priority or CPU, and a
/// second call.
pub fn prepare(config: &RealtimeConfig) -> Result<RealtimePlan, RealtimeError> {
    let plan = plan_with(config, &Os)?;
    PLAN.set(plan.clone())
        .map_err(|_| RealtimeError::AlreadyPrepared)?;
    Ok(plan)
}

/// Applies the installed plan to the calling thread: fixed priority for
/// `class`, CPU pinning and a touched stack. A no-op while the plan is
/// inactive or not installed.
///
/// When the plan is required and the thread cannot take its setting, the
/// failure is logged and `shutdown` is triggered: the process does not run a
/// real-time thread without real time. [`prepare`] probed the same settings,
/// so this is not expected to fail.
pub fn enter_or_stop(class: ThreadClass, shutdown: &ShutdownSignal) {
    let Some(plan) = PLAN.get() else {
        return;
    };
    if !plan.active {
        return;
    }
    prefault_stack();
    if let Err(e) = sys::set_current_thread(plan.priority(class), plan.cpus_for(class)) {
        if plan.required {
            tracing::error!(
                "realtime: the {class} thread could not take its setting ({e}) — stopping"
            );
            shutdown.trigger_for(format!(
                "the {class} thread could not take its real-time setting ({e})"
            ));
        } else {
            tracing::warn!("realtime: the {class} thread runs without its setting ({e})");
        }
    }
}

/// Takes the calling thread off real time: ordinary scheduling, on the
/// housekeeping CPUs. Returns whether the thread is off its real-time priority; a
/// no-op returning `true` while the plan is inactive or not installed.
///
/// A device thread steps down while it recovers its device — connecting,
/// waiting to retry, resetting — and comes back with [`enter_or_stop`] once the
/// device is connected. Recovery allocates, logs and may spin inside a driver
/// for as long as its timeout; on the real-time CPU at a fixed priority that
/// would delay the control thread below it, so a thread that is still on its
/// priority must not recover. When the plan is required, that also stops the
/// process, as [`enter_or_stop`] does. A thread whose CPUs could not be changed is
/// on ordinary scheduling where it is, below every real-time thread, which is
/// enough.
pub fn step_down_or_stop(shutdown: &ShutdownSignal) -> bool {
    let Some(plan) = PLAN.get() else {
        return true;
    };
    if !plan.active {
        return true;
    }
    settle_step_down(
        plan.required,
        sys::set_current_thread_normal(&plan.housekeeping),
        shutdown,
    )
}

/// Why a thread did not fully step down.
#[derive(Debug)]
pub(crate) enum StepDownError {
    /// Its scheduling could not be changed: it still runs at its real-time priority.
    Scheduling(std::io::Error),
    /// Its scheduling changed, its CPUs did not.
    #[cfg_attr(
        not(target_os = "linux"),
        allow(dead_code, reason = "only Linux pins threads to CPUs")
    )]
    Cpus(std::io::Error),
}

/// What a step down's `result` means for the thread, and for the process when the
/// plan is `required`. See [`step_down_or_stop`].
fn settle_step_down(
    required: bool,
    result: Result<(), StepDownError>,
    shutdown: &ShutdownSignal,
) -> bool {
    match result {
        Ok(()) => true,
        Err(StepDownError::Cpus(e)) => {
            tracing::warn!(
                "realtime: a thread stepped down on its real-time CPUs ({e}) — ordinary scheduling there"
            );
            true
        }
        Err(StepDownError::Scheduling(e)) if required => {
            tracing::error!("realtime: a thread could not step down ({e}) — stopping");
            shutdown.trigger_for(format!("a real-time thread could not step down ({e})"));
            false
        }
        Err(StepDownError::Scheduling(e)) => {
            tracing::error!(
                "realtime: a thread could not step down ({e}) — it stays on real time and does not recover its device"
            );
            false
        }
    }
}

/// A reading of the monotonic clock, for waits that target an absolute
/// deadline. Its epoch is arbitrary (boot on Linux), so only differences and
/// comparisons mean anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MonoTime(std::time::Duration);

impl MonoTime {
    #[must_use]
    pub fn now() -> Self {
        Self(sys::monotonic_now())
    }

    /// Time from `earlier` to `self`, zero if `earlier` is later.
    #[must_use]
    pub fn saturating_since(self, earlier: Self) -> std::time::Duration {
        self.0.saturating_sub(earlier.0)
    }

    /// `self` moved back by `d`, stopping at the epoch.
    #[must_use]
    pub fn saturating_sub(self, d: std::time::Duration) -> Self {
        Self(self.0.saturating_sub(d))
    }
}

impl std::ops::Add<std::time::Duration> for MonoTime {
    type Output = Self;

    fn add(self, d: std::time::Duration) -> Self {
        Self(self.0 + d)
    }
}

/// Sleeps until the monotonic clock reaches `deadline`; returns at once if it
/// already has. On Linux the wait is `clock_nanosleep` with `TIMER_ABSTIME`,
/// so a preemption between reading the clock and sleeping cannot push the
/// wake-up later.
pub fn sleep_until(deadline: MonoTime) {
    sys::sleep_until(deadline.0);
}

/// Stack bytes a real-time thread touches on entry, so its first cycles do not
/// take page faults.
const STACK_PREFAULT_BYTES: usize = 256 * 1024;

#[expect(
    clippy::large_stack_arrays,
    reason = "the array exists to touch this many stack pages; on the heap it would prefault nothing"
)]
fn prefault_stack() {
    let mut touched = [0_u8; STACK_PREFAULT_BYTES];
    std::hint::black_box(&mut touched);
}

/// What [`plan_with`] needs from the operating system, so the decision can be
/// tested without one.
trait Platform {
    fn kernel_is_realtime(&self) -> bool;
    fn isolated_cpus(&self) -> Vec<usize>;
    fn online_cpus(&self) -> Vec<usize>;
    /// The CPUs of `cpu`'s physical core, itself included; empty when unknown.
    fn siblings(&self, cpu: usize) -> Vec<usize>;
    fn lock_memory(&self) -> io::Result<()>;
    fn unlock_memory(&self);
    /// Applies `priority` and `cpus` to a throwaway thread and reports whether
    /// both were accepted.
    fn probe_thread(&self, priority: i32, cpus: &[usize]) -> io::Result<()>;
}

struct Os;

impl Platform for Os {
    fn kernel_is_realtime(&self) -> bool {
        std::fs::read_to_string("/sys/kernel/realtime").is_ok_and(|s| s.trim() == "1")
    }

    fn isolated_cpus(&self) -> Vec<usize> {
        std::fs::read_to_string("/sys/devices/system/cpu/isolated")
            .ok()
            .and_then(|s| parse_cpu_list(&s).ok())
            .unwrap_or_default()
    }

    fn online_cpus(&self) -> Vec<usize> {
        std::fs::read_to_string("/sys/devices/system/cpu/online")
            .ok()
            .and_then(|s| parse_cpu_list(&s).ok())
            .unwrap_or_default()
    }

    fn siblings(&self, cpu: usize) -> Vec<usize> {
        std::fs::read_to_string(format!(
            "/sys/devices/system/cpu/cpu{cpu}/topology/thread_siblings_list"
        ))
        .ok()
        .and_then(|s| parse_cpu_list(&s).ok())
        .unwrap_or_default()
    }

    fn lock_memory(&self) -> io::Result<()> {
        sys::lock_memory()
    }

    fn unlock_memory(&self) {
        sys::unlock_memory();
    }

    fn probe_thread(&self, priority: i32, cpus: &[usize]) -> io::Result<()> {
        let cpus = cpus.to_vec();
        std::thread::Builder::new()
            .name("probe-rt-probe".into())
            .spawn(move || sys::set_current_thread(priority, &cpus))?
            .join()
            .map_err(|_| io::Error::other("the probe thread panicked"))?
    }
}

fn plan_with(config: &RealtimeConfig, os: &dyn Platform) -> Result<RealtimePlan, RealtimeError> {
    if config.mode == RealtimeMode::Off {
        return Ok(RealtimePlan::inactive());
    }
    validate(config)?;
    let required = config.mode == RealtimeMode::Required;

    if !os.kernel_is_realtime() {
        if required {
            return Err(RealtimeError::NotRealtimeKernel);
        }
        tracing::warn!("realtime: not a PREEMPT_RT kernel — running without real-time settings");
        return Ok(RealtimePlan::inactive());
    }

    let isolated = os.isolated_cpus();
    let cpus = if config.cpus.is_empty() {
        realtime_core(&isolated)
    } else {
        config.cpus.clone()
    };
    let bus_cpus = if config.bus_cpus.is_empty() {
        bus_core(&isolated, &cpus, os)
    } else {
        config.bus_cpus.clone()
    };

    let mut not_isolated: Vec<usize> = config
        .cpus
        .iter()
        .chain(&config.bus_cpus)
        .copied()
        .filter(|cpu| !isolated.contains(cpu))
        .collect();
    not_isolated.sort_unstable();
    not_isolated.dedup();
    if !not_isolated.is_empty() {
        if required {
            return Err(RealtimeError::NotIsolated {
                cpus: not_isolated,
                isolated,
            });
        }
        tracing::warn!(
            "realtime: [realtime] names CPUs {not_isolated:?} the kernel has not isolated \
             (isolated: {isolated:?}) — their threads share them with every other process"
        );
    }

    if let Err(e) = os.lock_memory() {
        if required {
            return Err(RealtimeError::MemoryLock(e));
        }
        tracing::warn!(
            "realtime: memory locking refused ({e}) — running without real-time settings"
        );
        return Ok(RealtimePlan::inactive());
    }

    let highest = config
        .safety_priority
        .max(config.device_io_priority)
        .max(config.control_priority);
    let probed = os.probe_thread(highest, &cpus).and_then(|()| {
        if bus_cpus == cpus && config.bus_priority <= highest {
            Ok(())
        } else {
            os.probe_thread(config.bus_priority, &bus_cpus)
        }
    });
    if let Err(e) = probed {
        // Nothing is half-applied: either every setting holds or none does.
        os.unlock_memory();
        if required {
            return Err(RealtimeError::Scheduling(e));
        }
        tracing::warn!(
            "realtime: SCHED_FIFO or CPU pinning refused ({e}) — running without real-time settings"
        );
        return Ok(RealtimePlan::inactive());
    }

    Ok(RealtimePlan {
        active: true,
        required,
        safety_priority: config.safety_priority,
        device_io_priority: config.device_io_priority,
        control_priority: config.control_priority,
        bus_priority: config.bus_priority,
        housekeeping: os
            .online_cpus()
            .into_iter()
            .filter(|cpu| !isolated.contains(cpu) && !cpus.contains(cpu) && !bus_cpus.contains(cpu))
            .collect(),
        cpus,
        bus_cpus,
    })
}

/// The CPU a fieldbus master takes: the lowest isolated CPU outside the real-time
/// CPUs' physical cores, so the bus gets a core of its own and the real-time
/// core's sibling stays idle. The real-time CPUs when no other core is isolated,
/// or when the kernel does not say which CPUs are siblings: a guess could put the
/// bus on the real-time core's sibling.
fn bus_core(isolated: &[usize], realtime: &[usize], os: &dyn Platform) -> Vec<usize> {
    let mut taken = Vec::new();
    for &cpu in realtime {
        let siblings = os.siblings(cpu);
        if siblings.is_empty() {
            return realtime.to_vec();
        }
        taken.extend(siblings);
    }
    isolated
        .iter()
        .copied()
        .filter(|cpu| !taken.contains(cpu) && !realtime.contains(cpu))
        .min()
        .map_or_else(|| realtime.to_vec(), |cpu| vec![cpu])
}

/// The CPU the real-time threads share: the lowest isolated CPU.
///
/// Isolated cores ordered by their lowest CPU put the real-time core first, and
/// that core's first thread is the lowest isolated CPU whatever the firmware's
/// sibling numbering (`n, n+8` or `n, n+1`). One CPU rather than the whole
/// core, so its sibling stays idle.
fn realtime_core(isolated: &[usize]) -> Vec<usize> {
    isolated
        .iter()
        .min()
        .map(|&cpu| vec![cpu])
        .unwrap_or_default()
}

/// Largest CPU index a `cpu_set_t` holds.
const MAX_CPUS: usize = 1024;

fn validate(config: &RealtimeConfig) -> Result<(), RealtimeError> {
    for (name, priority) in [
        ("safety_priority", config.safety_priority),
        ("device_io_priority", config.device_io_priority),
        ("control_priority", config.control_priority),
        ("bus_priority", config.bus_priority),
    ] {
        if !(1..=99).contains(&priority) {
            return Err(RealtimeError::InvalidConfig(format!(
                "{name} = {priority} is outside SCHED_FIFO 1..=99"
            )));
        }
    }
    if let Some(cpu) = config
        .cpus
        .iter()
        .chain(&config.bus_cpus)
        .find(|&&c| c >= MAX_CPUS)
    {
        return Err(RealtimeError::InvalidConfig(format!(
            "cpu {cpu} is past the largest supported index {}",
            MAX_CPUS - 1
        )));
    }
    Ok(())
}

/// Parses the kernel's CPU list format (`"2-3,6"`); blank means none.
fn parse_cpu_list(s: &str) -> Result<Vec<usize>, String> {
    let mut cpus = Vec::new();
    for part in s.trim().split(',').filter(|p| !p.is_empty()) {
        let bad = || format!("bad CPU list entry `{part}`");
        match part.split_once('-') {
            Some((lo, hi)) => {
                let lo: usize = lo.parse().map_err(|_| bad())?;
                let hi: usize = hi.parse().map_err(|_| bad())?;
                if lo > hi {
                    return Err(bad());
                }
                cpus.extend(lo..=hi);
            }
            None => cpus.push(part.parse().map_err(|_| bad())?),
        }
    }
    Ok(cpus)
}

#[cfg(target_os = "linux")]
#[allow(
    unsafe_code,
    reason = "libc calls for memory locking, thread scheduling and CPU affinity; no safe std equivalent"
)]
mod sys {
    use std::io;
    use std::time::Duration;

    pub(super) fn monotonic_now() -> Duration {
        // SAFETY: `timespec` is plain data, valid when zeroed.
        let mut ts: libc::timespec = unsafe { std::mem::zeroed() };
        // SAFETY: `ts` is a valid, writable `timespec`; CLOCK_MONOTONIC always
        // exists on Linux, so the call cannot fail.
        unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &raw mut ts) };
        Duration::new(
            u64::try_from(ts.tv_sec).unwrap_or(0),
            u32::try_from(ts.tv_nsec).unwrap_or(0),
        )
    }

    pub(super) fn sleep_until(deadline: Duration) {
        // SAFETY: `timespec` is plain data, valid when zeroed.
        let mut ts: libc::timespec = unsafe { std::mem::zeroed() };
        ts.tv_sec = libc::time_t::try_from(deadline.as_secs()).unwrap_or(libc::time_t::MAX);
        ts.tv_nsec = libc::c_long::from(deadline.subsec_nanos());
        loop {
            // SAFETY: `ts` outlives the call; a null remainder is allowed with
            // TIMER_ABSTIME.
            let rc = unsafe {
                libc::clock_nanosleep(
                    libc::CLOCK_MONOTONIC,
                    libc::TIMER_ABSTIME,
                    &raw const ts,
                    std::ptr::null_mut(),
                )
            };
            // A signal interrupts the sleep; the absolute deadline makes the
            // retry exact.
            if rc != libc::EINTR {
                break;
            }
        }
    }

    pub(super) fn lock_memory() -> io::Result<()> {
        // SAFETY: mlockall takes flags only and touches no Rust-owned memory.
        let rc = unsafe { libc::mlockall(libc::MCL_CURRENT | libc::MCL_FUTURE) };
        if rc == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    pub(super) fn unlock_memory() {
        // SAFETY: munlockall takes no arguments; failure leaves memory locked,
        // which is harmless.
        unsafe {
            libc::munlockall();
        }
    }

    pub(super) fn set_current_thread(priority: i32, cpus: &[usize]) -> io::Result<()> {
        // SAFETY: `sched_param` is plain data; zeroing covers the extra
        // fields some libcs carry beside `sched_priority`.
        let mut param: libc::sched_param = unsafe { std::mem::zeroed() };
        param.sched_priority = priority;
        // SAFETY: `pthread_self` is always valid for the calling thread and
        // `param` outlives the call.
        let rc = unsafe {
            libc::pthread_setschedparam(libc::pthread_self(), libc::SCHED_FIFO, &raw const param)
        };
        if rc != 0 {
            return Err(io::Error::from_raw_os_error(rc));
        }
        if cpus.is_empty() {
            return Ok(());
        }
        set_affinity(cpus)
    }

    /// Ordinary scheduling (`SCHED_OTHER`) on `cpus`; `cpus` empty leaves the
    /// affinity as it is.
    pub(super) fn set_current_thread_normal(cpus: &[usize]) -> Result<(), super::StepDownError> {
        // SAFETY: `sched_param` is plain data; SCHED_OTHER takes priority 0.
        let param: libc::sched_param = unsafe { std::mem::zeroed() };
        // SAFETY: `pthread_self` is always valid for the calling thread and
        // `param` outlives the call.
        let rc = unsafe {
            libc::pthread_setschedparam(libc::pthread_self(), libc::SCHED_OTHER, &raw const param)
        };
        if rc != 0 {
            return Err(super::StepDownError::Scheduling(
                io::Error::from_raw_os_error(rc),
            ));
        }
        if cpus.is_empty() {
            return Ok(());
        }
        set_affinity(cpus).map_err(super::StepDownError::Cpus)
    }

    fn set_affinity(cpus: &[usize]) -> io::Result<()> {
        // SAFETY: `cpu_set_t` is a plain bit array, valid when zeroed.
        let mut set: libc::cpu_set_t = unsafe { std::mem::zeroed() };
        for &cpu in cpus {
            // SAFETY: `validate` and the kernel's own CPU lists keep every index
            // below the set's capacity.
            unsafe { libc::CPU_SET(cpu, &mut set) };
        }
        // SAFETY: pid 0 is the calling thread; `set` is initialised and its
        // size is passed alongside.
        let rc = unsafe {
            libc::sched_setaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &raw const set)
        };
        if rc == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod sys {
    use std::io;
    use std::sync::OnceLock;
    use std::time::{Duration, Instant};

    static EPOCH: OnceLock<Instant> = OnceLock::new();

    pub(super) fn monotonic_now() -> Duration {
        EPOCH.get_or_init(Instant::now).elapsed()
    }

    /// No absolute sleep here: the remaining time is computed from the same
    /// deadline, so waits still do not drift, but a preemption before the
    /// sleep delays the wake-up. Development and simulation only.
    #[expect(
        clippy::disallowed_methods,
        reason = "no absolute sleep off Linux; the relative sleep is computed from the deadline"
    )]
    pub(super) fn sleep_until(deadline: Duration) {
        if let Some(remaining) = deadline.checked_sub(monotonic_now()) {
            std::thread::sleep(remaining);
        }
    }

    fn unsupported() -> io::Error {
        io::Error::new(
            io::ErrorKind::Unsupported,
            "real-time settings are only supported on Linux",
        )
    }

    pub(super) fn lock_memory() -> io::Result<()> {
        Err(unsupported())
    }

    pub(super) fn unlock_memory() {}

    pub(super) fn set_current_thread(_priority: i32, _cpus: &[usize]) -> io::Result<()> {
        Err(unsupported())
    }

    pub(super) fn set_current_thread_normal(_cpus: &[usize]) -> Result<(), super::StepDownError> {
        Err(super::StepDownError::Scheduling(unsupported()))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[test]
    fn a_thread_still_on_its_priority_does_not_recover_and_a_required_plan_stops() {
        let refused = || StepDownError::Scheduling(std::io::Error::other("refused"));
        let cpus = || StepDownError::Cpus(std::io::Error::other("no such CPU"));
        for (required, result, off, stops) in [
            (true, Ok(()), true, false),
            (true, Err(cpus()), true, false),
            (false, Err(refused()), false, false),
            (true, Err(refused()), false, true),
        ] {
            let shutdown = ShutdownSignal::new();
            assert_eq!(settle_step_down(required, result, &shutdown), off);
            assert_eq!(shutdown.is_triggered(), stops, "required: {required}");
        }
    }

    /// A platform whose answers are set per test, recording what was called.
    struct Fake {
        realtime: bool,
        isolated: Vec<usize>,
        online: Vec<usize>,
        /// Siblings numbered n and n+8, as on the measured PC; `None` = unknown.
        sibling_offset: Option<usize>,
        lock: bool,
        probe: bool,
        calls: RefCell<Vec<String>>,
    }

    impl Fake {
        fn rt() -> Self {
            Self {
                realtime: true,
                isolated: Vec::new(),
                online: Vec::new(),
                sibling_offset: Some(8),
                lock: true,
                probe: true,
                calls: RefCell::new(Vec::new()),
            }
        }

        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    impl Platform for Fake {
        fn kernel_is_realtime(&self) -> bool {
            self.calls.borrow_mut().push("kernel".into());
            self.realtime
        }
        fn isolated_cpus(&self) -> Vec<usize> {
            self.isolated.clone()
        }
        fn online_cpus(&self) -> Vec<usize> {
            self.online.clone()
        }
        fn siblings(&self, cpu: usize) -> Vec<usize> {
            self.sibling_offset.map_or_else(Vec::new, |offset| {
                let first = cpu % offset;
                vec![first, first + offset]
            })
        }
        fn lock_memory(&self) -> io::Result<()> {
            self.calls.borrow_mut().push("lock".into());
            if self.lock {
                Ok(())
            } else {
                Err(io::Error::other("EPERM"))
            }
        }
        fn unlock_memory(&self) {
            self.calls.borrow_mut().push("unlock".into());
        }
        fn probe_thread(&self, priority: i32, cpus: &[usize]) -> io::Result<()> {
            self.calls
                .borrow_mut()
                .push(format!("probe {priority} {cpus:?}"));
            if self.probe {
                Ok(())
            } else {
                Err(io::Error::other("EPERM"))
            }
        }
    }

    fn config(mode: RealtimeMode) -> RealtimeConfig {
        RealtimeConfig {
            mode,
            ..RealtimeConfig::default()
        }
    }

    #[test]
    fn off_touches_nothing() {
        let os = Fake::rt();
        let plan = plan_with(&config(RealtimeMode::Off), &os).expect("off");
        assert!(!plan.is_active());
        assert!(os.calls().is_empty());
    }

    #[test]
    fn auto_on_an_ordinary_kernel_runs_without_real_time_and_locks_nothing() {
        let os = Fake {
            realtime: false,
            ..Fake::rt()
        };
        let plan = plan_with(&config(RealtimeMode::Auto), &os).expect("auto");
        assert!(!plan.is_active());
        assert_eq!(os.calls(), ["kernel"]);
    }

    /// Records the level of every event emitted while it is the default.
    #[derive(Default)]
    struct Levels(std::sync::Mutex<Vec<tracing::Level>>);

    impl tracing::Subscriber for Levels {
        fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
            true
        }
        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }
        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
        fn event(&self, event: &tracing::Event<'_>) {
            if let Ok(mut levels) = self.0.lock() {
                levels.push(*event.metadata().level());
            }
        }
        fn enter(&self, _: &tracing::span::Id) {}
        fn exit(&self, _: &tracing::span::Id) {}
    }

    /// A process that runs without the real-time settings it asked for must not
    /// do so quietly, so every way `auto` falls back says so at the same level.
    #[test]
    fn every_auto_fallback_is_a_warning() {
        let not_isolated = RealtimeConfig {
            cpus: vec![1],
            ..RealtimeConfig::default()
        };
        let cases = [
            (
                "ordinary kernel",
                Fake {
                    realtime: false,
                    ..Fake::rt()
                },
                config(RealtimeMode::Auto),
            ),
            (
                "memory locking refused",
                Fake {
                    lock: false,
                    ..Fake::rt()
                },
                config(RealtimeMode::Auto),
            ),
            (
                "scheduling refused",
                Fake {
                    probe: false,
                    ..Fake::rt()
                },
                config(RealtimeMode::Auto),
            ),
            (
                "CPUs not isolated",
                Fake {
                    isolated: vec![6, 7, 14, 15],
                    ..Fake::rt()
                },
                not_isolated,
            ),
        ];
        for (case, os, config) in cases {
            let levels = std::sync::Arc::new(Levels::default());
            tracing::subscriber::with_default(std::sync::Arc::clone(&levels), || {
                plan_with(&config, &os).expect("auto runs");
            });
            let seen = levels.0.lock().expect("levels").clone();
            assert_eq!(seen, [tracing::Level::WARN], "{case}");
        }
    }

    #[test]
    fn required_on_an_ordinary_kernel_refuses_to_start() {
        let os = Fake {
            realtime: false,
            ..Fake::rt()
        };
        let err = plan_with(&config(RealtimeMode::Required), &os).expect_err("refuse");
        assert!(matches!(err, RealtimeError::NotRealtimeKernel), "{err}");
    }

    #[test]
    fn a_real_time_kernel_with_every_setting_accepted_is_active() {
        let os = Fake::rt();
        let plan = plan_with(&config(RealtimeMode::Auto), &os).expect("auto");
        assert!(plan.is_active());
        assert_eq!(plan.priority(ThreadClass::Safety), 80);
        assert_eq!(plan.priority(ThreadClass::DeviceIo), 75);
        assert_eq!(plan.priority(ThreadClass::Control), 70);
        // The probe asks for the highest priority any thread will take.
        assert_eq!(os.calls(), ["kernel", "lock", "probe 80 []", "probe 85 []"]);
    }

    #[test]
    fn refused_memory_locking_is_a_warning_in_auto_and_a_refusal_when_required() {
        let os = Fake {
            lock: false,
            ..Fake::rt()
        };
        let plan = plan_with(&config(RealtimeMode::Auto), &os).expect("auto");
        assert!(!plan.is_active());

        let err = plan_with(&config(RealtimeMode::Required), &os).expect_err("refuse");
        assert!(matches!(err, RealtimeError::MemoryLock(_)), "{err}");
    }

    #[test]
    fn refused_scheduling_undoes_the_memory_lock() {
        let os = Fake {
            probe: false,
            ..Fake::rt()
        };
        let plan = plan_with(&config(RealtimeMode::Auto), &os).expect("auto");
        assert!(!plan.is_active());
        assert_eq!(os.calls(), ["kernel", "lock", "probe 80 []", "unlock"]);

        let os = Fake {
            probe: false,
            ..Fake::rt()
        };
        let err = plan_with(&config(RealtimeMode::Required), &os).expect_err("refuse");
        assert!(matches!(err, RealtimeError::Scheduling(_)), "{err}");
        assert!(os.calls().contains(&"unlock".to_owned()));
    }

    #[test]
    fn pinning_defaults_to_the_first_isolated_cpu_and_the_config_overrides_it() {
        // Two isolated cores with siblings numbered n and n+8: the real-time
        // threads share CPU 6; 14 (its sibling), 7 and 15 stay free.
        let os = Fake {
            isolated: vec![6, 7, 14, 15],
            ..Fake::rt()
        };
        let plan = plan_with(&config(RealtimeMode::Auto), &os).expect("auto");
        assert_eq!(plan.cpus(), [6]);
        assert_eq!(
            os.calls(),
            ["kernel", "lock", "probe 80 [6]", "probe 85 [7]"]
        );

        // Siblings numbered n and n+1.
        let os = Fake {
            isolated: vec![12, 13, 14, 15],
            ..Fake::rt()
        };
        assert_eq!(
            plan_with(&config(RealtimeMode::Auto), &os)
                .expect("auto")
                .cpus(),
            [12]
        );

        let explicit = RealtimeConfig {
            cpus: vec![1],
            ..RealtimeConfig::default()
        };
        let plan = plan_with(&explicit, &os).expect("auto");
        assert_eq!(plan.cpus(), [1]);
    }

    #[test]
    fn cpus_named_outside_the_isolated_list_refuse_required_and_warn_in_auto() {
        let required = |cpus: Vec<usize>, bus_cpus: Vec<usize>| RealtimeConfig {
            mode: RealtimeMode::Required,
            cpus,
            bus_cpus,
            ..RealtimeConfig::default()
        };
        let os = Fake {
            isolated: vec![6, 7, 14, 15],
            ..Fake::rt()
        };
        let err = plan_with(&required(vec![1, 6], vec![]), &os).expect_err("refuse");
        assert!(
            matches!(&err, RealtimeError::NotIsolated { cpus, .. } if cpus == &[1]),
            "{err}"
        );
        // Refused before anything is changed.
        assert_eq!(os.calls(), ["kernel"]);

        let err = plan_with(&required(vec![], vec![3, 3]), &os).expect_err("refuse");
        assert!(
            matches!(&err, RealtimeError::NotIsolated { cpus, .. } if cpus == &[3]),
            "{err}"
        );

        let plan = plan_with(&required(vec![6], vec![7]), &os).expect("isolated");
        assert_eq!(plan.cpus(), [6]);
        assert_eq!(plan.cpus_for(ThreadClass::Bus), [7]);

        // Nothing isolated at all: any CPU named is outside it.
        let bare = Fake::rt();
        assert!(matches!(
            plan_with(&required(vec![0], vec![]), &bare),
            Err(RealtimeError::NotIsolated { .. })
        ));

        let auto = RealtimeConfig {
            cpus: vec![1],
            ..RealtimeConfig::default()
        };
        let plan = plan_with(&auto, &os).expect("auto runs on them");
        assert!(plan.is_active());
        assert_eq!(plan.cpus(), [1]);
    }

    #[test]
    fn the_bus_takes_the_next_isolated_core_and_shares_the_real_time_one_without_it() {
        // Siblings n and n+8: R = 6, its sibling 14 stays idle, B = 7.
        let os = Fake {
            isolated: vec![6, 7, 14, 15],
            ..Fake::rt()
        };
        let plan = plan_with(&config(RealtimeMode::Auto), &os).expect("auto");
        assert_eq!(plan.cpus_for(ThreadClass::Bus), [7]);
        assert_eq!(plan.priority(ThreadClass::Bus), 85);

        // Siblings n and n+1: R = 12, its sibling 13 is skipped, B = 14.
        let os = Fake {
            isolated: vec![12, 13, 14, 15],
            ..Fake::rt()
        };
        let plan = plan_with(&config(RealtimeMode::Auto), &PairSiblings(os)).expect("auto");
        assert_eq!(plan.cpus_for(ThreadClass::Bus), [14]);

        // One isolated core: the bus shares it.
        let os = Fake {
            isolated: vec![7, 15],
            ..Fake::rt()
        };
        let plan = plan_with(&config(RealtimeMode::Auto), &os).expect("auto");
        assert_eq!(plan.cpus_for(ThreadClass::Bus), [7]);
        assert_eq!(
            os.calls(),
            ["kernel", "lock", "probe 80 [7]", "probe 85 [7]"]
        );

        // Siblings unknown: no guess, the bus shares the real-time CPU.
        let os = Fake {
            isolated: vec![6, 7, 14, 15],
            sibling_offset: None,
            ..Fake::rt()
        };
        let plan = plan_with(&config(RealtimeMode::Auto), &os).expect("auto");
        assert_eq!(plan.cpus_for(ThreadClass::Bus), [6]);
    }

    /// [`Fake`] with siblings numbered n and n+1.
    struct PairSiblings(Fake);

    impl Platform for PairSiblings {
        fn kernel_is_realtime(&self) -> bool {
            self.0.kernel_is_realtime()
        }
        fn isolated_cpus(&self) -> Vec<usize> {
            self.0.isolated_cpus()
        }
        fn online_cpus(&self) -> Vec<usize> {
            self.0.online_cpus()
        }
        fn siblings(&self, cpu: usize) -> Vec<usize> {
            vec![cpu - cpu % 2, cpu - cpu % 2 + 1]
        }
        fn lock_memory(&self) -> io::Result<()> {
            self.0.lock_memory()
        }
        fn unlock_memory(&self) {
            self.0.unlock_memory();
        }
        fn probe_thread(&self, priority: i32, cpus: &[usize]) -> io::Result<()> {
            self.0.probe_thread(priority, cpus)
        }
    }

    #[test]
    fn a_thread_that_steps_down_runs_on_the_cpus_nothing_real_time_uses() {
        let os = Fake {
            online: (0..16).collect(),
            isolated: vec![6, 7, 14, 15],
            ..Fake::rt()
        };
        let plan = plan_with(&config(RealtimeMode::Auto), &os).expect("auto");
        assert_eq!(
            plan.housekeeping(),
            [0, 1, 2, 3, 4, 5, 8, 9, 10, 11, 12, 13]
        );

        // An explicit real-time CPU outside the isolated list is not housekeeping.
        let explicit = RealtimeConfig {
            cpus: vec![1],
            ..RealtimeConfig::default()
        };
        let plan = plan_with(&explicit, &os).expect("auto");
        assert!(!plan.housekeeping().contains(&1));

        // An unreadable online list leaves a stepped-down thread where it is.
        let plan = plan_with(&config(RealtimeMode::Auto), &Fake::rt()).expect("auto");
        assert!(plan.housekeeping().is_empty());
    }

    #[test]
    fn out_of_range_values_are_rejected_before_anything_is_touched() {
        let os = Fake::rt();
        let bad_priority = RealtimeConfig {
            control_priority: 0,
            ..RealtimeConfig::default()
        };
        let err = plan_with(&bad_priority, &os).expect_err("reject");
        assert!(matches!(err, RealtimeError::InvalidConfig(_)), "{err}");

        let bad_cpu = RealtimeConfig {
            cpus: vec![MAX_CPUS],
            ..RealtimeConfig::default()
        };
        let err = plan_with(&bad_cpu, &os).expect_err("reject");
        assert!(matches!(err, RealtimeError::InvalidConfig(_)), "{err}");
        assert!(os.calls().is_empty());
    }

    #[test]
    fn cpu_lists_parse_in_the_kernel_format() {
        assert_eq!(parse_cpu_list(""), Ok(vec![]));
        assert_eq!(parse_cpu_list("\n"), Ok(vec![]));
        assert_eq!(parse_cpu_list("2"), Ok(vec![2]));
        assert_eq!(parse_cpu_list("2-3\n"), Ok(vec![2, 3]));
        assert_eq!(parse_cpu_list("0-1,4,6-7"), Ok(vec![0, 1, 4, 6, 7]));
        assert!(parse_cpu_list("3-1").is_err());
        assert!(parse_cpu_list("a").is_err());
    }

    #[test]
    fn the_section_defaults_to_auto_and_rejects_unknown_keys() {
        let parsed: RealtimeConfig = toml::from_str("").expect("empty section");
        assert_eq!(parsed, RealtimeConfig::default());

        let parsed: RealtimeConfig =
            toml::from_str("mode = \"required\"\ncpus = [2, 3]").expect("parse");
        assert_eq!(parsed.mode, RealtimeMode::Required);
        assert_eq!(parsed.cpus, [2, 3]);

        assert!(toml::from_str::<RealtimeConfig>("priority = 90").is_err());
    }

    /// Needs `CAP_SYS_NICE` (or an `rtprio` limit) on Linux; run in the
    /// real-time drill or a container started with `--cap-add SYS_NICE`.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "needs permission to set SCHED_FIFO"]
    fn a_thread_takes_fifo_priority_and_pinning() {
        std::thread::spawn(|| {
            sys::set_current_thread(10, &[0]).expect("set");
            #[allow(unsafe_code, reason = "reads back the scheduling policy")]
            // SAFETY: pid 0 is the calling thread.
            let policy = unsafe { libc::sched_getscheduler(0) };
            assert_eq!(policy, libc::SCHED_FIFO);
        })
        .join()
        .expect("thread");
    }

    /// Needs `CAP_SYS_NICE` like the test above.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "needs permission to set SCHED_FIFO"]
    fn a_thread_steps_down_to_ordinary_scheduling_on_other_cpus() {
        std::thread::spawn(|| {
            sys::set_current_thread(10, &[0]).expect("set");
            sys::set_current_thread_normal(&[1]).expect("step down");
            #[allow(unsafe_code, reason = "reads back the scheduling policy and affinity")]
            // SAFETY: pid 0 is the calling thread; `set` is a writable, zeroed
            // `cpu_set_t` and its size is passed alongside.
            let (policy, on_0, on_1) = unsafe {
                let mut set: libc::cpu_set_t = std::mem::zeroed();
                libc::sched_getaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &raw mut set);
                (
                    libc::sched_getscheduler(0),
                    libc::CPU_ISSET(0, &set),
                    libc::CPU_ISSET(1, &set),
                )
            };
            assert_eq!(policy, libc::SCHED_OTHER);
            assert!(!on_0 && on_1, "moved off the real-time CPU");
        })
        .join()
        .expect("thread");
    }
}
