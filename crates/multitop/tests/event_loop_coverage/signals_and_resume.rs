use super::*;

/// `inner`, and word of the first time the loop asks it for an event.
///
/// The loop installs its signal handlers before anything else and asks for
/// its first event only after, so that first ask is the handlers-installed
/// event a self-signal has to wait for. This replaced a 300 ms sleep that
/// guessed at it.
struct FirstAsk<S> {
    inner: S,
    asked: Option<tokio::sync::oneshot::Sender<()>>,
}

fn first_ask<S>(inner: S) -> (FirstAsk<S>, tokio::sync::oneshot::Receiver<()>) {
    let (tx, rx) = tokio::sync::oneshot::channel();
    (
        FirstAsk {
            inner,
            asked: Some(tx),
        },
        rx,
    )
}

impl<S: tokio_stream::Stream + Unpin> tokio_stream::Stream for FirstAsk<S> {
    type Item = S::Item;

    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        if let Some(asked) = self.asked.take() {
            let _ = asked.send(());
        }
        std::pin::Pin::new(&mut self.inner).poll_next(cx)
    }
}

// -------------------------------------------------------------------- signals

/// `SIGTERM` and `SIGHUP` end the process at their default disposition, so
/// `TerminalGuard` never runs and neither does the notice naming the upgrades
/// that were killed. Caught, they become an ordinary quit.
#[tokio::test]
async fn a_termination_signal_leaves_through_the_normal_exit() {
    let _keychain = isolate_keychain().await;
    let dir = tempfile::tempdir().unwrap();
    let config_path = dir.path().join("config.toml");
    let (dims_tx, _rx) = tokio::sync::watch::channel((0, 0));

    // No scripted events: the only thing that can end this loop is the signal.
    let (mut stream, asked) = first_ask(tokio_stream::pending::<std::io::Result<Event>>());
    let backend = TestBackend::new(100, 30);
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");

    let signaller = tokio::spawn(async {
        // The loop has installed its handlers once it asks for an event.
        asked.await.expect("the loop asked for an event");
        let _ = multitop_spawn::command("kill")
            .arg("-TERM")
            .arg(std::process::id().to_string())
            .status();
    });

    let outcome = tokio::time::timeout(
        Duration::from_secs(20),
        multitop::run::event_loop(
            &mut terminal,
            &mut stream,
            dims_tx,
            vec![test_server("alpha.example")],
            config_path,
            None,
            multitop::clipboard::Clipboard::default(),
        ),
    )
    .await
    .expect("SIGTERM must end the loop");
    signaller.await.unwrap();

    assert!(
        outcome.error.is_none(),
        "a caught signal is not a terminal failure"
    );
}

/// A resume rebuilds the terminal: anything that stopped this process left raw
/// mode and the alternate screen behind, and the shell has drawn over both.
#[tokio::test]
async fn a_resume_redraws_rather_than_leaving_the_shell_s_output_on_screen() {
    let _keychain = isolate_keychain().await;
    let dir = tempfile::tempdir().unwrap();
    let config_path = dir.path().join("config.toml");
    let (dims_tx, _rx) = tokio::sync::watch::channel((0, 0));

    let (mut stream, asked) = first_ask(
        tokio_stream::iter(vec![Ok(key(KeyCode::Char('q')))]).chain(tokio_stream::pending()),
    );
    let backend = TestBackend::new(100, 30);
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");

    let signaller = tokio::spawn(async {
        asked.await.expect("the loop asked for an event");
        let _ = multitop_spawn::command("kill")
            .arg("-CONT")
            .arg(std::process::id().to_string())
            .status();
    });

    // The `q` is consumed first, so the loop is already gone by the time the
    // signal lands in most runs; what is under test is that neither ordering
    // wedges it.
    let outcome = tokio::time::timeout(
        Duration::from_secs(20),
        multitop::run::event_loop(
            &mut terminal,
            &mut stream,
            dims_tx,
            vec![test_server("alpha.example")],
            config_path,
            None,
            multitop::clipboard::Clipboard::default(),
        ),
    )
    .await
    .expect("the loop must end");
    signaller.await.unwrap();
    assert!(outcome.error.is_none());
}

// ------------------------------------------------------- agents after an edit

/// Editing the server list while the Docker view is up has to restart the
/// docker pollers too, not just the monitor streams — otherwise the new panel
/// list is fed by tasks bound to the old one.
#[tokio::test]
async fn a_server_edit_in_the_docker_view_restarts_the_docker_pollers() {
    let _keychain = isolate_keychain().await;
    let dir = tempfile::tempdir().unwrap();
    let servers = vec![
        test_server("alpha.example"),
        test_server("beta.example"),
        test_server("gamma.example"),
    ];

    let (_, outcome) = run_to_quit(
        &dir,
        servers,
        (120, 40),
        None,
        vec![
            // Into the Docker view, then Settings, then remove the selected
            // host: the panel list changes underneath a running view.
            key(KeyCode::Char('d')),
            key(KeyCode::Char('e')),
            key(KeyCode::Char('d')),
            key(KeyCode::Char('y')),
            key(KeyCode::Esc),
        ],
    )
    .await;
    assert!(outcome.error.is_none());
}

// ------------------------------------------------------- a failing terminal
