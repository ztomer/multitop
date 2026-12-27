//! A custom panel's command: when it starts, when it is ended, and what the
//! panel says of both. The clock is tokio's paused one, so nothing waits.

use std::cell::{Cell, RefCell};

use super::*;
use crate::tasks::exec_runner::within;

fn custom(every: Duration) -> CustomCommand {
    CustomCommand {
        line: "nvidia-smi".into(),
        every,
    }
}

/// When each run starts, in milliseconds from the first, over `total`: `runs`
/// are how long each takes and the rest take none.
async fn starts(every: Duration, runs: &[u64], total: Duration) -> Vec<u128> {
    let began = tokio::time::Instant::now();
    let at = RefCell::new(Vec::new());
    let going = Cell::new(false);
    let loop_ = paced(every, |_| {
        assert!(!going.replace(true), "started while the last one runs");
        let took = runs.get(at.borrow().len()).copied().unwrap_or(0);
        at.borrow_mut().push(began.elapsed().as_millis());
        let going = &going;
        async move {
            tokio::time::sleep(Duration::from_millis(took)).await;
            going.set(false);
            None
        }
    });
    let _ = tokio::time::timeout(total, loop_).await;
    at.into_inner()
}

/// **ONE START AN INTERVAL.** A minute at the default is 30 starts; the old
/// fixed 250 ms made 240 of them.
#[tokio::test(start_paused = true)]
async fn the_command_starts_once_an_interval() {
    let minute = Duration::from_millis(59_999);
    let every = crate::config::PANEL_INTERVAL;
    let at = starts(every, &[], minute).await;
    assert_eq!(at.len(), 30, "{at:?}");
    assert!(at.windows(2).all(|w| w[1] - w[0] == 2_000), "{at:?}");
}

/// A run longer than the interval puts the next start off, and the starts it
/// missed are not made up for.
#[tokio::test(start_paused = true)]
async fn a_slow_command_is_waited_for_and_not_caught_up() {
    let at = starts(Duration::from_secs(2), &[0, 5_000], Duration::from_secs(12)).await;
    assert_eq!(at, [0, 2_000, 7_000, 9_000, 11_000]);
}

/// Says when it is dropped: the stand-in for the agent's process, whose drop
/// is what ends it.
struct Ends<'a>(&'a Cell<bool>);
impl Drop for Ends<'_> {
    fn drop(&mut self) {
        self.0.set(true);
    }
}

/// **A HUNG COMMAND IS ENDED**, the panel says so, and the next one starts
/// only when the stopped one has had its time to go.
#[tokio::test(start_paused = true)]
async fn a_hung_command_is_ended_and_the_panel_says_so() {
    let began = tokio::time::Instant::now();
    let ended = Cell::new(false);
    let said = RefCell::new(Vec::new());
    let loop_ = paced(Duration::from_secs(2), |stopped| {
        let seconds = began.elapsed().as_secs();
        let first = said.borrow().is_empty();
        said.borrow_mut().push((
            seconds,
            header(
                &custom(Duration::from_secs(2)),
                "gpu-01",
                stopped.as_deref(),
            ),
        ));
        let ended = &ended;
        async move {
            let run = async {
                let _process = Ends(ended);
                if first {
                    std::future::pending::<()>().await;
                }
            };
            within(LEAST_DEADLINE, run).await.err()
        }
    });
    let _ = tokio::time::timeout(Duration::from_secs(36), loop_).await;
    assert!(ended.get(), "the hung run was not ended");
    assert_eq!(
        said.into_inner(),
        [
            (0, "nvidia-smi on gpu-01 · every 2 s".to_string()),
            (
                35,
                "nvidia-smi on gpu-01 · every 2 s · \u{26A0} last run: no end in 30 s, stopped"
                    .to_string()
            ),
        ]
    );
}

/// **A SHORT INTERVAL IS REPORTED** and kept; the default says nothing.
#[test]
fn a_short_interval_is_reported_and_kept() {
    let opened = |every| {
        let mut app = App::new(vec![Server {
            host: "gpu-01".into(),
            custom_command: Some(custom(every)),
            ..Server::blank(crate::config::Origin::Servers)
        }]);
        open_custom(&mut app, 0);
        assert_eq!(app.panels[0].mode, Mode::Fetch);
        assert_eq!(app.panels[0].server.custom_command, Some(custom(every)));
        let said = app.host_notices(0);
        said.iter()
            .map(|&at| app.notices.all()[at].text.clone())
            .collect::<Vec<_>>()
    };
    let notes = opened(Duration::from_millis(250));
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].contains("interval_s = 0.25 starts this command up to 240 times a minute"),
        "{notes:?}"
    );
    assert_eq!(opened(SHORT_PANEL_INTERVAL), Vec::<String>::new());
}
