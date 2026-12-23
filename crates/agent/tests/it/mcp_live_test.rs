// A test crate: the restriction lints are policy for production code and
// exempt for test code (clippy.toml).
#![cfg(test)]

//! `mcp_tools::Live`, the real machine behind the MCP tools: each probe runs
//! for real and reads the shape it promises. Nothing here changes the machine.

#[cfg(target_os = "macos")]
use multitop_agent::launchd_live::label_of;
use multitop_agent::mcp_tools::{Live, System};

/// This process started before now and after this file was written, and a
/// PID nothing has is left out rather than given a time.
#[test]
fn started_names_each_running_pid_and_no_other() {
    let me = std::process::id();
    let started = Live::default().started(&[me, 0x7fff_fff0]);
    if !cfg!(target_os = "macos") {
        multitop_testassert::assert_empty!(started);
        return;
    }
    assert_eq!(started.len(), 1, "{started:?}");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let at = u64::try_from(started[&me]).unwrap();
    // 2026-12-22T00:00:00Z.
    assert!(
        (1_797_897_600..=now).contains(&at),
        "{at} is not before {now}"
    );
}

#[test]
fn launchctl_list_is_there_exactly_where_launchd_is() {
    let listed = Live::new().launchctl_list();
    assert_eq!(listed.is_some(), cfg!(target_os = "macos"), "{listed:?}");
}

#[test]
fn no_home_means_no_agents() {
    multitop_testassert::assert_empty!(Live::with_home(None).agent_labels());
    let missing = std::env::temp_dir().join("multitop-no-such-home-for-mcp-live-test");
    multitop_testassert::assert_empty!(Live::with_home(Some(missing)).agent_labels());
}

#[cfg(target_os = "macos")]
#[test]
fn agent_labels_read_each_plist_label_in_name_order() {
    // The subject is plists on disk, so they are written; one folder, removed
    // with the guard.
    let home = tempfile::tempdir().unwrap();
    let agents = home.path().join("Library/LaunchAgents");
    std::fs::create_dir_all(&agents).unwrap();
    let plist = |label: &str| {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict>{label}</dict></plist>\n"
        )
    };
    std::fs::write(
        agents.join("b.plist"),
        plist("<key>Label</key><string>dev.b</string>"),
    )
    .unwrap();
    std::fs::write(
        agents.join("a.plist"),
        plist("<key>Label</key><string>dev.a</string>"),
    )
    .unwrap();
    std::fs::write(agents.join("stub.plist"), plist("")).unwrap();
    std::fs::write(agents.join("notes.txt"), "not a plist").unwrap();
    let labels = Live::with_home(Some(home.path().to_path_buf())).agent_labels();
    assert_eq!(labels, ["dev.a", "dev.b"]);
}

/// A label that is no name is no job. `plutil` printed `true`, and `1` for a
/// list of one, for these: launchd takes neither for a label, so the section
/// must not list a job called "1".
#[cfg(target_os = "macos")]
#[test]
fn a_label_that_is_no_name_is_no_job() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agent.plist");
    for label in ["<true/>", "<array><string>a</string></array>", "<dict/>"] {
        let text = format!("<plist version=\"1.0\"><dict><key>Label</key>{label}</dict></plist>");
        std::fs::write(&path, text).unwrap();
        assert_eq!(label_of(&path), None, "{label}");
    }
}

/// Each kind of property list gives the label `plutil -extract Label raw`
/// gave for the same bytes (macOS 27.3, 2026-12-22); where that printed
/// nothing or refused the file, there is no label.
#[cfg(target_os = "macos")]
#[test]
fn every_kind_of_property_list_gives_the_label_plutil_gives() {
    const BINARY: &[u8] = b"bplist00\xd1\x01\x02ULabelZdev.binary\x08\x0b\x11\0\0\0\0\0\0\x01\x01\0\0\0\0\0\0\0\x03\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x1c";
    let xml = |body: &str| {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>{body}</dict></plist>\n"
        )
        .into_bytes()
    };
    let string = |label: &str| xml(&format!("<key>Label</key><string>{label}</string>"));
    let cut = b"<plist version=\"1.0\"><dict><key>Label</key><string>dev.cut</string>".to_vec();
    let array = b"<plist version=\"1.0\"><array><string>x</string></array></plist>".to_vec();
    let bom = [b"\xef\xbb\xbf".to_vec(), string("dev.bom")].concat();
    let comment = xml("<!-- a --><key>Label</key><!-- b --><string>dev.comment</string>");
    let cases: Vec<(&str, Vec<u8>, Option<&str>)> = vec![
        ("xml", string("dev.xml"), Some("dev.xml")),
        ("binary", BINARY.to_vec(), Some("dev.binary")),
        ("entity", string("dev.a&amp;b"), Some("dev.a&b")),
        ("cdata", string("<![CDATA[dev.cdata]]>"), Some("dev.cdata")),
        ("comment", comment, Some("dev.comment")),
        ("byte order mark", bom, Some("dev.bom")),
        ("spaces", string("  dev.space  "), Some("dev.space")),
        (
            "number",
            xml("<key>Label</key><integer>7</integer>"),
            Some("7"),
        ),
        (
            "old text",
            b"{ Label = \"dev.ascii\"; }".to_vec(),
            Some("dev.ascii"),
        ),
        ("empty file", Vec::new(), None),
        ("no label", xml(""), None),
        ("empty label", string(""), None),
        ("cut short", cut, None),
        ("not a dictionary", array, None),
        ("not a property list", b"garbage".to_vec(), None),
    ];
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agent.plist");
    let mut wrong = Vec::new();
    for (kind, bytes, label) in cases {
        std::fs::write(&path, bytes).unwrap();
        let got = label_of(&path);
        if got.as_deref() != label {
            wrong.push(format!("{kind}: {got:?}, plutil {label:?}"));
        }
    }
    multitop_testassert::assert_empty!(wrong);
}
