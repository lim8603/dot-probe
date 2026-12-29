//! A stand-in fleet on a real socket: it answers every call a solution makes
//! and notes which solution each was for.
//!
//! The Solution suites include this file as `common::stand_in_fleet`, and
//! `solution-serve-test` serves one to the browser suite, which runs without a
//! real fleet (ADR-082).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "a test stand-in: a poisoned lock or a port it cannot bind fails the test run"
)]

use std::sync::{Arc, Mutex};

use probe_proto::fleet as pb;
use probe_proto::fleet::fleet_service_server::{FleetService, FleetServiceServer};
use probe_proto::fleet::sync_fleet_request::Snapshot;
use tonic::{Request, Response, Status};

/// How the stand-in answers `SyncFleet`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(dead_code, reason = "each test binary uses some of the modes")]
pub enum Answer {
    #[default]
    Applies,
    /// The transport gives up: what a fleet that is down looks like.
    Unavailable,
    /// The fleet answers with a refusal.
    Refuses,
    /// The fleet refuses the session as over (ADR-084).
    Stale,
    /// The call is taken and never answered.
    Mute,
}

/// How the stand-in answers a software update's outcome.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(dead_code, reason = "each test binary uses some of the modes")]
pub enum Updates {
    /// The transport gives up, and nothing is noted. The default, so a
    /// stand-in left running by another test never answers for an update.
    #[default]
    Down,
    /// The fleet holds every robot it is told about and takes the outcome in.
    Holds,
    /// The fleet hears the outcome and holds no robot for it.
    HoldsNothing,
    /// The call is taken and never answered.
    Mute,
}

/// How the stand-in answers `RestoreRobotCounters`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(dead_code, reason = "each test binary uses some of the modes")]
pub enum Restores {
    /// With the write answer held, as every other write.
    #[default]
    AsHeld,
    /// As a robot that carries the restore out: it makes the restored row
    /// from the request and answers with it; a repeat of a request id answers
    /// with the row made the first time.
    Applies,
    /// As [`Restores::Applies`], but the answer is lost on the way back:
    /// FAILED is answered, and the row is made all the same.
    AppliesUnanswered,
}

/// A counters write the stand-in fleet relays to the robot, as asked.
#[derive(Clone, Debug)]
#[allow(dead_code, reason = "each test binary uses some of the writes")]
pub enum RobotWrite {
    ReplacePart(pb::ReplaceRobotPartRequest),
    Baseline(pb::SetRobotBaselineRequest),
    Restore(pb::RestoreRobotCountersRequest),
}

/// Answers each counters write the way a robot would, call by call.
pub type RobotAnswers = Arc<dyn Fn(&RobotWrite) -> pb::RobotCountersWriteResponse + Send + Sync>;

/// A fleet that answers every call and notes which solution it was for.
#[derive(Clone, Default)]
pub struct StandIn {
    heard: Arc<Mutex<Vec<String>>>,
    answer: Arc<Mutex<Answer>>,
    updates: Arc<Mutex<Updates>>,
    tickets: Arc<Mutex<Vec<(String, String)>>>,
    opened: Arc<Mutex<Vec<String>>>,
    carried: Arc<Mutex<Vec<(String, String)>>>,
    stopped_by: Arc<Mutex<Vec<Option<pb::Actor>>>>,
    /// Signalled each time an outcome reaches a [`Updates::Mute`] fleet.
    outcome_entered: Arc<tokio::sync::Notify>,
    /// The session opened last, which the fleet serves.
    current: Arc<Mutex<Option<String>>>,
    /// Whether `InitFleet` in a session other than the current one is refused
    /// as stale, the way the fleet refuses it.
    judges: Arc<Mutex<bool>>,
    /// The next `OpenSession` reply waits for [`StandIn::release_open`].
    hold_open: Arc<Mutex<bool>>,
    open_held: Arc<tokio::sync::Notify>,
    open_release: Arc<tokio::sync::Notify>,
    /// The next `ShutdownFleet` reply waits for [`StandIn::release_shutdown`].
    hold_shutdown: Arc<Mutex<bool>>,
    shutdown_held: Arc<tokio::sync::Notify>,
    shutdown_release: Arc<tokio::sync::Notify>,
    /// The counters rows `ListRobotCounters` answers with, held until a request
    /// names them in `taken`; `None` answers `UNIMPLEMENTED`, as a fleet older
    /// than the call does.
    counters: Arc<Mutex<Option<Vec<pb::RobotCountersRow>>>>,
    /// How many rows one `ListRobotCounters` answer carries at most; `None` is
    /// no limit. A fuller list answers `more`.
    counters_page: Arc<Mutex<Option<usize>>>,
    /// `ListRobotCounters` fails from this request on (counted from 0); `None`
    /// never fails.
    counters_fail_from: Arc<Mutex<Option<usize>>>,
    /// The `taken` of each `ListRobotCounters` request, in order.
    counters_taken: Arc<Mutex<Vec<Vec<pb::RobotCountersTaken>>>>,
    /// The lines `ListPayloadMoves` answers with, held until a request names them.
    moves: Arc<Mutex<Vec<pb::PayloadMove>>>,
    /// How many lines one `ListPayloadMoves` answer carries at most; `None` is no
    /// limit.
    moves_page: Arc<Mutex<Option<usize>>>,
    /// The `taken` of each `ListPayloadMoves` request, in order.
    moves_taken: Arc<Mutex<Vec<Vec<String>>>>,
    /// Each robot's whole chain, as the robot keeps it: `RobotCountersAfter`
    /// answers from it. A robot with none is answered as not heard.
    chains: Arc<Mutex<std::collections::HashMap<String, Vec<pb::RobotCountersRow>>>>,
    /// What `ReplaceRobotPart` and `SetRobotBaseline` answer; `None` answers
    /// that the robot is not heard.
    write_answer: Arc<Mutex<Option<pb::RobotCountersWriteResponse>>>,
    /// Every counters write asked, in order.
    writes: Arc<Mutex<Vec<CountersWrite>>>,
    /// The row number each `RobotCountersAfter` asked after, in order.
    chain_asks: Arc<Mutex<Vec<u64>>>,
    /// The controller each robot is connected with, as `ListRobotCounters`
    /// lists it.
    links: Arc<Mutex<Vec<pb::RobotCountersLink>>>,
    /// How `RestoreRobotCounters` is answered.
    restores: Arc<Mutex<Restores>>,
    /// The restored rows made as a robot would, each under its request id,
    /// oldest first.
    restored: Arc<Mutex<Vec<(String, pb::RobotCountersRow)>>>,
    /// When set, answers every counters write in place of the held answer and
    /// the restore mode.
    robot: Arc<Mutex<Option<RobotAnswers>>>,
}

/// A counters write the stand-in fleet was asked to relay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CountersWrite {
    pub robot_id: String,
    pub request_id: String,
    /// The part replaced; `None` for a baseline or a restore.
    pub part: Option<String>,
    pub serial: Option<String>,
    /// A restore's copy: the head row's number and hash, and the first row's
    /// hash when sent.
    pub restore_from: Option<(u64, Vec<u8>, Option<Vec<u8>>)>,
    /// The identity a restore's restored chain goes on under, as sent; empty
    /// for any other write.
    pub restore_chain_id: String,
    /// The identity of the chain a restore's copy is a row of, as sent.
    pub restore_copy_chain_id: String,
    /// The controller the write is meant for: its chain identity and hardware
    /// value.
    pub target: (String, String),
}

#[allow(dead_code, reason = "each test binary uses some of the helpers")]
impl StandIn {
    /// Answer `ListRobotCounters` with `rows` from now on, each robot's that is
    /// asked for.
    pub fn hold_counters(&self, rows: Vec<pb::RobotCountersRow>) {
        *self.counters.lock().unwrap() = Some(rows);
    }

    /// Carry at most `rows` rows in one `ListRobotCounters` answer from now on.
    pub fn hold_counters_page(&self, rows: usize) {
        *self.counters_page.lock().unwrap() = Some(rows);
    }

    /// Fail every `ListRobotCounters` request from the `request`th on, counted
    /// from 0 over all requests so far.
    pub fn fail_counters_from(&self, request: usize) {
        *self.counters_fail_from.lock().unwrap() = Some(request);
    }

    /// The rows each `ListRobotCounters` request named as taken, oldest
    /// request first.
    pub fn counters_taken(&self) -> Vec<Vec<pb::RobotCountersTaken>> {
        self.counters_taken.lock().unwrap().clone()
    }

    /// Answer `ListPayloadMoves` with `lines` from now on.
    pub fn hold_moves(&self, lines: Vec<pb::PayloadMove>) {
        *self.moves.lock().unwrap() = lines;
    }

    /// Carry at most `lines` lines in one `ListPayloadMoves` answer from now on.
    pub fn hold_moves_page(&self, lines: usize) {
        *self.moves_page.lock().unwrap() = Some(lines);
    }

    /// The ids each `ListPayloadMoves` request named as taken, oldest request first.
    pub fn moves_taken(&self) -> Vec<Vec<String>> {
        self.moves_taken.lock().unwrap().clone()
    }

    /// Answer `RobotCountersAfter` for `robot` from `chain` from now on, as the
    /// robot would: the rows after the number asked, oldest first.
    pub fn hold_chain(&self, robot: uuid::Uuid, chain: Vec<pb::RobotCountersRow>) {
        self.chains.lock().unwrap().insert(robot.to_string(), chain);
    }

    /// List `robot` as connected with the controller of chain `chain_id` on PC
    /// `host_id`, carrying restores aimed at it when `restore_target`, from now
    /// on.
    pub fn hold_link(
        &self,
        robot: uuid::Uuid,
        chain_id: &str,
        host_id: &str,
        restore_target: bool,
    ) {
        let mut links = self.links.lock().unwrap();
        links.retain(|l| l.robot_id != robot.to_string());
        links.push(pb::RobotCountersLink {
            robot_id: robot.to_string(),
            chain_id: chain_id.to_owned(),
            host_id: host_id.to_owned(),
            restore_target,
        });
    }

    /// No longer list `robot` as connected.
    pub fn drop_link(&self, robot: uuid::Uuid) {
        self.links
            .lock()
            .unwrap()
            .retain(|l| l.robot_id != robot.to_string());
    }

    /// Answer `RestoreRobotCounters` as `restores` has it from now on.
    pub fn restores(&self, restores: Restores) {
        *self.restores.lock().unwrap() = restores;
    }

    /// The restored rows made as a robot would, oldest first.
    pub fn restored_rows(&self) -> Vec<pb::RobotCountersRow> {
        self.restored
            .lock()
            .unwrap()
            .iter()
            .map(|(_, row)| row.clone())
            .collect()
    }

    /// The restored row a robot makes for `request`: the copy's values, going
    /// on from the copy under the identity and for the controller the request
    /// names. A repeat of a request id gets the row made the first time.
    fn restored_row(&self, request: &pb::RestoreRobotCountersRequest) -> pb::RobotCountersRow {
        use prost::Message as _;
        use sha2::Digest as _;
        let mut restored = self.restored.lock().unwrap();
        if let Some((_, row)) = restored.iter().find(|(id, _)| *id == request.request_id) {
            return row.clone();
        }
        let head = request.head.clone().unwrap_or_default();
        let copy = pb::CountersBody::decode(head.body.as_slice()).unwrap_or_default();
        let seq = head.seq + 1;
        let body = pb::CountersBody {
            seq,
            prev_hash: head.hash,
            robot_id: request.robot_id.clone(),
            taken_ms: copy.taken_ms,
            robot: copy.robot,
            parts: copy.parts,
            request_id: request.request_id.clone(),
            chain_id: request.continue_chain_id.clone(),
            host_id: request
                .target
                .as_ref()
                .map(|t| t.host_id.clone())
                .unwrap_or_default(),
        }
        .encode_to_vec();
        let row = pb::RobotCountersRow {
            robot_id: request.robot_id.clone(),
            seq,
            kind: "restored".to_owned(),
            hash: sha2::Sha256::digest(&body).to_vec(),
            body,
            fleet_received_at_ms: 0,
        };
        restored.push((request.request_id.clone(), row.clone()));
        row
    }

    /// Answer every counters write with what `robot` makes of it from now on.
    /// The writes are still noted.
    pub fn answer_writes(&self, robot: RobotAnswers) {
        *self.robot.lock().unwrap() = Some(robot);
    }

    /// What the robot set by [`StandIn::answer_writes`] answers `write`; `None`
    /// while none is set.
    fn robot_answer(&self, write: &RobotWrite) -> Option<pb::RobotCountersWriteResponse> {
        let robot = self.robot.lock().unwrap().clone()?;
        Some(robot(write))
    }

    /// Answer `ReplaceRobotPart` and `SetRobotBaseline` with `answer` from now on.
    pub fn hold_write_answer(&self, answer: pb::RobotCountersWriteResponse) {
        *self.write_answer.lock().unwrap() = Some(answer);
    }

    /// The counters writes asked so far, oldest first.
    pub fn writes(&self) -> Vec<CountersWrite> {
        self.writes.lock().unwrap().clone()
    }

    /// The row numbers `RobotCountersAfter` was asked after so far, oldest
    /// first.
    pub fn chain_asks(&self) -> Vec<u64> {
        self.chain_asks.lock().unwrap().clone()
    }

    fn written(&self, write: CountersWrite) -> pb::RobotCountersWriteResponse {
        self.writes.lock().unwrap().push(write);
        self.write_answer
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| pb::RobotCountersWriteResponse {
                outcome: pb::RobotCountersOutcome::NotConnected.into(),
                reason: "the stand-in fleet does not hear the robot".to_owned(),
                ..Default::default()
            })
    }

    pub fn heard(&self) -> Vec<String> {
        self.heard.lock().unwrap().clone()
    }

    /// Change how `SyncFleet` is answered from now on.
    pub fn answer(&self, answer: Answer) {
        *self.answer.lock().unwrap() = answer;
    }

    /// Change how software-update outcomes are answered from now on.
    pub fn updates(&self, updates: Updates) {
        *self.updates.lock().unwrap() = updates;
    }

    /// The session ids opened, in order.
    pub fn opened(&self) -> Vec<String> {
        self.opened.lock().unwrap().clone()
    }

    /// Refuse `InitFleet` outside the current session from now on.
    pub fn judge_sessions(&self) {
        *self.judges.lock().unwrap() = true;
    }

    /// The next `OpenSession` opens its session, then holds the reply.
    pub fn hold_next_open(&self) {
        *self.hold_open.lock().unwrap() = true;
    }

    /// Waits until a held `OpenSession` has opened its session.
    pub async fn open_held(&self) {
        self.open_held.notified().await;
    }

    /// Lets the held `OpenSession` reply go.
    pub fn release_open(&self) {
        self.open_release.notify_one();
    }

    /// The next `ShutdownFleet` lets the solution go, then holds the reply.
    pub fn hold_next_shutdown(&self) {
        *self.hold_shutdown.lock().unwrap() = true;
    }

    /// Waits until a held `ShutdownFleet` has let the solution go.
    pub async fn shutdown_held(&self) {
        self.shutdown_held.notified().await;
    }

    /// Lets the held `ShutdownFleet` reply go.
    pub fn release_shutdown(&self) {
        self.shutdown_release.notify_one();
    }

    /// Takes a hold flag: whether this call is the one to hold.
    fn take_hold(flag: &Mutex<bool>) -> bool {
        std::mem::take(&mut *flag.lock().unwrap())
    }

    /// The session ids the calls named `rpc` (`init`, `sync`, `shutdown`)
    /// carried, in order; empty strings for calls sent without one.
    pub fn sessions_of(&self, rpc: &str) -> Vec<String> {
        self.carried
            .lock()
            .unwrap()
            .iter()
            .filter(|(r, _)| r == rpc)
            .map(|(_, s)| s.clone())
            .collect()
    }

    /// Who asked for each stop heard, in order; `None` where the Solution named nobody.
    #[must_use]
    pub fn stopped_by(&self) -> Vec<Option<pb::Actor>> {
        self.stopped_by.lock().unwrap().clone()
    }

    fn carry(&self, rpc: &str, envelope: Option<&probe_proto::common::MessageEnvelope>) {
        self.carried.lock().unwrap().push((
            rpc.to_owned(),
            envelope.map(|e| e.session_id.clone()).unwrap_or_default(),
        ));
    }

    /// The software-update outcomes heard, as `installed <robot id> <release>`
    /// or `settled <robot id> <release> <FAILED|CANCELLED> <reason>`.
    pub fn outcomes(&self) -> Vec<String> {
        self.heard()
            .into_iter()
            .filter(|h| h.starts_with("installed ") || h.starts_with("settled "))
            .collect()
    }

    /// The hold tickets the outcomes heard for robot `robot_id` carried, in
    /// order; empty strings for outcomes sent without one.
    pub fn tickets_for(&self, robot_id: &str) -> Vec<String> {
        self.tickets
            .lock()
            .unwrap()
            .iter()
            .filter(|(robot, _)| robot == robot_id)
            .map(|(_, t)| t.clone())
            .collect()
    }

    /// Waits until an outcome has reached the fleet while it is
    /// [`Updates::Mute`].
    pub async fn outcome_entered(&self) {
        self.outcome_entered.notified().await;
    }

    /// Never returns while the fleet is [`Updates::Mute`].
    async fn mute_if_asked(&self) {
        if *self.updates.lock().unwrap() == Updates::Mute {
            self.outcome_entered.notify_one();
            std::future::pending::<()>().await;
        }
    }

    fn holds_updates(&self) -> bool {
        *self.updates.lock().unwrap() == Updates::Holds
    }

    /// Notes one outcome and its ticket unless the fleet is [`Updates::Down`];
    /// whether it was heard.
    fn take_update(
        &self,
        note: String,
        robot_id: &str,
        envelope: Option<&probe_proto::common::MessageEnvelope>,
    ) -> bool {
        if *self.updates.lock().unwrap() == Updates::Down {
            return false;
        }
        self.heard.lock().unwrap().push(note);
        self.tickets.lock().unwrap().push((
            robot_id.to_owned(),
            envelope
                .map(|e| e.correlation_id.clone())
                .unwrap_or_default(),
        ));
        true
    }

    fn note(&self, what: &str, solution: &str) {
        self.heard
            .lock()
            .unwrap()
            .push(format!("{what} {solution}"));
    }
}

/// A write's target as the stand-in fleet notes it.
fn target_of(target: Option<pb::RobotCountersTarget>) -> (String, String) {
    target.map_or_else(Default::default, |t| (t.chain_id, t.host_id))
}

#[tonic::async_trait]
impl FleetService for StandIn {
    async fn replace_robot_part(
        &self,
        request: Request<pb::ReplaceRobotPartRequest>,
    ) -> Result<Response<pb::RobotCountersWriteResponse>, Status> {
        let request = request.into_inner();
        let answered = self.robot_answer(&RobotWrite::ReplacePart(request.clone()));
        let held = self.written(CountersWrite {
            robot_id: request.robot_id,
            request_id: request.request_id,
            part: Some(request.part),
            serial: request.serial,
            restore_from: None,
            restore_chain_id: String::new(),
            restore_copy_chain_id: String::new(),
            target: target_of(request.target),
        });
        Ok(Response::new(answered.unwrap_or(held)))
    }

    async fn restore_robot_counters(
        &self,
        request: Request<pb::RestoreRobotCountersRequest>,
    ) -> Result<Response<pb::RobotCountersWriteResponse>, Status> {
        let request = request.into_inner();
        let answered = self.robot_answer(&RobotWrite::Restore(request.clone()));
        let restores = *self.restores.lock().unwrap();
        let made = (answered.is_none() && restores != Restores::AsHeld)
            .then(|| self.restored_row(&request));
        let head = request.head.unwrap_or_default();
        let as_held = self.written(CountersWrite {
            robot_id: request.robot_id,
            request_id: request.request_id,
            part: None,
            serial: None,
            restore_from: Some((head.seq, head.hash, request.first_hash)),
            restore_chain_id: request.continue_chain_id,
            restore_copy_chain_id: request.copy_chain_id,
            target: target_of(request.target),
        });
        if let Some(answered) = answered {
            return Ok(Response::new(answered));
        }
        Ok(Response::new(match (restores, made) {
            (Restores::Applies, Some(row)) => pb::RobotCountersWriteResponse {
                outcome: pb::RobotCountersOutcome::Done.into(),
                rows: vec![row],
                ..Default::default()
            },
            (Restores::AppliesUnanswered, _) => pb::RobotCountersWriteResponse {
                outcome: pb::RobotCountersOutcome::Failed.into(),
                reason: "the stand-in fleet lost the robot's answer".to_owned(),
                ..Default::default()
            },
            _ => as_held,
        }))
    }

    async fn set_robot_baseline(
        &self,
        request: Request<pb::SetRobotBaselineRequest>,
    ) -> Result<Response<pb::RobotCountersWriteResponse>, Status> {
        let request = request.into_inner();
        let answered = self.robot_answer(&RobotWrite::Baseline(request.clone()));
        let held = self.written(CountersWrite {
            robot_id: request.robot_id,
            request_id: request.request_id,
            part: None,
            serial: None,
            restore_from: None,
            restore_chain_id: String::new(),
            restore_copy_chain_id: String::new(),
            target: target_of(request.target),
        });
        Ok(Response::new(answered.unwrap_or(held)))
    }

    async fn robot_counters_after(
        &self,
        request: Request<pb::RobotCountersAfterRequest>,
    ) -> Result<Response<pb::RobotCountersAfterResponse>, Status> {
        let request = request.into_inner();
        self.chain_asks.lock().unwrap().push(request.after_seq);
        let Some(chain) = self.chains.lock().unwrap().get(&request.robot_id).cloned() else {
            return Ok(Response::new(pb::RobotCountersAfterResponse {
                outcome: pb::RobotCountersOutcome::NotConnected.into(),
                reason: "the stand-in fleet does not hear the robot".to_owned(),
                ..Default::default()
            }));
        };
        let after: Vec<_> = chain
            .into_iter()
            .filter(|row| row.seq > request.after_seq)
            .collect();
        let limit = if request.limit == 0 {
            after.len()
        } else {
            usize::try_from(request.limit).unwrap_or(usize::MAX)
        };
        let more = after.len() > limit;
        Ok(Response::new(pb::RobotCountersAfterResponse {
            outcome: pb::RobotCountersOutcome::Done.into(),
            rows: after.into_iter().take(limit).collect(),
            more,
            ..Default::default()
        }))
    }

    async fn list_payload_moves(
        &self,
        request: Request<pb::ListPayloadMovesRequest>,
    ) -> Result<Response<pb::ListPayloadMovesResponse>, Status> {
        let request = request.into_inner();
        let mut held = self.moves.lock().unwrap();
        // As the fleet does: a line named as taken is let go before the answer.
        held.retain(|line| !request.taken.contains(&line.id));
        self.moves_taken.lock().unwrap().push(request.taken);
        let page = self.moves_page.lock().unwrap().unwrap_or(usize::MAX);
        Ok(Response::new(pb::ListPayloadMovesResponse {
            envelope: None,
            more: held.len() > page,
            moves: held.iter().take(page).cloned().collect(),
        }))
    }

    async fn list_robot_counters(
        &self,
        request: Request<pb::ListRobotCountersRequest>,
    ) -> Result<Response<pb::ListRobotCountersResponse>, Status> {
        let request = request.into_inner();
        let asked = request.robot_ids;
        let failing = *self.counters_fail_from.lock().unwrap();
        if failing.is_some_and(|from| self.counters_taken.lock().unwrap().len() >= from) {
            self.counters_taken.lock().unwrap().push(request.taken);
            return Err(Status::unavailable("stand-in fleet fails this page"));
        }
        let rows = {
            let mut held = self.counters.lock().unwrap();
            let Some(held) = held.as_mut() else {
                return Err(Status::unimplemented(
                    "stand-in fleet is older than counters",
                ));
            };
            // As the fleet does: a row named as taken is let go before the answer.
            held.retain(|r| {
                !request
                    .taken
                    .iter()
                    .any(|t| t.robot_id == r.robot_id && t.seq == r.seq && t.hash == r.hash)
            });
            held.clone()
        };
        self.counters_taken.lock().unwrap().push(request.taken);
        let mut rows: Vec<pb::RobotCountersRow> = rows
            .into_iter()
            .filter(|r| asked.is_empty() || asked.contains(&r.robot_id))
            .collect();
        let page = *self.counters_page.lock().unwrap();
        let more = page.is_some_and(|page| rows.len() > page);
        if let Some(page) = page {
            rows.truncate(page);
        }
        let links = self.links.lock().unwrap().clone();
        Ok(Response::new(pb::ListRobotCountersResponse {
            envelope: None,
            more,
            rows,
            links: links
                .into_iter()
                .filter(|l| asked.is_empty() || asked.contains(&l.robot_id))
                .collect(),
        }))
    }

    async fn open_session(
        &self,
        request: Request<pb::OpenSessionRequest>,
    ) -> Result<Response<pb::OpenSessionResponse>, Status> {
        let session = uuid::Uuid::new_v4().to_string();
        self.note("open", &request.into_inner().solution_id);
        self.opened.lock().unwrap().push(session.clone());
        *self.current.lock().unwrap() = Some(session.clone());
        if Self::take_hold(&self.hold_open) {
            self.open_held.notify_one();
            self.open_release.notified().await;
        }
        Ok(Response::new(pb::OpenSessionResponse {
            envelope: None,
            session_id: session,
        }))
    }

    async fn init_fleet(
        &self,
        request: Request<pb::InitFleetRequest>,
    ) -> Result<Response<pb::InitFleetResponse>, Status> {
        let request = request.into_inner();
        self.carry("init", request.envelope.as_ref());
        if *self.judges.lock().unwrap() {
            let carried = request
                .envelope
                .as_ref()
                .map(|e| e.session_id.clone())
                .unwrap_or_default();
            if Some(&carried) != self.current.lock().unwrap().as_ref() {
                return Err(Status::failed_precondition(
                    "stale_session: session is not the fleet's current session",
                ));
            }
        }
        let id = request.solution_id;
        self.note("init", &id);
        self.note(
            "overrides-generation",
            &format!("{id} {}", request.overrides_generation),
        );
        Ok(Response::new(pb::InitFleetResponse {
            envelope: None,
            success: true,
            fleet_id: id,
            error_message: String::new(),
        }))
    }

    async fn shutdown_fleet(
        &self,
        request: Request<pb::ShutdownFleetRequest>,
    ) -> Result<Response<pb::ShutdownFleetResponse>, Status> {
        let request = request.into_inner();
        self.carry("shutdown", request.envelope.as_ref());
        self.stopped_by
            .lock()
            .unwrap()
            .push(request.requested_by.clone());
        self.note("shutdown", &request.fleet_id);
        if Self::take_hold(&self.hold_shutdown) {
            self.shutdown_held.notify_one();
            self.shutdown_release.notified().await;
        }
        Ok(Response::new(pb::ShutdownFleetResponse {
            envelope: None,
            success: true,
            error_message: String::new(),
            released: true,
            blocking_missions: Vec::new(),
        }))
    }

    async fn sync_fleet(
        &self,
        request: Request<pb::SyncFleetRequest>,
    ) -> Result<Response<pb::SyncFleetResponse>, Status> {
        let answer = *self.answer.lock().unwrap();
        match answer {
            Answer::Applies => {}
            Answer::Unavailable => return Err(Status::unavailable("stand-in fleet is down")),
            Answer::Refuses => return Err(Status::failed_precondition("stand-in fleet refuses")),
            Answer::Stale => {
                return Err(Status::failed_precondition(
                    "stale_session: session is not the fleet's current session",
                ));
            }
            Answer::Mute => std::future::pending::<()>().await,
        }
        let request = request.into_inner();
        self.carry("sync", request.envelope.as_ref());
        self.note("sync", &request.fleet_id);
        // The live layer as `overrides {solution} kind:id=on|off,…`, so a test
        // can tell which layer reached the fleet.
        if let Some(Snapshot::Overrides(set)) = &request.snapshot {
            let layer: Vec<String> = set
                .overrides
                .iter()
                .map(|o| {
                    let value = if o.enabled { "on" } else { "off" };
                    format!("{}:{}={value}", o.kind, o.object_id)
                })
                .collect();
            self.note(
                "overrides",
                &format!("{} {}", request.fleet_id, layer.join(",")),
            );
            self.note(
                "overrides-generation",
                &format!("{} {}", request.fleet_id, set.generation),
            );
        }
        // The job templates as `templates {solution} <id>=<target>>…[ of <payload>],…`,
        // so a test can tell which versions reached the fleet.
        if let Some(Snapshot::JobTemplates(set)) = &request.snapshot {
            let mut held: Vec<String> = set
                .templates
                .iter()
                .map(|t| {
                    let targets: Vec<&str> = t.steps.iter().map(|s| s.target.as_str()).collect();
                    let payload = match t.payload_type.as_str() {
                        "" => String::new(),
                        name => format!(" of {name}"),
                    };
                    format!("{}={}{payload}", t.template_id, targets.join(">"))
                })
                .collect();
            held.sort();
            self.note(
                "templates",
                &format!("{} {}", request.fleet_id, held.join(",")),
            );
        }
        Ok(Response::new(pb::SyncFleetResponse {
            envelope: None,
            applied: true,
            added: 0,
            updated: 0,
            removed: 0,
            deferred: 0,
            error_message: String::new(),
        }))
    }

    async fn get_run_bundle(
        &self,
        _request: Request<pb::GetRunBundleRequest>,
    ) -> Result<Response<pb::RunBundleResponse>, Status> {
        Err(Status::unimplemented("stand-in"))
    }

    async fn list_run_bundles(
        &self,
        _request: Request<pb::ListRunBundlesRequest>,
    ) -> Result<Response<pb::ListRunBundlesResponse>, Status> {
        Err(Status::unimplemented("stand-in"))
    }

    async fn fetch_work_instruction_pack(
        &self,
        _request: Request<pb::FetchPackRequest>,
    ) -> Result<Response<pb::FetchPackResponse>, Status> {
        Err(Status::unimplemented("stand-in"))
    }

    async fn software_update_installed(
        &self,
        request: Request<pb::SoftwareUpdateInstalledRequest>,
    ) -> Result<Response<pb::SoftwareUpdateInstalledResponse>, Status> {
        self.mute_if_asked().await;
        let r = request.into_inner();
        if !self.take_update(
            format!("installed {} {}", r.robot_id, r.release_id),
            &r.robot_id,
            r.envelope.as_ref(),
        ) {
            return Err(Status::unavailable("stand-in fleet is down"));
        }
        Ok(Response::new(pb::SoftwareUpdateInstalledResponse {
            envelope: None,
            released: self.holds_updates(),
            reason: String::new(),
        }))
    }

    async fn software_update_settled(
        &self,
        request: Request<pb::SoftwareUpdateSettledRequest>,
    ) -> Result<Response<pb::SoftwareUpdateSettledResponse>, Status> {
        self.mute_if_asked().await;
        let r = request.into_inner();
        let outcome = match r.outcome() {
            pb::SoftwareUpdateOutcome::Failed => "FAILED",
            pb::SoftwareUpdateOutcome::Cancelled => "CANCELLED",
            pb::SoftwareUpdateOutcome::Unspecified => "UNSPECIFIED",
        };
        let note = format!(
            "settled {} {} {outcome} {}",
            r.robot_id, r.release_id, r.reason
        );
        if !self.take_update(note, &r.robot_id, r.envelope.as_ref()) {
            return Err(Status::unavailable("stand-in fleet is down"));
        }
        Ok(Response::new(pb::SoftwareUpdateSettledResponse {
            envelope: None,
            settled: self.holds_updates(),
            reason: String::new(),
        }))
    }
}

/// A stand-in fleet on a free port and its URL.
pub async fn spawn_fleet() -> (StandIn, String) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind fleet");
    serve_fleet(listener)
}

/// A stand-in fleet on `listener` and its URL.
pub fn serve_fleet(listener: tokio::net::TcpListener) -> (StandIn, String) {
    let addr = listener.local_addr().expect("addr");
    let fleet = StandIn::default();
    let served = fleet.clone();
    tokio::spawn(async move {
        let _ = tonic::transport::Server::builder()
            .add_service(FleetServiceServer::new(served))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await;
    });
    (fleet, format!("http://{addr}"))
}
