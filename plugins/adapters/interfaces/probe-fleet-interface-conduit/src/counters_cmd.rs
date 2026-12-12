//! Commands on a robot's lifetime counters over conduit: the command and reply
//! on the wire, the robot's side of a chain request, and where an adapter waits
//! for a reply. See ADR-091.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

use probe_fleet_interface::{
    AdapterError, CounterRowKind, CountersAnswer, CountersCommand, CountersReceipt, CountersTarget,
    RobotCounters,
};
use prost::Message as _;
use uuid::Uuid;

use crate::pb;

/// How long an adapter waits for the robot's reply to a counters command. Longer
/// than an interrupt's: nothing waits on it but the one who asked, and the robot
/// reads its store to answer.
pub const COUNTERS_REPLY_TIMEOUT: Duration = Duration::from_secs(5);

/// The most chain rows a robot puts in one reply when the command sets no lower
/// limit.
pub const CHAIN_ROWS_PER_REPLY: usize = 128;

/// The most bytes a robot's reply to a chain request may encode to: one MQTT
/// packet, less room for its topic and header.
pub const CHAIN_REPLY_BYTES: usize = crate::MAX_PACKET_BYTES - PACKET_HEADROOM;

/// What an MQTT packet takes beside its payload: the fixed header, the topic and
/// the packet id, with room to spare.
const PACKET_HEADROOM: usize = 4 * 1024;

/// The wire form of `command`, sent as `request_id`: the command's own id when
/// it writes ([`CountersCommand::request_id`]), which the sender passes here. A
/// command that writes carries its target in the envelope.
#[must_use]
pub fn counters_command_to_pb(request_id: &str, command: &CountersCommand) -> pb::CountersCommand {
    let target = command.target().cloned().unwrap_or_default();
    let command = match command {
        CountersCommand::ChainAfter { seq, limit } => {
            pb::counters_command::Command::ChainAfter(pb::ChainAfter {
                seq: *seq,
                limit: *limit,
            })
        }
        CountersCommand::ReplacePart { name, serial, .. } => {
            pb::counters_command::Command::ReplacePart(pb::ReplacePart {
                name: name.clone(),
                serial: serial.clone(),
            })
        }
        CountersCommand::SetBaseline { .. } => {
            pb::counters_command::Command::SetBaseline(pb::SetBaseline {})
        }
        CountersCommand::Restore {
            head,
            first_hash,
            continue_chain_id,
            copy_chain_id,
            ..
        } => pb::counters_command::Command::RestoreTo(pb::RestoreCountersTo {
            head: Some(chain_row_to_pb(head)),
            first_hash: first_hash.clone(),
            continue_chain_id: continue_chain_id.clone(),
            copy_chain_id: copy_chain_id.clone(),
        }),
    };
    pb::CountersCommand {
        request_id: request_id.to_owned(),
        command: Some(command),
        for_chain_id: target.chain_id,
        for_host_id: target.host_id,
    }
}

/// The command `msg` carries, a command that writes taking the message's request
/// id as its own and the envelope's target; `None` when it carries none this
/// build knows, which the robot answers as unsupported.
#[must_use]
pub fn counters_command_from_pb(msg: &pb::CountersCommand) -> Option<CountersCommand> {
    let target = || CountersTarget {
        chain_id: msg.for_chain_id.clone(),
        host_id: msg.for_host_id.clone(),
    };
    match msg.command.as_ref()? {
        pb::counters_command::Command::ChainAfter(chain) => Some(CountersCommand::ChainAfter {
            seq: chain.seq,
            limit: chain.limit,
        }),
        pb::counters_command::Command::ReplacePart(part) => Some(CountersCommand::ReplacePart {
            request_id: msg.request_id.clone(),
            target: target(),
            name: part.name.clone(),
            serial: part.serial.clone(),
        }),
        pb::counters_command::Command::SetBaseline(_) => Some(CountersCommand::SetBaseline {
            request_id: msg.request_id.clone(),
            target: target(),
        }),
        // The command names no robot: the head is taken as the nil robot's, and the
        // robot carrying it out checks the robot its body names.
        pb::counters_command::Command::RestoreTo(restore) => Some(CountersCommand::Restore {
            request_id: msg.request_id.clone(),
            target: target(),
            head: chain_row_from_pb(Uuid::nil(), restore.head.as_ref()?),
            first_hash: restore.first_hash.clone(),
            continue_chain_id: restore.continue_chain_id.clone(),
            copy_chain_id: restore.copy_chain_id.clone(),
        }),
    }
}

/// The robot's answer in `msg`, its rows taken as `robot_id`'s: the robot the
/// channel belongs to, whatever the rows' bodies name.
#[must_use]
pub fn counters_answer_from_pb(robot_id: Uuid, msg: &pb::CountersReply) -> CountersAnswer {
    match pb::CountersOutcome::try_from(msg.outcome) {
        Ok(pb::CountersOutcome::Done) => CountersAnswer::Done {
            rows: msg
                .rows
                .iter()
                .map(|row| chain_row_from_pb(robot_id, row))
                .collect(),
            more: msg.more,
        },
        Ok(pb::CountersOutcome::Unsupported) => CountersAnswer::Unsupported(msg.reason.clone()),
        Ok(pb::CountersOutcome::Refused) => CountersAnswer::Refused(msg.reason.clone()),
        Ok(pb::CountersOutcome::WrongController) => CountersAnswer::WrongController {
            reason: msg.reason.clone(),
            chain_id: msg.chain_id.clone(),
            host_id: msg.host_id.clone(),
        },
        Ok(pb::CountersOutcome::Failed | pb::CountersOutcome::Unspecified) | Err(_) => {
            let reason = if msg.reason.is_empty() {
                format!(
                    "the robot's reply has no outcome it can be read by ({})",
                    msg.outcome
                )
            } else {
                msg.reason.clone()
            };
            CountersAnswer::Failed(reason)
        }
    }
}

/// One row of a robot's report chain as conduit carries it, its body and hash as
/// they came: what a restore sends back to a robot.
fn chain_row_to_pb(row: &RobotCounters) -> pb::CounterChainRow {
    let kind = match row.kind {
        CounterRowKind::Report => pb::CounterRowKind::Report.into(),
        CounterRowKind::PartReplaced => pb::CounterRowKind::PartReplaced.into(),
        CounterRowKind::Baseline => pb::CounterRowKind::Baseline.into(),
        CounterRowKind::Restored => pb::CounterRowKind::Restored.into(),
        CounterRowKind::Other(n) => n,
    };
    pb::CounterChainRow {
        seq: row.seq,
        kind,
        body: row.body.clone(),
        hash: row.hash.clone(),
    }
}

pub(crate) fn chain_row_from_pb(robot_id: Uuid, row: &pb::CounterChainRow) -> RobotCounters {
    let kind = match pb::CounterRowKind::try_from(row.kind) {
        Ok(pb::CounterRowKind::Report) => CounterRowKind::Report,
        Ok(pb::CounterRowKind::PartReplaced) => CounterRowKind::PartReplaced,
        Ok(pb::CounterRowKind::Baseline) => CounterRowKind::Baseline,
        Ok(pb::CounterRowKind::Restored) => CounterRowKind::Restored,
        Ok(pb::CounterRowKind::Unspecified) | Err(_) => CounterRowKind::Other(row.kind),
    };
    RobotCounters {
        robot_id,
        seq: row.seq,
        kind,
        body: row.body.clone(),
        hash: row.hash.clone(),
    }
}

/// How many rows a robot reads from its store to answer a chain request with
/// `limit`: one past what it may send, so it can tell whether more remain.
#[must_use]
pub fn chain_fetch_limit(limit: u32) -> usize {
    rows_allowed(limit) + 1
}

fn rows_allowed(limit: u32) -> usize {
    match usize::try_from(limit) {
        Ok(0) | Err(_) => CHAIN_ROWS_PER_REPLY,
        Ok(n) => n.min(CHAIN_ROWS_PER_REPLY),
    }
}

/// The robot's reply to the chain request `request_id` with `limit`, from the
/// rows after the asked number its store gave, oldest first (read with
/// [`chain_fetch_limit`]). Rows are held back past the limit and past what one
/// reply may encode to ([`CHAIN_REPLY_BYTES`]), and `more` says so.
///
/// A first row that alone is past it is answered as a failure naming it: sent, the
/// reply would be refused on the wire, and the asker would hear nothing at all.
#[must_use]
pub fn chain_reply(
    request_id: String,
    fetched: Vec<pb::CounterChainRow>,
    limit: u32,
) -> pb::CountersReply {
    let allowed = rows_allowed(limit);
    let mut reply = pb::CountersReply {
        request_id,
        outcome: pb::CountersOutcome::Done.into(),
        reason: String::new(),
        rows: Vec::with_capacity(fetched.len().min(allowed)),
        more: true,
        ..Default::default()
    };
    let mut bytes = reply.encoded_len();
    for row in fetched {
        // A repeated message field: its tag, its length, then the row.
        let size = 1 + prost::length_delimiter_len(row.encoded_len()) + row.encoded_len();
        if reply.rows.len() == allowed || bytes + size > CHAIN_REPLY_BYTES {
            if reply.rows.is_empty() {
                let reason = format!(
                    "chain row {} encodes to {size} bytes, past the {CHAIN_REPLY_BYTES} a reply \
                     may carry",
                    row.seq
                );
                return failed_reply(reply.request_id, reason);
            }
            return reply;
        }
        bytes += size;
        reply.rows.push(row);
    }
    reply.more = false;
    reply
}

/// A reply that the robot does not carry the command, or `reason` it cannot.
#[must_use]
pub fn unsupported_reply(request_id: String, reason: impl Into<String>) -> pb::CountersReply {
    pb::CountersReply {
        request_id,
        outcome: pb::CountersOutcome::Unsupported.into(),
        reason: reason.into(),
        ..Default::default()
    }
}

/// A reply that the robot's store failed, `reason` saying how.
#[must_use]
pub fn failed_reply(request_id: String, reason: impl Into<String>) -> pb::CountersReply {
    pb::CountersReply {
        request_id,
        outcome: pb::CountersOutcome::Failed.into(),
        reason: reason.into(),
        ..Default::default()
    }
}

/// A reply that the command cannot be carried out as given, `reason` saying what
/// is wrong with it.
#[must_use]
pub fn refused_reply(request_id: String, reason: impl Into<String>) -> pb::CountersReply {
    pb::CountersReply {
        request_id,
        outcome: pb::CountersOutcome::Refused.into(),
        reason: reason.into(),
        ..Default::default()
    }
}

/// A reply that the command is for another controller than this one, which goes
/// on the chain `chain_id` on the hardware `host_id`: nothing was written.
#[must_use]
pub fn wrong_controller_reply(
    request_id: String,
    reason: impl Into<String>,
    chain_id: String,
    host_id: String,
) -> pb::CountersReply {
    pb::CountersReply {
        request_id,
        outcome: pb::CountersOutcome::WrongController.into(),
        reason: reason.into(),
        chain_id,
        host_id,
        ..Default::default()
    }
}

/// The reply to a command that writes, carried out: the rows it made, oldest first.
/// A few rows at most, so no reply limit is checked as [`chain_reply`] checks it.
#[must_use]
pub fn written_reply(request_id: String, rows: Vec<pb::CounterChainRow>) -> pb::CountersReply {
    pb::CountersReply {
        request_id,
        outcome: pb::CountersOutcome::Done.into(),
        rows,
        ..Default::default()
    }
}

/// How a robot that keeps a chain in memory answers a counters command: the
/// stand-in robots of this crate, which keep none unless a test gives them one.
pub(crate) fn answer_from_rows(
    msg: &pb::CountersCommand,
    chain: Option<&[pb::CounterChainRow]>,
) -> pb::CountersReply {
    let request_id = msg.request_id.clone();
    let Some(chain) = chain else {
        return unsupported_reply(request_id, "this robot keeps no lifetime counters");
    };
    match counters_command_from_pb(msg) {
        Some(CountersCommand::ChainAfter { seq, limit }) => {
            let fetched = chain
                .iter()
                .filter(|row| row.seq > seq)
                .take(chain_fetch_limit(limit))
                .cloned()
                .collect();
            chain_reply(request_id, fetched, limit)
        }
        Some(
            CountersCommand::ReplacePart { .. }
            | CountersCommand::SetBaseline { .. }
            | CountersCommand::Restore { .. },
        ) => unsupported_reply(request_id, "this robot writes no rows to its chain"),
        None => unsupported_reply(request_id, "unknown counters command"),
    }
}

/// Where one counters command's reply goes, and when the place is let go if none
/// came.
type ReplyPlace = (mpsc::Sender<Result<CountersAnswer, AdapterError>>, Instant);

/// The robot's counters replies, handed to the command each answers by request
/// id. Several commands may await their replies at once, so each waits on a
/// channel of its own; a reply no command awaits, one given up on, is dropped.
#[derive(Clone, Default)]
pub(crate) struct CountersReplies(Arc<Mutex<HashMap<String, ReplyPlace>>>);

impl CountersReplies {
    /// The request id `command` goes out under, and where its reply will come: the
    /// command's own id when it writes, else a fresh one. Called before the command
    /// is sent, so a fast reply finds its place.
    pub(crate) fn expect(
        &self,
        command: &CountersCommand,
    ) -> (String, mpsc::Receiver<Result<CountersAnswer, AdapterError>>) {
        let request_id = command
            .request_id()
            .map_or_else(|| Uuid::new_v4().to_string(), str::to_owned);
        let (tx, rx) = mpsc::channel();
        let now = Instant::now();
        let mut waiting = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // Places given up on long ago are let go here rather than kept forever.
        waiting.retain(|_, (_, given_up_at)| *given_up_at > now);
        waiting.insert(request_id.clone(), (tx, now + COUNTERS_REPLY_TIMEOUT));
        (request_id, rx)
    }

    /// Hands the reply in `payload` to the command awaiting it, its rows taken as
    /// `robot_id`'s. A payload that does not decode is dropped.
    pub(crate) fn deliver(&self, robot_id: Uuid, payload: &[u8]) {
        let Ok(reply) = pb::CountersReply::decode(payload) else {
            return;
        };
        let waiting = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&reply.request_id);
        if let Some((tx, _)) = waiting {
            let _ = tx.send(Ok(counters_answer_from_pb(robot_id, &reply)));
        }
    }

    /// Lets go of the place for `request_id`: its command was never sent.
    pub(crate) fn forget(&self, request_id: &str) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(request_id);
    }

    /// Sends `command` by `publish` and returns where its reply will come; a
    /// command `publish` could not send is answered with its error at once.
    pub(crate) fn send(
        &self,
        command: &CountersCommand,
        publish: impl FnOnce(Vec<u8>) -> Result<(), AdapterError>,
    ) -> CountersReceipt {
        let (request_id, rx) = self.expect(command);
        let msg = counters_command_to_pb(&request_id, command);
        match publish(msg.encode_to_vec()) {
            Ok(()) => CountersReceipt::due(rx, Instant::now() + COUNTERS_REPLY_TIMEOUT),
            Err(e) => {
                self.forget(&request_id);
                CountersReceipt::answered(Err(e))
            }
        }
    }
}

#[cfg(test)]
mod tests;
