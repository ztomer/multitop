use super::*;

// ===========================================================================
// tasks.rs — the spawn_upgrade streaming paths (integration via local shell)
// ===========================================================================

#[tokio::test]
async fn spawn_upgrade_streams_output_for_local_command() {
    let _g = password_store::lock_for_test_async().await;
    password_store::enable_mock_store();
    password_store::clear_mock_store();
    let server = Server {
        user: "testuser".into(),
        upgrade_cmd: Some("echo hello-from-upgrade".into()),
        ..crate::coverage_e2e::common::local_server("127.0.0.1")
    };
    let (tx, mut rx) = mpsc::channel(128);

    let handle = multitop::tasks::spawn_upgrade(0, 1, server, None, (80, 24), tx);
    let msgs = collect_messages(&mut rx).await;

    // Verify we got output.
    let has_output = msgs
        .iter()
        .any(|m| matches!(m, Msg::AuxLine { line, .. } | Msg::AuxRepaint { line, .. } if line.contains("hello-from-upgrade")));
    assert!(has_output, "upgrade streamed output");

    // Verify we got completion.
    let has_done = msgs.iter().any(|m| matches!(m, Msg::AuxDone { .. }));
    assert!(has_done, "upgrade sent AuxDone");

    handle.abort();
}

#[tokio::test]
async fn spawn_upgrade_no_password_succeeds() {
    let _g = password_store::lock_for_test_async().await;
    password_store::enable_mock_store();
    password_store::clear_mock_store();
    // A simple command that needs no password.
    let server = Server {
        user: "testuser".into(),
        upgrade_cmd: Some("echo no-pw-needed".into()),
        ..crate::coverage_e2e::common::local_server("127.0.0.1")
    };
    let (tx, mut rx) = mpsc::channel(128);

    let handle = multitop::tasks::spawn_upgrade(0, 1, server, None, (80, 24), tx);
    let msgs = collect_messages(&mut rx).await;

    let has_done = msgs.iter().any(|m| matches!(m, Msg::AuxDone { .. }));
    assert!(has_done, "upgrade without password sent AuxDone");

    let has_output = msgs
        .iter()
        .any(|m| matches!(m, Msg::AuxLine { line, .. } | Msg::AuxRepaint { line, .. } if line.contains("no-pw-needed")));
    assert!(has_output, "upgrade streamed output");

    handle.abort();
}

#[tokio::test]
async fn spawn_upgrade_collapses_carriage_returns() {
    let _g = password_store::lock_for_test_async().await;
    password_store::enable_mock_store();
    password_store::clear_mock_store();
    // printf with \r simulates a progress bar rewriting itself.
    let server = Server {
        user: "testuser".into(),
        upgrade_cmd: Some("printf '10%%\\r20%%\\r30%%\\n'".into()),
        ..crate::coverage_e2e::common::local_server("127.0.0.1")
    };
    let (tx, mut rx) = mpsc::channel(128);

    let handle = multitop::tasks::spawn_upgrade(0, 1, server, None, (80, 24), tx);
    let msgs = collect_messages(&mut rx).await;

    // The progress bar collapsed to one line ("30%"), not three.
    let progress_lines: Vec<&str> = msgs
        .iter()
        .filter_map(|m| match m {
            Msg::AuxLine { line, .. } | Msg::AuxRepaint { line, .. } if line.contains('%') => {
                Some(line.as_str())
            }
            _ => None,
        })
        .collect();
    // Since AuxRepaint overwrites previous lines, the last message is the final collapsed state.
    assert_eq!(
        progress_lines.last().copied(),
        Some("30%"),
        "carriage returns collapsed"
    );

    handle.abort();
}

async fn collect_messages(rx: &mut tokio::sync::mpsc::Receiver<Msg>) -> Vec<Msg> {
    let mut msgs = Vec::new();
    // A ceiling, not a sleep: every caller breaks on AuxDone, so this only
    // binds a genuinely hung upgrade. 10s tripped under parallel-suite load
    // on a spawn (agent fork, pty, sudo) that takes 7s alone.
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    while tokio::time::Instant::now() < deadline {
        let remaining = deadline - tokio::time::Instant::now();
        match tokio::time::timeout(remaining, rx.recv()).await {
            Ok(Some(msg)) => {
                let done = matches!(msg, Msg::AuxDone { .. });
                msgs.push(msg);
                if done {
                    break;
                }
            }
            _ => break,
        }
    }
    msgs
}

// ===========================================================================
// password_actions.rs — import, rotate, cycle banner
// ===========================================================================

#[test]
fn password_action_cycle_banner() {
    let _g = isolate_keychain();

    let mut a = App::new(vec![test_server("h1")]);

    let action = PasswordAction::CycleBannerStyle;
    let (tx, _rx) = tokio::sync::mpsc::channel(8);
    let mut tasks = Tasks::new(1);
    apply(action, &mut a, (80, 24), &tx, &mut tasks);

    // Banner style cycled.
    assert!(matches!(
        a.banner_style,
        multitop::layout::BannerStyle::Wide
    ));
}

#[test]
fn password_action_import_ssh_hosts_no_op_when_empty() {
    let _g = isolate_keychain();
    let mut a = App::new(vec![test_server("h1")]);

    // Without a real ~/.ssh/config, import is a no-op (no panic).
    let action = PasswordAction::ImportSshHosts;
    let (tx, _rx) = tokio::sync::mpsc::channel(8);
    let mut tasks = Tasks::new(1);
    apply(action, &mut a, (80, 24), &tx, &mut tasks);
}

// ===========================================================================
// run/spawn.rs and tasks/spawn.rs — what a panel shows when its agent stream
// fails, and the Docker view's opening. The event-loop tests reached these
// only while they ran 2 s of wall clock; these wait on the message itself.
// ===========================================================================

/// Twenty seconds is the deadlock guard, not a wait: each test returns on the
/// first message that answers it.
const ANSWER_GUARD: Duration = Duration::from_secs(20);

async fn first_matching(rx: &mut mpsc::Receiver<Msg>, want: impl Fn(&Msg) -> bool) -> Vec<Msg> {
    let mut seen = Vec::new();
    tokio::time::timeout(ANSWER_GUARD, async {
        while let Some(m) = rx.recv().await {
            let done = want(&m);
            seen.push(m);
            if done {
                return;
            }
        }
    })
    .await
    .expect("the answer arrives inside the guard");
    seen
}

/// A port nothing listens on (loopback: 127.0.0.2 has no route on macOS and
/// times out): ssh fails on connect, prints why on stderr and
/// closes stdout with no handshake. The panel must carry that reason, not the
/// bare fact of a closed stream.
#[tokio::test]
async fn a_monitor_whose_host_refuses_shows_the_reason_in_its_panel() {
    let _g = password_store::lock_for_test_async().await;
    password_store::enable_mock_store();
    password_store::clear_mock_store();
    let server = Server {
        user: "testuser".into(),
        port: 1,
        ..crate::coverage_e2e::common::local_server("::1")
    };
    let (tx, mut rx) = mpsc::channel(128);
    let (_dims_tx, dims_rx) = tokio::sync::watch::channel((80u16, 24u16));
    let task = multitop::run::spawn::spawn_monitor(
        0,
        1,
        7,
        server,
        std::sync::Arc::new(dims_rx),
        multitop_agent::SortBy::Cpu,
        tx,
    );
    let seen = first_matching(
        &mut rx,
        |m| matches!(m, Msg::Frame { lines, .. } if lines.iter().any(|l| l.contains("connect to host ::1 port 1"))),
    )
    .await;
    task.abort();
    let Some(Msg::Frame { panel, epoch, .. }) = seen.last() else {
        panic!("the answer is a frame: {seen:?}");
    };
    assert_eq!((*panel, *epoch), (0, 7), "stamped with its panel and epoch");
}

/// The Docker view opens its aux pane before its first rows arrive, so the
/// panel switches to the table instead of drawing rows into the monitor view.
#[tokio::test]
async fn a_docker_view_opens_its_pane_before_its_rows() {
    let _g = password_store::lock_for_test_async().await;
    password_store::enable_mock_store();
    password_store::clear_mock_store();
    let server = Server {
        user: "testuser".into(),
        ..crate::coverage_e2e::common::local_server("127.0.0.1")
    };
    let (tx, mut rx) = mpsc::channel(128);
    let task =
        multitop::tasks::spawn_docker(3, 5, 1, server, (80, 24), multitop_agent::SortBy::Cpu, tx);
    let seen = first_matching(&mut rx, |m| matches!(m, Msg::Packet { .. })).await;
    task.abort();
    assert!(
        matches!(
            seen.first(),
            Some(Msg::AuxBegin {
                panel: 3,
                gen: 5,
                header: None
            })
        ),
        "AuxBegin first: {seen:?}"
    );
}
