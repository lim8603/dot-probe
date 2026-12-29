//! The HTTP server entry point, shared by both binaries.
//!
//! Two `[[bin]]` targets call [`run`]:
//!
//! | binary | features | use |
//! |--------|----------|-----|
//! | `solution-serve` | default | the real server; what ships |
//! | `solution-serve-test` | **requires** `test-support` | local E2E, carries the forced-delete routes |
//!
//! They are separate binaries on purpose. If both roles shared one executable,
//! `cargo test` — which builds with the default feature set — would silently
//! overwrite the feature-enabled build, and the next start would come up looking
//! healthy with the forced-delete routes missing. `required-features` on
//! `solution-serve-test` means a default build skips that target entirely, so the
//! two can never clobber each other. The guard is structural rather than a
//! warning in a README, because a warning only works on someone who is already
//! suspicious.

use anyhow::Context as _;

use crate::app::{AppState, build_router};
use crate::config::{AuthConfig, MapConfig, OtaConfig};
use crate::{connect_and_migrate, ensure_bootstrap_accounts};

/// Apply pending migrations, then serve the REST API until shutdown.
///
/// # Errors
///
/// Returns an error when required configuration is missing or invalid, the
/// database is unreachable, the bind address is taken, or the server itself
/// fails.
pub async fn run() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    probe_tls::check_client_role(probe_tls::ROLE_SOLUTION);

    // A build carrying the test-only forced-delete routes must announce itself.
    // Normally this is `solution-serve-test` and the line is expected; seeing it
    // from `solution-serve` means that deployment has no single-live protection,
    // no deletion audit trail and no organization reference guard.
    #[cfg(feature = "test-support")]
    tracing::warn!(
        "built with `test-support`: forced-delete routes are mounted at \
         /api/v1/test-support/* — THIS BUILD MUST NOT BE DEPLOYED"
    );

    let database_url = std::env::var("DATABASE_URL").context(
        "DATABASE_URL must be set (e.g. postgresql://probe:probe@localhost:5432/probe_solution)",
    )?;
    let bind_addr = std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_owned());

    let ota = OtaConfig::from_env().context("invalid OTA configuration")?;
    let auth = AuthConfig::from_env().context("invalid auth configuration")?;

    let pool = connect_and_migrate(&database_url)
        .await
        .context("failed to connect / migrate")?;
    ensure_bootstrap_accounts(&pool)
        .await
        .context("failed to seed bootstrap accounts")?;

    let maps = MapConfig::from_env();

    // Publish jobs only advance while the process that owns them is alive
    // (ADR-028 §7). Whatever a previous run left mid-render will never move
    // again, so close it out now instead of letting a wizard poll it forever.
    match crate::entities::map_versions::fail_orphaned_jobs(&pool).await {
        Ok(0) => {}
        Ok(closed) => tracing::warn!(closed, "closed background publishes orphaned by a restart"),
        Err(err) => tracing::error!(%err, "could not close orphaned background publishes"),
    }
    crate::entities::map_versions::sweep_staging(&maps).await;
    tokio::spawn(staging_janitor(maps.clone()));

    let app_pool = pool.clone();
    let signal_pool = pool.clone();
    let installer_pool = pool.clone();
    let stop_pool = pool.clone();
    let clock_pool = pool.clone();
    let delivery_pool = pool.clone();
    let counters_pool = pool.clone();
    let moves_pool = pool.clone();
    // The agent connection carries this server's id on every call; read it before any.
    crate::entities::settings::server_identity(&pool)
        .await
        .context("this server has no id (the `server.id` setting)")?;
    let app = build_router(AppState {
        pool,
        ota,
        auth,
        maps,
        agents: crate::entities::agent_discovery::CandidateStore::new(),
    });
    // Serve the console's static build alongside the API when configured
    // (ADR-059: gateway-less, `/api` same-origin). Inert unless PROBE_CONSOLE_DIR
    // is set, so dev (vite) and API-only deployments are unaffected.
    let app = mount_console(app);

    // The surface agents push health into and pull releases from. It is on **a
    // different port from axum** — see the `agent_reporting` module docs.
    serve_agent_grpc(app_pool)?;

    // The surface the Fleet passes update-ready signals over. **Yet another port,
    // separate from the agent surface** — its audience is the Fleet, not the agent.
    serve_fleet_grpc(signal_pool)?;

    // The worker that picks those signals up and **actually installs**. The
    // handler only writes the ledger (a fire-and-forget signal's ack must not wait
    // on an install); this worker claims `pending` rows and pushes Stage+Install to
    // that robot's host agent.
    tokio::spawn(crate::sw_update_installer::run(installer_pool));

    // Solutions still stopping: ask their fleet again until it lets them go.
    tokio::spawn(crate::solution_stop::run(stop_pool));

    // Every agent host's clock against this one's, once a minute (TASK-194).
    tokio::spawn(crate::clock_watch::run(clock_pool));

    // A live layer a running fleet missed: send it again until the fleet answers.
    tokio::spawn(crate::override_delivery::run(delivery_pool));

    // Each robot's lifetime counters, read from the running fleets and checked
    // against the robot's chain, at once and then every minute.
    tokio::spawn(crate::robot_counters::run(counters_pool));

    // Where payload instances came to be and what use they had, read from the
    // running fleets at once and then every minute.
    tokio::spawn(crate::payload_moves::run(moves_pool));

    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .with_context(|| format!("failed to bind {bind_addr}"))?;
    // connect_info makes the peer address available to the audit-trail
    // `ClientIp` extractor.
    let service = app.into_make_service_with_connect_info::<probe_tls::PeerAddr>();

    // TLS wraps the listener rather than replacing the serve call, so graceful
    // shutdown and connect_info keep working unchanged (ADR-041).
    let transport = probe_tls::server_transport()?;
    // Say the scheme, not just the port — "listening on 8080" leaves the reader
    // to guess which half of ADR-041 they got.
    tracing::info!(url = %format_args!("{}://{bind_addr}", transport.http_scheme()), "Solution server listening");

    match transport {
        probe_tls::ServerTransport::Tls(material) => {
            let config = probe_tls::rustls_server_config(&material)?;
            let listener = probe_tls::TlsListener::from_listener(listener, config)?;
            axum::serve(listener, service)
                .with_graceful_shutdown(shutdown_signal())
                .await
        }
        probe_tls::ServerTransport::Plaintext => {
            axum::serve(listener, service)
                .with_graceful_shutdown(shutdown_signal())
                .await
        }
    }
    .context("server error")?;

    Ok(())
}

/// Mount the console's static build as the router's fallback when
/// `PROBE_CONSOLE_DIR` points at a built `client/dist` (ADR-059: the Solution
/// server serves the console, gateway-less, so `/api` is same-origin). Requests
/// matching neither `/health` nor `/api/v1/*` fall through to [`ServeDir`]; a
/// path with no matching file serves `index.html` so the SPA's own router takes
/// it (client-side routing). Unset = API only — the dev loop where vite serves
/// the console, logged so a deployment that meant to ship the console notices it
/// is off.
fn mount_console(app: axum::Router) -> axum::Router {
    let Ok(dir) = std::env::var("PROBE_CONSOLE_DIR") else {
        tracing::info!("console serving off (PROBE_CONSOLE_DIR unset) — API only");
        return app;
    };
    let dir = std::path::PathBuf::from(dir);
    if !dir.join("index.html").is_file() {
        tracing::warn!(
            dir = %dir.display(),
            "PROBE_CONSOLE_DIR has no index.html — console serving off"
        );
        return app;
    }
    tracing::info!(dir = %dir.display(), "serving console (static, SPA fallback)");
    serve_console(app, &dir)
}

/// For a file that never changes under its name.
const KEPT: &str = "public, max-age=31536000, immutable";

/// What a browser is told of keeping an answer with `status` to a request for the console,
/// one for a file a build names by its content (`of_a_build`) or for anything else.
fn kept_by_a_browser(of_a_build: bool, status: axum::http::StatusCode) -> &'static str {
    let is_the_file = status.is_success() || status == axum::http::StatusCode::NOT_MODIFIED;
    match (of_a_build, is_the_file) {
        (true, true) => KEPT,
        (true, false) => "no-store",
        (false, _) => "no-cache",
    }
}

/// The files of `dir`, and its `index.html` for any other path. A browser that takes gzip is
/// sent the `.gz` the console's build leaves beside a file: the first screen is a third of
/// the size, and nothing is compressed while serving. One without a `.gz` goes out as it is.
///
/// Under `/assets` are the files a build names by their content. A console opened before an
/// update may ask for one that is gone, and is told so. One that is there never changes, and
/// a browser keeps it: the console fetches its screens ahead and opens them from what it
/// kept, also while the network is down. Anything else is asked for anew each time, the index
/// above all, which names the files of today.
fn serve_console(app: axum::Router, dir: &std::path::Path) -> axum::Router {
    use axum::extract::Request;
    use axum::http::{HeaderValue, header};
    use axum::middleware::Next;
    use tower_http::services::{ServeDir, ServeFile};
    let index = ServeFile::new(dir.join("index.html")).precompressed_gzip();
    let assets = ServeDir::new(dir.join("assets")).precompressed_gzip();
    let console = axum::Router::new()
        .nest_service("/assets", assets)
        .fallback_service(ServeDir::new(dir).precompressed_gzip().fallback(index))
        .layer(axum::middleware::from_fn(
            |request: Request, next: Next| async move {
                let of_a_build = request.uri().path().starts_with("/assets/");
                let mut answer = next.run(request).await;
                let keeps = kept_by_a_browser(of_a_build, answer.status());
                let headers = answer.headers_mut();
                headers.insert(header::VARY, HeaderValue::from_static("accept-encoding"));
                headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(keeps));
                answer
            },
        ));
    app.fallback_service(console)
}

/// Open the inbound gRPC surface agents use.
///
/// Two services share it: `AgentReportingService` (health frames in) and
/// `ReleaseDeliveryService` (release bytes out). **One port, because one
/// audience** — both are the agent, both are gated by the same client
/// certificate, and splitting them would mean two ports to open in a site
/// firewall for the same peer.
///
/// Spawned rather than awaited: the HTTP surface is what this process exists
/// for, and a Solution that refuses to start because no agent could have
/// connected yet would be worse than one that serves the console while the
/// reporting port is down.
///
/// **Its own port, not axum's.** `SOLUTION_AGENT_GRPC_ADDR` overrides the
/// default (`0.0.0.0:27420`). TLS follows ADR-041 exactly as the other edges do,
/// and the missing-client-CA warning is loud here because this surface *writes
/// the ledger* and *hands out release artifacts*.
fn serve_agent_grpc(pool: sqlx::PgPool) -> anyhow::Result<()> {
    use probe_proto::agent::agent_reporting_service_server::AgentReportingServiceServer;
    use probe_proto::agent::release_delivery_service_server::ReleaseDeliveryServiceServer;
    use probe_tls::caller::{Callers, admit};
    use tonic::service::interceptor::InterceptedService;

    let addr = std::env::var("SOLUTION_AGENT_GRPC_ADDR")
        .unwrap_or_else(|_| crate::agent_reporting::DEFAULT_REPORTING_ADDR.to_owned());
    let socket: std::net::SocketAddr = addr
        .parse()
        .with_context(|| format!("SOLUTION_AGENT_GRPC_ADDR `{addr}`"))?;

    // Dedicated client CA: this service surface requires client certs when
    // PROBE_TLS_AGENT_CLIENT_CA is set, without pulling the browser-facing HTTP
    // API (same server cert/key, bearer auth) into mTLS.
    let transport = probe_tls::server_transport_with_client_ca(probe_tls::ENV_AGENT_CLIENT_CA)?;
    probe_tls::require_client_ca(
        "SOLUTION_AGENT_GRPC_ADDR",
        socket,
        &transport,
        probe_tls::ENV_AGENT_CLIENT_CA,
    )
    .map_err(anyhow::Error::msg)?;
    let mut builder = tonic::transport::Server::builder();
    if let probe_tls::ServerTransport::Tls(material) = &transport {
        let identity = tonic::transport::Identity::from_pem(&material.cert_pem, &material.key_pem);
        let mut tls = tonic::transport::ServerTlsConfig::new().identity(identity);
        if let Some(ca) = &material.client_ca_pem {
            tls = tls.client_ca_root(tonic::transport::Certificate::from_pem(ca.clone()));
        } else {
            tracing::warn!(
                "the agent surface is served over TLS without {} — anything that trusts our CA \
                 could write host state into the ledger and download release artifacts. Set it \
                 to require client certificates.",
                probe_tls::ENV_AGENT_CLIENT_CA
            );
        }
        builder = builder.tls_config(tls)?;
    }
    tracing::info!(
        url = %format_args!("{}://{addr}", transport.http_scheme()),
        "agent surface (ReportHealth · DownloadRelease) listening"
    );

    let reporting = crate::agent_reporting::AgentReporting::new(pool.clone());
    let delivery = crate::release_delivery::ReleaseDelivery::new(pool);
    tokio::spawn(async move {
        if let Err(e) = builder
            .add_service(InterceptedService::new(
                AgentReportingServiceServer::new(reporting),
                admit(Callers::Agent),
            ))
            .add_service(InterceptedService::new(
                ReleaseDeliveryServiceServer::new(delivery),
                admit(Callers::Agent),
            ))
            .serve(socket)
            .await
        {
            tracing::error!(error = %e, "agent surface stopped");
        }
    });
    Ok(())
}

/// Open the inbound gRPC surface the **Fleet** signals over.
///
/// **Its own port, not the agent surface's.** 27420 is *for the agent* — one
/// client certificate, one audience; the Fleet is a different peer, and mixing
/// them would blur who a certificate on that port speaks for. TLS follows
/// ADR-041 exactly as the agent surface does, and reuses the same trust
/// (ADR-047 §4 — no new trust system): the missing-client-CA warning is loud
/// here too because this surface *writes the ledger*.
///
/// `SOLUTION_FLEET_GRPC_ADDR` overrides the default (`0.0.0.0:27421`). Spawned,
/// not awaited — the same reason as the agent surface.
fn serve_fleet_grpc(pool: sqlx::PgPool) -> anyhow::Result<()> {
    use probe_proto::fleetsignal::fleet_signal_service_server::FleetSignalServiceServer;
    use probe_proto::fleetsignal::fleet_witness_service_server::FleetWitnessServiceServer;
    use probe_tls::caller::{Callers, admit};
    use tonic::service::interceptor::InterceptedService;

    let addr = std::env::var("SOLUTION_FLEET_GRPC_ADDR")
        .unwrap_or_else(|_| crate::fleet_signal::DEFAULT_FLEET_SIGNAL_ADDR.to_owned());
    let socket: std::net::SocketAddr = addr
        .parse()
        .with_context(|| format!("SOLUTION_FLEET_GRPC_ADDR `{addr}`"))?;

    // Dedicated client CA — same as the agent surface: require client certs
    // via PROBE_TLS_AGENT_CLIENT_CA without forcing mTLS on the HTTP API.
    let transport = probe_tls::server_transport_with_client_ca(probe_tls::ENV_AGENT_CLIENT_CA)?;
    probe_tls::require_client_ca(
        "SOLUTION_FLEET_GRPC_ADDR",
        socket,
        &transport,
        probe_tls::ENV_AGENT_CLIENT_CA,
    )
    .map_err(anyhow::Error::msg)?;
    // The witness decides which fleet of a pair is active: over TLS it is served
    // only to client certificates, or a caller without one could hold a pair's
    // lease and keep both fleets standing by.
    let mut witnessed = true;
    let mut builder = tonic::transport::Server::builder();
    if let probe_tls::ServerTransport::Tls(material) = &transport {
        let identity = tonic::transport::Identity::from_pem(&material.cert_pem, &material.key_pem);
        let mut tls = tonic::transport::ServerTlsConfig::new().identity(identity);
        if let Some(ca) = &material.client_ca_pem {
            tls = tls.client_ca_root(tonic::transport::Certificate::from_pem(ca.clone()));
        } else {
            tracing::warn!(
                "the fleet-signal surface is served over TLS without {} — anything that trusts \
                 our CA could record update-ready signals in the ledger. Set it to require \
                 client certificates.",
                probe_tls::ENV_AGENT_CLIENT_CA
            );
            tracing::error!(
                "the fleet pair witness is not served: it needs {} over TLS — the fleets of a \
                 replicated pair stay standing by until it is set",
                probe_tls::ENV_AGENT_CLIENT_CA
            );
            witnessed = false;
        }
        builder = builder.tls_config(tls)?;
    }
    tracing::info!(
        url = %format_args!("{}://{addr}", transport.http_scheme()),
        witness = witnessed,
        "fleet-signal surface (RobotReadyForUpdate, fleet pair witness) listening"
    );

    let witness = witnessed.then(|| {
        InterceptedService::new(
            FleetWitnessServiceServer::new(crate::fleet_witness::FleetWitness::new(pool.clone())),
            admit(Callers::Fleet),
        )
    });
    let signal = crate::fleet_signal::FleetSignal::new(pool);
    tokio::spawn(async move {
        if let Err(e) = builder
            .add_service(InterceptedService::new(
                FleetSignalServiceServer::new(signal),
                admit(Callers::Fleet),
            ))
            .add_optional_service(witness)
            .serve(socket)
            .await
        {
            tracing::error!(error = %e, "fleet-signal surface stopped");
        }
    });
    Ok(())
}

/// Periodically reclaim staged uploads nobody published (ADR-028 §7).
///
/// Staging is reachable only through the `import_id` a publish request carries,
/// so an abandoned wizard leaves a file with no owner. The sweep runs hourly;
/// the TTL, not the interval, decides what is abandoned.
async fn staging_janitor(maps: MapConfig) {
    let mut ticker = tokio::time::interval(std::time::Duration::from_hours(1));
    ticker.tick().await; // the first tick fires immediately; startup already swept
    loop {
        ticker.tick().await;
        crate::entities::map_versions::sweep_staging(&maps).await;
    }
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutdown signal received");
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    /// What a browser gets for `path`: the encoding, the content type and the body.
    async fn get(app: &axum::Router, path: &str, takes: &str) -> (Option<String>, String, String) {
        let request = Request::get(path)
            .header(header::ACCEPT_ENCODING, takes)
            .body(Body::empty())
            .unwrap();
        let answer = app.clone().oneshot(request).await.unwrap();
        assert_eq!(answer.status(), StatusCode::OK, "{path}");
        let said = |name| {
            let value = answer.headers().get(name)?;
            Some(value.to_str().unwrap().to_owned())
        };
        let encoding = said(header::CONTENT_ENCODING);
        let kind = said(header::CONTENT_TYPE).unwrap_or_default();
        let body = answer.into_body().collect().await.unwrap().to_bytes();
        (encoding, kind, String::from_utf8(body.to_vec()).unwrap())
    }

    /// A cache on the way must not hand one browser's encoding to another. A build's file that
    /// is gone is said to be gone: the index in its place would be run as a script.
    #[tokio::test]
    async fn the_console_says_what_its_answer_depends_on_and_what_is_gone() {
        let dir = std::env::temp_dir().join(format!("probe-console-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("assets")).unwrap();
        for name in ["index.html", "assets/app.js", "assets/app.js.gz"] {
            std::fs::write(dir.join(name), name).unwrap();
        }
        let app = serve_console(axum::Router::new(), &dir);
        for (path, status) in [
            ("/assets/app.js", StatusCode::OK),
            ("/fleet/alarms", StatusCode::OK),
            ("/assets/of-an-older-build.js", StatusCode::NOT_FOUND),
        ] {
            for takes in ["gzip", "identity"] {
                let request = Request::get(path)
                    .header(header::ACCEPT_ENCODING, takes)
                    .body(Body::empty())
                    .unwrap();
                let answer = app.clone().oneshot(request).await.unwrap();
                assert_eq!(answer.status(), status, "{path}");
                let vary = answer.headers().get(header::VARY);
                assert_eq!(vary.unwrap(), "accept-encoding", "{path}");
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A build's file never changes under its name, and is kept without asking again. The index
    /// names today's files, and is asked for each time; that a file is gone is not remembered.
    #[tokio::test]
    async fn a_browser_keeps_what_a_build_names_and_asks_again_for_the_rest() {
        let dir = std::env::temp_dir().join(format!("probe-console-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("assets")).unwrap();
        for name in ["index.html", "favicon.svg", "assets/app-1f2e.js"] {
            std::fs::write(dir.join(name), name).unwrap();
        }
        let app = serve_console(axum::Router::new(), &dir);
        for (path, keeps) in [
            ("/assets/app-1f2e.js", "public, max-age=31536000, immutable"),
            ("/assets/of-an-older-build.js", "no-store"),
            ("/", "no-cache"),
            ("/fleet/alarms", "no-cache"),
            ("/favicon.svg", "no-cache"),
        ] {
            let request = Request::get(path).body(Body::empty()).unwrap();
            let answer = app.clone().oneshot(request).await.unwrap();
            let said = answer.headers().get(header::CACHE_CONTROL);
            let said = said.map(|value| value.to_str().unwrap());
            assert_eq!(said, Some(keeps), "{path}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Only a file itself is kept for good, or that the one kept still stands. A redirect, and
    /// a failure to read a file that is there, pass: kept, they would outlast what caused them.
    #[tokio::test]
    async fn what_is_no_file_of_a_build_is_not_kept() {
        let dir = std::env::temp_dir().join(format!("probe-console-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("assets").join("fonts")).unwrap();
        for name in ["index.html", "assets/app-1f2e.js"] {
            std::fs::write(dir.join(name), name).unwrap();
        }
        let app = serve_console(axum::Router::new(), &dir);
        let ask = async |path: &str, since: Option<&header::HeaderValue>| {
            let mut request = Request::get(path);
            if let Some(since) = since {
                request = request.header(header::IF_MODIFIED_SINCE, since);
            }
            let request = request.body(Body::empty()).unwrap();
            app.clone().oneshot(request).await.unwrap()
        };
        let keeps = |answer: &axum::response::Response| {
            let said = answer.headers()[header::CACHE_CONTROL].to_str().unwrap();
            (answer.status(), said.to_owned())
        };
        let (status, said) = keeps(&ask("/assets/fonts", None).await);
        assert!(status.is_redirection(), "{status}");
        assert_eq!(said, "no-store");

        let file = ask("/assets/app-1f2e.js", None).await;
        let made = file.headers().get(header::LAST_MODIFIED).cloned();
        assert!(made.is_some());
        let again = ask("/assets/app-1f2e.js", made.as_ref()).await;
        assert_eq!(keeps(&again), (StatusCode::NOT_MODIFIED, KEPT.to_owned()));
        for failed in [500, 503, 404, 307] {
            let status = StatusCode::from_u16(failed).unwrap();
            assert_eq!(kept_by_a_browser(true, status), "no-store", "{failed}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The console goes out compressed to a browser that takes it, by the name and type of
    /// the file itself; a file the build left no `.gz` of, and any other client, get it plain.
    #[tokio::test]
    async fn the_console_is_sent_compressed_where_it_can_be() {
        let dir = std::env::temp_dir().join(format!("probe-console-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, content) in [
            ("index.html", "plain index"),
            ("index.html.gz", "small index"),
            ("app.js", "plain app"),
            ("app.js.gz", "small app"),
            ("icon.png", "icon"),
        ] {
            std::fs::write(dir.join(name), content).unwrap();
        }
        let app = serve_console(axum::Router::new(), &dir);

        let gzip = Some("gzip".to_owned());
        let (encoding, kind, body) = get(&app, "/app.js", "gzip, br").await;
        assert_eq!((encoding, body.as_str()), (gzip.clone(), "small app"));
        assert!(kind.contains("javascript"), "{kind}");
        // A screen's own address, which only the console's router knows.
        for path in ["/", "/fleet/alarms"] {
            let (encoding, kind, body) = get(&app, path, "gzip").await;
            assert_eq!(
                (encoding, body.as_str()),
                (gzip.clone(), "small index"),
                "{path}"
            );
            assert!(kind.contains("text/html"), "{kind}");
        }
        for (path, takes, plain) in [
            ("/app.js", "identity", "plain app"),
            ("/fleet/alarms", "identity", "plain index"),
            ("/icon.png", "gzip", "icon"),
        ] {
            let (encoding, _, body) = get(&app, path, takes).await;
            assert_eq!((encoding, body.as_str()), (None, plain), "{path}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
