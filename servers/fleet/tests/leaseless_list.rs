//! The synchronous list of a fleet that holds no lease and whose database is, or was,
//! kept for a pair: settled before the first commit, then kept in step (ADR-081).
//!
//! `ALTER SYSTEM` changes the whole database server, so nothing here runs against a real
//! one. The database is a stand-in that speaks enough of the Postgres protocol to answer
//! the queries these paths send, says which it was sent and in what order, and refuses
//! every other, the first migration's included.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use probe_fleet_interface::pair_settings::LeaselessDb;
use probe_fleet_server::ledger::{self, Ledger, LedgerError};
use probe_fleet_server::replication::{self, LeaselessList, Protection, SyncGuard};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;

/// The first query a migration sends.
const MIGRATION: &str = "SELECT current_database()";
const EMPTIED: &str = "ALTER SYSTEM SET synchronous_standby_names = ''";

const TEXT: u32 = 25;
const INT8: u32 = 20;
const BOOL: u32 = 16;

/// The stand-in database as it stands, and what it was asked to run.
#[derive(Default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a fact of the database a test sets by itself"
)]
struct Db {
    names: String,
    attached: i64,
    streaming: bool,
    /// It is a standby itself.
    recovering: bool,
    refuses_alter: bool,
    /// Takes connections and answers nothing; one that met this stays mute.
    silent: bool,
    connections: usize,
    ran: Vec<String>,
}

/// One query's answer: the column types and the row, or a refusal.
type Answer = Result<(Vec<u32>, Vec<Option<Vec<u8>>>), &'static str>;

impl Db {
    fn answer(&mut self, sql: &str) -> Answer {
        let flag = |on: bool| Some(vec![u8::from(on)]);
        if sql.contains("sync_state = 'sync'") {
            let synchronous = self.streaming && !self.names.is_empty();
            Ok((vec![BOOL], vec![flag(synchronous)]))
        } else if sql.contains("pg_is_in_recovery()") {
            let walfile = (!self.recovering).then(|| b"000000010000000000000001".to_vec());
            Ok((vec![BOOL, TEXT], vec![flag(self.recovering), walfile]))
        } else if sql.contains("current_setting('synchronous_standby_names')") {
            Ok((
                vec![TEXT, INT8, BOOL],
                vec![
                    Some(self.names.clone().into_bytes()),
                    Some(self.attached.to_be_bytes().to_vec()),
                    flag(self.streaming),
                ],
            ))
        } else if let Some(set) = sql.strip_prefix("ALTER SYSTEM SET synchronous_standby_names = ")
        {
            if self.refuses_alter {
                return Err("permission denied to set parameter");
            }
            set.trim_matches('\'').clone_into(&mut self.names);
            Ok((vec![], vec![]))
        } else if sql.contains("pg_reload_conf()") {
            Ok((vec![BOOL], vec![flag(true)]))
        } else {
            Err("the stand-in does not run this")
        }
    }

    /// The columns a statement is described by, which changes nothing.
    fn columns(sql: &str) -> Vec<u32> {
        let mut unchanged = Self::default();
        unchanged.answer(sql).map_or(vec![], |(columns, _)| columns)
    }
}

#[derive(Clone, Default)]
struct StandIn(Arc<Mutex<Db>>);

impl StandIn {
    fn db(&self) -> MutexGuard<'_, Db> {
        self.0.lock().unwrap()
    }

    fn at(names: &str, attached: i64, streaming: bool) -> Self {
        let stand_in = Self::default();
        *stand_in.db() = Db {
            names: names.to_owned(),
            attached,
            streaming,
            ..Db::default()
        };
        stand_in
    }

    /// Serves it on a free port for the rest of the test; returns its URL.
    async fn serve(&self) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let stand_in = self.clone();
        tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                stand_in.db().connections += 1;
                tokio::spawn(stand_in.clone().converse(socket));
            }
        });
        format!("postgresql://probe:probe@127.0.0.1:{port}/stand_in?sslmode=disable")
    }

    async fn converse(self, mut socket: TcpStream) {
        let _ = self.talk(&mut socket).await;
        // Mute, or gone: the socket stays open until the other side closes it.
        let _ = socket.read_to_end(&mut Vec::new()).await;
    }

    async fn talk(&self, socket: &mut TcpStream) -> std::io::Result<()> {
        let length = socket.read_u32().await?;
        let mut startup = vec![0; length as usize - 4];
        socket.read_exact(&mut startup).await?;
        let mut out = Vec::new();
        message(&mut out, b'R', &0_u32.to_be_bytes());
        message(&mut out, b'Z', b"I");
        let mut statements: HashMap<String, String> = HashMap::new();
        let mut bound = String::new();
        let mut failed = false;
        loop {
            if self.db().silent {
                return Ok(());
            }
            socket.write_all(&out).await?;
            out.clear();
            // Answers go out together, once the other side waits for them.
            loop {
                let kind = socket.read_u8().await?;
                let length = socket.read_u32().await?;
                let mut body = vec![0; length as usize - 4];
                socket.read_exact(&mut body).await?;
                match kind {
                    b'S' => {
                        failed = false;
                        message(&mut out, b'Z', b"I");
                        break;
                    }
                    _ if failed => {}
                    b'P' => {
                        let (name, rest) = text(&body);
                        statements.insert(name, text(rest).0);
                        message(&mut out, b'1', b"");
                    }
                    b'D' => {
                        let columns = Db::columns(&statements[&text(&body[1..]).0]);
                        message(&mut out, b't', &0_u16.to_be_bytes());
                        describe(&mut out, &columns);
                    }
                    b'B' => {
                        let (_portal, rest) = text(&body);
                        bound.clone_from(&statements[&text(rest).0]);
                        message(&mut out, b'2', b"");
                    }
                    b'E' => {
                        let mut db = self.db();
                        db.ran.push(bound.clone());
                        match db.answer(&bound) {
                            Ok((columns, row)) => {
                                if !columns.is_empty() {
                                    data(&mut out, &row);
                                }
                                message(&mut out, b'C', b"DONE\0");
                            }
                            Err(why) => {
                                failed = true;
                                refuse(&mut out, why);
                            }
                        }
                    }
                    b'C' => message(&mut out, b'3', b""),
                    b'X' => return Ok(()),
                    other => panic!("the stand-in was sent a `{}`", char::from(other)),
                }
            }
        }
    }

    fn ran(&self) -> Vec<String> {
        self.db().ran.clone()
    }

    fn position(&self, sql: &str) -> Option<usize> {
        self.ran().iter().position(|ran| ran == sql)
    }

    /// Waits until the database stands as `want` says.
    async fn until(&self, what: &str, want: impl Fn(&Db) -> bool) {
        let met = async {
            while !want(&self.db()) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        let met = tokio::time::timeout(Duration::from_secs(30), met).await;
        assert!(met.is_ok(), "{what}: never; it ran {:?}", self.ran());
    }
}

fn message(out: &mut Vec<u8>, kind: u8, body: &[u8]) {
    out.push(kind);
    out.extend(u32::try_from(body.len() + 4).unwrap().to_be_bytes());
    out.extend(body);
}

/// A row's columns by type, or that the statement returns none.
fn describe(out: &mut Vec<u8>, columns: &[u32]) {
    if columns.is_empty() {
        return message(out, b'n', b"");
    }
    let mut body = u16::try_from(columns.len()).unwrap().to_be_bytes().to_vec();
    for kind in columns {
        body.extend(b"c\0");
        body.extend([0; 6]);
        body.extend(kind.to_be_bytes());
        body.extend([0; 6]);
        body.extend(1_u16.to_be_bytes());
    }
    message(out, b'T', &body);
}

fn data(out: &mut Vec<u8>, row: &[Option<Vec<u8>>]) {
    let mut body = u16::try_from(row.len()).unwrap().to_be_bytes().to_vec();
    for value in row {
        match value {
            Some(value) => {
                body.extend(u32::try_from(value.len()).unwrap().to_be_bytes());
                body.extend(value);
            }
            None => body.extend((-1_i32).to_be_bytes()),
        }
    }
    message(out, b'D', &body);
}

fn refuse(out: &mut Vec<u8>, why: &str) {
    let body = format!("SERROR\0VERROR\0C42501\0M{why}\0\0");
    message(out, b'E', body.as_bytes());
}

/// The text `bytes` begins with, and what follows it.
fn text(bytes: &[u8]) -> (String, &[u8]) {
    let end = bytes.iter().position(|b| *b == 0).unwrap();
    let text = String::from_utf8(bytes[..end].to_vec()).unwrap();
    (text, &bytes[end + 1..])
}

fn list(db: LeaselessDb) -> LeaselessList<'static> {
    let guard: &'static SyncGuard = Box::leak(Box::new(SyncGuard::from_env_value(None)));
    LeaselessList { guard, db }
}

/// Connects a fleet that settles `list` first. The stand-in never takes a migration.
async fn connect(stand_in: &StandIn, list: Option<LeaselessList<'_>>) -> LedgerError {
    let url = stand_in.serve().await;
    Ledger::connect_in_step(&url, list).await.unwrap_err()
}

#[tokio::test]
async fn a_list_without_its_standby_is_emptied_before_the_first_migration() {
    let stand_in = StandIn::at("*", 0, false);
    let refused = connect(&stand_in, Some(list(LeaselessDb::OfThePair))).await;
    assert!(matches!(refused, LedgerError::Migrate(_)), "{refused}");
    let emptied = stand_in.position(EMPTIED).expect("the list is emptied");
    let reloaded = stand_in.position("SELECT pg_reload_conf()").unwrap();
    let migrated = stand_in.position(MIGRATION).unwrap();
    assert!(
        emptied < reloaded && reloaded < migrated,
        "{:?}",
        stand_in.ran()
    );
}

/// The database that answers only later is the usual one after an outage.
#[tokio::test]
async fn a_list_is_emptied_before_the_first_migration_of_a_ledger_reached_late() {
    let stand_in = StandIn::at("*", 0, false);
    let url = stand_in.serve().await;
    let _ledger = ledger::connect_in_background_retaining(
        url,
        Arc::default(),
        Some(list(LeaselessDb::OfThePair)),
    );
    stand_in
        .until("a migration", |db| db.ran.iter().any(|s| s == MIGRATION))
        .await;
    let emptied = stand_in.position(EMPTIED).expect("the list is emptied");
    assert!(emptied < stand_in.position(MIGRATION).unwrap());
}

/// A person who starts the backup looks for the acknowledged orders there.
#[tokio::test]
async fn a_list_with_its_standby_attached_is_left_at_boot() {
    for streaming in [true, false] {
        let stand_in = StandIn::at("*", 1, streaming);
        let refused = connect(&stand_in, Some(list(LeaselessDb::OfThePair))).await;
        assert!(matches!(refused, LedgerError::Migrate(_)), "{refused}");
        assert_eq!(stand_in.db().names, "*", "streaming: {streaming}");
        assert!(
            stand_in.ran().iter().any(|sql| sql.contains("sync_state")),
            "it looked: {:?}",
            stand_in.ran()
        );
    }
}

#[tokio::test]
async fn a_list_that_cannot_be_emptied_leaves_the_ledger_unreached() {
    for db in [LeaselessDb::OfThePair, LeaselessDb::LeftThePair] {
        let stand_in = StandIn::at("*", 0, false);
        stand_in.db().refuses_alter = true;
        let refused = connect(&stand_in, Some(list(db))).await;
        assert!(matches!(refused, LedgerError::SyncList(_)), "{refused}");
        assert_eq!(
            stand_in.position(MIGRATION),
            None,
            "nothing may commit: {db:?}"
        );
    }
}

#[tokio::test]
async fn a_fleet_that_left_its_pair_empties_the_list_the_pair_set_and_no_other() {
    for (names, left) in [("*", ""), ("FIRST 1 (site)", "FIRST 1 (site)"), ("", "")] {
        // The other host's database may still be attached.
        let stand_in = StandIn::at(names, 1, true);
        let list = list(LeaselessDb::LeftThePair);
        let refused = connect(&stand_in, Some(list)).await;
        assert!(matches!(refused, LedgerError::Migrate(_)), "{refused}");
        assert_eq!(stand_in.db().names, left, "from `{names}`");
        assert_eq!(
            stand_in.position("SELECT pg_reload_conf()").is_some(),
            names != left,
            "from `{names}`"
        );
        assert_eq!(
            *list.guard.watch().borrow(),
            Protection::Unknown,
            "a fleet that runs alone raises no alarm for it"
        );
    }
}

#[tokio::test]
async fn a_fleet_with_no_list_to_settle_sends_nothing_before_its_migrations() {
    let stand_in = StandIn::at("*", 0, false);
    let refused = connect(&stand_in, None).await;
    assert!(matches!(refused, LedgerError::Migrate(_)), "{refused}");
    assert_eq!(stand_in.ran(), [MIGRATION]);
}

/// The database of a backup started by itself: it commits nothing, and the alarm would
/// call it the active one that lost its standby.
#[tokio::test]
async fn a_database_that_is_a_standby_itself_is_left_alone() {
    let stand_in = StandIn::at("*", 0, false);
    stand_in.db().recovering = true;
    let list = list(LeaselessDb::OfThePair);
    let refused = connect(&stand_in, Some(list)).await;
    assert!(matches!(refused, LedgerError::Migrate(_)), "{refused}");
    assert_eq!(stand_in.db().names, "*");
    assert_eq!(*list.guard.watch().borrow(), Protection::Unknown);
}

#[tokio::test]
async fn the_list_follows_the_standby_while_the_fleet_runs() {
    let stand_in = StandIn::at("*", 1, true);
    let url = stand_in.serve().await;
    let guard = list(LeaselessDb::OfThePair).guard;
    let mut protection = guard.watch();
    tokio::spawn(async move { replication::keep_in_step(guard, &url).await });
    let mut stands = async |want: Protection| {
        tokio::time::timeout(Duration::from_secs(10), protection.wait_for(|p| *p == want))
            .await
            .unwrap_or_else(|_| panic!("never {want:?}: {:?}", stand_in.ran()))
            .unwrap();
    };
    stands(Protection::Protected).await;
    assert_eq!(stand_in.db().names, "*");

    {
        let mut db = stand_in.db();
        (db.attached, db.streaming) = (0, false);
    }
    stands(Protection::Unprotected).await;
    assert_eq!(stand_in.db().names, "", "commits go on");

    {
        let mut db = stand_in.db();
        (db.attached, db.streaming) = (1, true);
    }
    stands(Protection::Protected).await;
    assert_eq!(stand_in.db().names, "*", "the standby is waited for again");
}

/// A database that stops answering on an open connection must not keep the look at the
/// list: the commits wait for it.
#[tokio::test]
async fn a_database_that_went_silent_is_reached_again() {
    let stand_in = StandIn::at("*", 1, true);
    let url = stand_in.serve().await;
    let guard = list(LeaselessDb::OfThePair).guard;
    tokio::spawn(async move { replication::keep_in_step(guard, &url).await });
    stand_in
        .until("a first look", |db| !db.ran.is_empty())
        .await;
    let before = {
        let mut db = stand_in.db();
        (db.silent, db.attached, db.streaming) = (true, 0, false);
        db.connections
    };
    stand_in
        .until("another connection", |db| db.connections > before)
        .await;
    stand_in.db().silent = false;
    stand_in
        .until("an emptied list", |db| db.names.is_empty())
        .await;
}
