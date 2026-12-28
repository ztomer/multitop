//! Which host an answer is about: its exact name, and whether its link stands.

use super::tests::{hello, live, snap, test_state, HERE, TOKEN};
use super::*;
use axum::body::Body;
use axum::http::Request;
use tower::ServiceExt;

/// The server's `/api/hosts` row for its one host, as it stands.
async fn host_row(live: &SharedState) -> serde_json::Value {
    let mut state = test_state(TOKEN);
    state.live = live.clone();
    state.servers[0].host = "web".into();
    let rows = hosts_of(&state, &*state.live.read().await);
    serde_json::to_value(&rows[0]).unwrap()
}

/// `reachable` follows the link: up from the Hello, down when the session
/// ends however it ended, up again with the next one.
#[tokio::test]
async fn reachable_says_whether_the_link_stands_now() {
    let live = live();
    let says = |row: &serde_json::Value| (row["has_snapshot"] == true, row["reachable"] == true);
    assert_eq!(says(&host_row(&live).await), (false, true), "not tried yet");

    let mut c = Collector::default();
    assert!(!c.take(hello(HERE), &live, "web").await);
    assert!(!c.take(snap("web-01.lan", HERE), &live, "web").await);
    assert_eq!(says(&host_row(&live).await), (true, true));
    c.finish(&[], &live, "web").await;
    assert_eq!(
        says(&host_row(&live).await),
        (true, false),
        "read, then lost"
    );

    let mut c = Collector::default();
    assert!(!c.take(hello(HERE), &live, "web").await);
    assert_eq!(says(&host_row(&live).await), (true, true), "back again");
    c.finish(&["refused".into()], &live, "web").await;
    assert_eq!(says(&host_row(&live).await), (true, false));

    // An agent too old to send a Hello has a link all the same.
    let mut c = Collector::default();
    assert!(!c.take(snap("web", ""), &live, "web").await);
    assert_eq!(says(&host_row(&live).await), (true, true));
}

/// A name that is part of a host's, or that its agent gave it, is another
/// machine's as far as anyone can tell: 404, and never this one's figures.
#[tokio::test]
async fn a_host_is_asked_by_its_exact_name() {
    let mut state = test_state(TOKEN);
    let mut other = state.servers[0].clone();
    other.host = "web".into();
    state.servers.push(other);
    let mut c = Collector::default();
    c.take(snap("machine-7", HERE), &state.live, "test-host")
        .await;
    let ask = async |uri: String| {
        let req = Request::builder()
            .uri(&uri)
            .header("authorization", format!("Bearer {TOKEN}"))
            .body(Body::empty())
            .unwrap();
        let resp = router(state.clone()).oneshot(req).await.unwrap();
        let status = resp.status();
        let body = axum::body::to_bytes(resp.into_body(), 1024 * 1024).await;
        let body: serde_json::Value = serde_json::from_slice(&body.unwrap()).unwrap();
        (status, body["error"].as_str().unwrap_or("").to_string())
    };
    for what in ["snapshot", "history"] {
        let (status, _) = ask(format!("/api/{what}/test-host")).await;
        assert_eq!(status, StatusCode::OK, "{what}");
        for name in ["test", "host", "machine-7", "test-host-2", "TEST-HOST"] {
            let (status, error) = ask(format!("/api/{what}/{name}")).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{what} {name}");
            assert_eq!(error, "no such host", "{what} {name}");
        }
        // A configured one that has no reading says so, whoever else has one.
        let (status, error) = ask(format!("/api/{what}/web")).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{what}");
        assert!(error.ends_with("yet"), "{what}: {error}");
    }
    let raw = router(state.clone());
    let req = Request::builder()
        .uri("/api/mtop")
        .header("authorization", format!("Bearer {TOKEN}"))
        .body(Body::empty())
        .unwrap();
    let body = raw.oneshot(req).await.unwrap().into_body();
    let body = axum::body::to_bytes(body, 1024 * 1024).await.unwrap();
    let rows: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    assert_eq!(rows.len(), 1, "one row a host: {rows:?}");
}

/// What is over is named, the worst first, and only what was measured. Nothing
/// is said to be over on a host whose link is down: `reachable` says that, and
/// its last reading is not of now.
#[tokio::test]
async fn a_row_names_what_is_over_while_the_link_stands() {
    let live = live();
    assert_eq!(host_row(&live).await["over"], serde_json::json!([]));

    let mut c = Collector::default();
    c.take(hello(HERE), &live, "web").await;
    let mut reading = multitop_agent::render::Snapshot {
        cpu_pct: Some(84.0),
        disk: multitop_agent::proc::Usage::new(200, 197),
        ..Default::default()
    };
    let read = |s: &Snapshot| Payload::Monitor(s.clone());
    c.take(read(&reading), &live, "web").await;
    let row = host_row(&live).await;
    assert_eq!(
        row["over"],
        serde_json::json!([
            {"what": "disk", "mount": "/", "pct": 98.5, "limit": 90},
            {"what": "processor", "mount": null, "pct": 84.0, "limit": 80},
        ]),
        "{row}"
    );
    assert_eq!(row["breaching"], true);

    // The processor is not read this time, so nothing is said of it.
    reading.cpu_pct = None;
    c.take(read(&reading), &live, "web").await;
    let row = host_row(&live).await;
    assert_eq!(row["over"].as_array().map(Vec::len), Some(1), "{row}");

    c.finish(&[], &live, "web").await;
    let row = host_row(&live).await;
    assert_eq!(
        (&row["over"], &row["breaching"], &row["reachable"]),
        (&serde_json::json!([]), &false.into(), &false.into()),
        "{row}"
    );
}

/// The count agrees with the rows: a host whose link is down is neither
/// healthy nor over a limit, whatever its last reading was.
#[tokio::test]
async fn a_lost_host_is_counted_as_unreachable() {
    let live = live();
    let mut state = test_state(TOKEN);
    state.live = live.clone();
    state.servers[0].host = "web".into();
    let mut waiting = state.servers[0].clone();
    waiting.host = "db".into();
    state.servers.push(waiting);
    let count = async || {
        let h = health_of(&state, &*state.live.read().await);
        ["healthy", "breaching", "unread", "unreachable"].map(|k| h[k].as_u64())
    };
    let is = |n: [u64; 4]| n.map(Some);

    for (pct, before) in [(10, is([1, 0, 1, 0])), (99, is([0, 1, 1, 0]))] {
        let mut c = Collector::default();
        c.take(hello(HERE), &live, "web").await;
        let reading = Snapshot {
            mem: multitop_agent::proc::Usage::new(100, pct),
            ..Default::default()
        };
        c.take(Payload::Monitor(reading), &live, "web").await;
        assert_eq!(count().await, before, "{pct}%, the link up");
        c.finish(&[], &live, "web").await;
        assert_eq!(count().await, is([0, 0, 2, 1]), "{pct}%, the link lost");
    }
}
