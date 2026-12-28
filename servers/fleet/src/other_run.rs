//! Another fleet running on this fleet's ledger, raised as an alarm.
//!
//! A ledger has one fleet that drives robots: a single fleet, or the active one of a
//! pair. Two run on it at once when only one of the two hosts was set to be one of the
//! pair, since a fleet that is not looks at no lease. Both then plan for the same robots
//! and write the same orders, and nothing else tells: each looks well on its own. See
//! ADR-081.
//!
//! Every run notes on its record that it is alive ([`RUN_BEAT`](crate::ledger::RUN_BEAT)).
//! Whether another one does is told by its note moving between two looks at it, so no
//! two clocks are compared.

use std::time::Duration;

use tokio::sync::{mpsc, watch};
use uuid::Uuid;

use crate::fleet_core::FleetAlarmText;
use crate::ledger::{Ledger, OtherRun, RUN_BEAT};
use crate::serve::ServerCommand;

/// Alarm code of a fleet on whose ledger another one runs too.
pub const LEDGER_SHARED_CODE: &str = "fleet_ledger_shared";

/// How often the other runs' records are looked at: long enough for each to have moved.
pub const LOOK_EVERY: Duration = RUN_BEAT.saturating_mul(2);

/// Looks in a row at which another run must have moved to be one that runs, and at which
/// it must have stood still to be gone. The run before this one may note itself once more
/// as it ends.
const LOOKS: u32 = 2;

/// Who the looks so far say runs beside this one.
#[derive(Debug, PartialEq, Eq)]
enum Said {
    /// They do not say yet.
    Unsure,
    /// Nobody.
    Alone,
    /// This run.
    Beside(OtherRun),
}

/// The looks so far at the run that noted itself last.
#[derive(Debug, Default)]
struct Company {
    last: Option<OtherRun>,
    moved: u32,
    still: u32,
}

impl Company {
    /// Takes in a look, and says what they come to with it.
    fn look(&mut self, now: Option<OtherRun>) -> Said {
        let first = self.last.is_none() && self.moved == 0 && self.still == 0;
        if now.is_some() && now != self.last && !first {
            self.moved += 1;
            self.still = 0;
        } else {
            self.still += 1;
            self.moved = 0;
        }
        let said = match &now {
            Some(run) if self.moved >= LOOKS => Said::Beside(run.clone()),
            _ if self.still >= LOOKS => Said::Alone,
            _ => Said::Unsure,
        };
        self.last = now;
        said
    }
}

/// The alarm of `other` running on the ledger of the fleet on `host`.
#[must_use]
pub fn alarm(host: &str, other: &OtherRun) -> FleetAlarmText {
    (
        LEDGER_SHARED_CODE,
        format!(
            "Another fleet, on host {}, runs on the ledger of the fleet on host {host}: both \
             drive the robots — stop one of them, and set both hosts to the same automatic \
             failover",
            other.host
        ),
        crate::fleet_core::alarm_params([
            ("host", host.to_owned()),
            ("other_host", other.host.clone()),
        ]),
    )
}

/// Raise [`LEDGER_SHARED_CODE`] while another run than `epoch` is alive on the ledger
/// `reached` comes to hold, looking every `every`, and clear it once none is.
///
/// Must be called inside a Tokio runtime.
pub fn spawn(
    mut reached: watch::Receiver<Option<Ledger>>,
    epoch: Uuid,
    host: String,
    every: Duration,
    commands: mpsc::Sender<ServerCommand>,
) {
    tokio::spawn(async move {
        let ledger = match reached.wait_for(Option::is_some).await {
            Ok(held) => held.clone(),
            Err(_) => return,
        };
        let Some(ledger) = ledger else { return };
        let mut company = Company::default();
        let mut raised = false;
        loop {
            tokio::time::sleep(every).await;
            let said = match ledger.latest_other_run(epoch).await {
                Ok(now) => company.look(now),
                Err(e) => {
                    tracing::debug!("order ledger: the other runs were not read: {e}");
                    Said::Unsure
                }
            };
            let text = match said {
                Said::Beside(other) if !raised => {
                    let (_, message, params) = alarm(&host, &other);
                    tracing::error!("{message}");
                    Some((message, params))
                }
                Said::Alone if raised => None,
                _ => continue,
            };
            let raising = text.is_some();
            let sent = commands
                .send(ServerCommand::FleetCondition {
                    code: LEDGER_SHARED_CODE,
                    text,
                })
                .await;
            if sent.is_err() {
                return;
            }
            raised = raising;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(at: &str) -> OtherRun {
        OtherRun {
            epoch: Uuid::nil(),
            host: "host-b".to_owned(),
            last_seen_at: at.to_owned(),
        }
    }

    #[test]
    fn a_run_whose_note_keeps_moving_runs_beside_this_one() {
        let mut company = Company::default();
        assert_eq!(
            company.look(Some(seen("1"))),
            Said::Unsure,
            "the first look"
        );
        assert_eq!(
            company.look(Some(seen("2"))),
            Said::Unsure,
            "once may be the last of a run ending"
        );
        assert_eq!(company.look(Some(seen("3"))), Said::Beside(seen("3")));
        assert_eq!(company.look(Some(seen("3"))), Said::Unsure);
        assert_eq!(company.look(Some(seen("3"))), Said::Alone, "gone");
    }

    #[test]
    fn a_run_that_ended_is_no_company() {
        let mut company = Company::default();
        assert_eq!(company.look(Some(seen("1"))), Said::Unsure);
        assert_eq!(company.look(Some(seen("1"))), Said::Alone);
        let mut alone = Company::default();
        assert_eq!(alone.look(None), Said::Unsure);
        assert_eq!(alone.look(None), Said::Alone);
    }
}
