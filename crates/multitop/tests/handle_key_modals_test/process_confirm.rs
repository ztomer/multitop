//! The per-process confirmation (`x`/`o`/`r`): which process it names, which
//! key fires it, and what the keybar says while it is armed.

use super::*;
use multitop::app::ExecKind;
use multitop_agent::proc::Proc;

fn procs(app: &mut App, list: &[(u32, &str, f64, u64)]) {
    app.panels[0].last_monitor = Some(multitop_agent::proto::Payload::Monitor(
        multitop_agent::render::Snapshot {
            host: "alpha".to_string(),
            procs: list
                .iter()
                .map(|&(pid, name, cpu, mem)| Proc {
                    pid,
                    name: name.into(),
                    cpu,
                    mem,
                })
                .collect(),
            ..Default::default()
        },
    ));
}

fn armed(app: &App) -> Option<(u32, ExecKind)> {
    app.kill_confirm.as_ref().map(|c| (c.pid, c.kind))
}

fn keybar_text(app: &App, width: u16) -> String {
    let theme = app.current_theme();
    multitop::ui::keybar_content(app, &theme, width, multitop::panel::Mode::Monitor)
        .spans
        .iter()
        .map(|s| s.content.as_ref())
        .collect()
}

#[tokio::test]
async fn the_armed_process_is_the_first_of_the_highest_under_the_sort() {
    let _g = isolate().await;
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_config(&dir, &["alpha"]);
    let mut k = Keys::new(1);
    procs(
        &mut app,
        &[
            (1, "low", 10.0, 5),
            (2, "cpu-a", 50.0, 1),
            (3, "cpu-b", 50.0, 9),
            (4, "mem", 1.0, 9),
        ],
    );

    k.press(&mut app, KeyCode::Char('x'));
    assert_eq!(
        armed(&app),
        Some((2, ExecKind::Kill)),
        "cpu: first of the two at 50"
    );
    k.press(&mut app, KeyCode::Esc);

    app.sort = multitop_agent::SortBy::Mem;
    k.press(&mut app, KeyCode::Char('O'));
    assert_eq!(
        armed(&app),
        Some((3, ExecKind::Journal)),
        "mem: first of the two at 9"
    );
    k.press(&mut app, KeyCode::Char('n'));
    assert_eq!(armed(&app), None);
}

#[tokio::test]
async fn nothing_is_armed_without_a_process_table() {
    let _g = isolate().await;
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_config(&dir, &["alpha"]);
    let mut k = Keys::new(1);
    k.press(&mut app, KeyCode::Char('r'));
    assert_eq!(armed(&app), None, "no snapshot");
    procs(&mut app, &[]);
    k.press(&mut app, KeyCode::Char('r'));
    assert_eq!(armed(&app), None, "an empty table");
}

#[tokio::test]
async fn only_the_armed_actions_key_fires_it() {
    let _g = isolate().await;
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_config(&dir, &["alpha"]);
    let mut k = Keys::new(1);
    procs(&mut app, &[(7, "worker", 80.0, 512)]);

    k.press(&mut app, KeyCode::Char('o'));
    assert_eq!(armed(&app), Some((7, ExecKind::Journal)));
    for wrong in ['k', 'x', 'r', 'z'] {
        k.press(&mut app, KeyCode::Char(wrong));
        assert_eq!(
            armed(&app),
            Some((7, ExecKind::Journal)),
            "{wrong} fired a journal"
        );
    }
    k.press(&mut app, KeyCode::Enter);
    assert_eq!(
        armed(&app),
        Some((7, ExecKind::Journal)),
        "Enter is not consent"
    );
    k.press(&mut app, KeyCode::Char('Q'));
    assert_eq!(armed(&app), None);

    k.press(&mut app, KeyCode::Char('R'));
    k.press(&mut app, KeyCode::Char('o'));
    assert_eq!(armed(&app), Some((7, ExecKind::Renice)), "o fired a renice");
    assert!(
        k.started().is_empty(),
        "a wrong key started {:?}",
        k.started()
    );
}

#[tokio::test]
async fn the_keybar_names_the_armed_action_its_target_and_its_key() {
    let _g = isolate().await;
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_config(&dir, &["alpha"]);
    let mut k = Keys::new(1);
    procs(&mut app, &[(42, "worker", 80.0, 512)]);
    for (arm, want) in [
        ('x', "Kill alpha:42:worker[K] kill[Esc] cancel"),
        ('o', "Journal alpha:42:worker[O] journal[Esc] cancel"),
        ('r', "Renice alpha:42:worker[R] renice[Esc] cancel"),
    ] {
        k.press(&mut app, KeyCode::Char(arm));
        let row: String = keybar_text(&app, 200).split_whitespace().collect();
        let want: String = want.split_whitespace().collect();
        assert_eq!(row, want, "after {arm}");
        k.press(&mut app, KeyCode::Esc);
    }
}
