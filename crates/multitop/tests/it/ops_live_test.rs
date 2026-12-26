//! The Ops view against a LIVE machine: the estate's `host-b`, over ssh.
//!
//! The question the in-memory fake cannot answer: does the view draw what
//! a REAL `mcp_host` says - the machine's tunnel and the stack that
//! declares it, the machine's capacity, the pools' state - over a real
//! session, on the estate's own box?
//!
//! It changes NOTHING on the host: it opens the server's own read-only
//! tools and asks.
//!
//! `#[ignore]`d by default, so the gate never depends on the estate being
//! up. Run it by hand:
//!
//! ```text
//! MULTITOP_LIVE_HOST=198.51.100.8 \
//! MULTITOP_LIVE_USER=admin \
//! MULTITOP_LIVE_MCP='/srv/one/bin/mcp_host --root /srv/one' \
//! MULTITOP_LIVE_SOLVER_MCP='/srv/two/bin/mcp_host --root /srv/two' \
//!   cargo test -p multitop --test it ops_live_test:: -- --ignored --nocapture
//! ```
//!
//! The machine and the commands are the environment's to say: the repo is
//! public and names nobody's network, so there is no default.

use std::time::Duration;

use multitop::config::Server;
use multitop::ops::render::render;
use multitop::ops::{gather, OpsState, Source};

/// How long the session may take to open.
const OPEN_TIMEOUT: Duration = Duration::from_secs(30);
/// The width of a panel in the four-panel layout: the narrowest frame the
/// view draws, and the one an operator actually reads.
const NARROW_COLS: usize = 38;
/// The width of the whole screen when the view has the room.
const WIDE_COLS: usize = 100;

/// What the environment says for `key`; the test cannot run without it.
fn live(key: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| panic!("set {key}: see this file's head"))
}

fn server(host: &str, mcp: &str) -> Server {
    Server {
        host: host.to_string(),
        port: 22,
        user: live("MULTITOP_LIVE_USER"),
        name: std::env::var("MULTITOP_LIVE_NAME").ok(),
        mcp: Some(mcp.to_string()),
        ..Server::blank(multitop::config::Origin::Servers)
    }
}

/// The frame the view draws for `server`, as plain lines, at `cols`.
async fn frame(server: &Server, cols: usize) -> Option<Vec<String>> {
    let source = Source::of(server)?;
    // The tool list is not kept here: this test asks the live server every
    // time, and the cache is proved by the unit tests, not by a live host.
    let store = multitop::mcp::catalogue::Store::nowhere();
    let mut session = match multitop::mcp::spawn::open(server, &source, OPEN_TIMEOUT, &store).await
    {
        Ok(s) => s,
        Err(why) => {
            println!("the session did not open: {why}");
            return None;
        }
    };
    let snapshot = gather(
        &mut session,
        multitop::tasks::ops_poll::now_epoch(),
        multitop::ops::Previous::default(),
    )
    .await;
    let state = OpsState::Ready(Box::new(snapshot));
    let pal = multitop_agent::palette_view::PaletteView::for_theme(&multitop_agent::color::KARE);
    let lines = render(
        &multitop::ops::banner(server),
        &state,
        cols,
        60,
        multitop::tasks::ops_poll::now_epoch(),
        &pal,
    );
    Some(
        lines
            .iter()
            .map(|l| multitop_agent::escape::strip(l))
            .collect(),
    )
}

/// The machine's own server: the tunnel, the capacity and the pools are all
/// drawn, and the tunnel's section is never empty.
#[tokio::test]
#[ignore = "needs the estate"]
async fn the_machine_draws_its_tunnel_and_its_capacity() {
    let host = live("MULTITOP_LIVE_HOST");
    let mcp = live("MULTITOP_LIVE_MCP");
    let Some(f) = frame(&server(&host, &mcp), WIDE_COLS).await else {
        panic!("the machine's server did not answer");
    };
    println!("--- the machine, {WIDE_COLS} columns ---");
    for line in &f {
        println!("{line}");
    }
    if let Some(narrow) = frame(&server(&host, &mcp), NARROW_COLS).await {
        println!("--- the machine, {NARROW_COLS} columns (a panel in the four-panel layout) ---");
        for line in &narrow {
            println!("{line}");
        }
    }
    assert!(
        f.iter().any(|l| l.contains("vpn")),
        "the tunnel's section is drawn one way or the other: {f:?}"
    );
    assert!(
        f.iter().any(|l| l.contains("disk") || l.contains("zfs")),
        "the machine's capacity or its pools: {f:?}"
    );
    // A tunnel that IS drawn names its container, and the stack that
    // declares it when the machine says which stack that is.
    for line in f.iter().filter(|l| l.contains("via")) {
        let name = line.split(" via ").nth(1).unwrap_or_default();
        assert!(!name.is_empty(), "the stack is named: {line}");
    }
}

/// The machine's SECOND instance, whose server owns the tunnel today: the
/// tunnel is drawn, and the stack that declares it is named.
#[tokio::test]
#[ignore = "needs the estate"]
async fn the_second_instance_draws_the_tunnel_with_its_stack() {
    let host = live("MULTITOP_LIVE_HOST");
    let mcp = live("MULTITOP_LIVE_SOLVER_MCP");
    let Some(f) = frame(&server(&host, &mcp), WIDE_COLS).await else {
        println!("the second instance ships no server of its own any more");
        return;
    };
    println!("--- the second instance, {WIDE_COLS} columns ---");
    for line in &f {
        println!("{line}");
    }
    let tunnel = f
        .iter()
        .find(|l| l.contains("via") || l.contains("solver-vpn"))
        .expect("the tunnel is drawn, with the stack that declares it");
    assert!(
        tunnel.contains("solver-vpn"),
        "the tunnel's container is named: {tunnel}"
    );
}
