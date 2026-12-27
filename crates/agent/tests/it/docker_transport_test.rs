//! The Docker transport, driven against a fake daemon.
//!
//! `http_get_on` is a hand-rolled HTTP/1.1 client; the parts worth pinning are
//! the ones a real daemon exercises and a unit test of the parsers cannot —
//! chunked vs plain bodies, non-2xx replies, and a socket that is not there.
//! The fake speaks just enough HTTP to answer the two paths the agent asks for.

// A test crate, said where clippy reads it: the restriction lints
// (`unwrap_used`, `expect_used`, `panic`) are policy for production code and
// exempt for test code (clippy.toml), and an integration test is test code
// through and through -- helpers included.
#![cfg(test)]

// Integration-test crate: helper fns outside #[test] are not covered by
// clippy.toml's test exemption, so the restriction lints are expected here.
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use multitop_agent::docker::{
    collect_from, http_get_on, parse_cli_stats, rows_from_cli, rows_from_stats, unread_reason,
    Container, DockerEndpoint, Row, Stats, DEFAULT_SOCKET,
};

/// A unix socket in the temp dir that is removed when the test ends.
struct TempSocket(PathBuf);

/// `sockaddr_un.sun_path` holds 104 bytes on macOS (108 on Linux), its NUL
/// included: a socket path longer than this cannot be bound at all.
const SUN_PATH_MAX: usize = 103;

impl TempSocket {
    fn new(tag: &str) -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let name = format!(
            "multitop-fake-docker-{tag}-{}-{}.sock",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        );
        // The temp dir when the socket fits in it; a deep TMPDIR (a gate's
        // per-step one is ~70 bytes) leaves no room, and bind() refuses the
        // path, so the socket goes to /tmp, whose name always fits.
        let in_tmpdir = std::env::temp_dir().join(&name);
        let path = if in_tmpdir.as_os_str().len() <= SUN_PATH_MAX {
            in_tmpdir
        } else {
            PathBuf::from("/tmp").join(&name)
        };
        let _ = std::fs::remove_file(&path);
        Self(path)
    }
    fn endpoint(&self) -> DockerEndpoint {
        DockerEndpoint::Unix(self.0.to_string_lossy().into_owned())
    }
}

impl Drop for TempSocket {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Serve `n` connections, answering each with `reply(path)`.
fn serve_unix(
    listener: UnixListener,
    n: usize,
    reply: impl Fn(&str) -> Vec<u8> + Send + 'static,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        for _ in 0..n {
            let Ok((mut sock, _)) = listener.accept() else {
                return;
            };
            let mut req = [0u8; 2048];
            let read = sock.read(&mut req).unwrap_or(0);
            let head = String::from_utf8_lossy(&req[..read]).to_string();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_string();
            let _ = sock.write_all(&reply(&path));
            let _ = sock.flush();
        }
    })
}

fn plain_response(body: &str) -> Vec<u8> {
    format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{body}")
        .into_bytes()
}

fn chunked_response(body: &str) -> Vec<u8> {
    let mut out = String::from(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
    );
    // A `write!` into the String cannot fail; the Result is the trait's.
    let _ = write!(out, "{:x}\r\n{body}\r\n0\r\n\r\n", body.len());
    out.into_bytes()
}

const CONTAINERS: &str = r#"[
  {"Id":"aaa111","Names":["/web"],"Status":"Up 3 days","Image":"nginx:latest"},
  {"Id":"bbb222","Names":["/db"],"Status":"Up 1 hour","Image":"postgres:16"}
]"#;

fn stats_json(cpu_total: u64, system_total: u64, used: u64, limit: u64) -> String {
    format!(
        r#"{{"cpu_stats":{{"cpu_usage":{{"total_usage":{cpu_total}}},"system_cpu_usage":{system_total},"online_cpus":4}},
            "memory_stats":{{"usage":{used},"limit":{limit},"stats":{{"inactive_file":0}}}}}}"#
    )
}

// ------------------------------------------------------------------ transport

#[test]
fn a_plain_body_comes_back_whole() {
    let sock = TempSocket::new("plain");
    let listener = UnixListener::bind(&sock.0).unwrap();
    let handle = serve_unix(listener, 1, |_| plain_response(CONTAINERS));

    let body = http_get_on(&sock.endpoint(), "/v1.41/containers/json").unwrap();
    assert_eq!(String::from_utf8(body).unwrap(), CONTAINERS);
    handle.join().unwrap();
}

#[test]
fn a_chunked_body_is_decoded_before_it_is_returned() {
    let sock = TempSocket::new("chunked");
    let listener = UnixListener::bind(&sock.0).unwrap();
    let handle = serve_unix(listener, 1, |_| chunked_response(CONTAINERS));

    let body = http_get_on(&sock.endpoint(), "/v1.41/containers/json").unwrap();
    assert_eq!(String::from_utf8(body).unwrap(), CONTAINERS);
    handle.join().unwrap();
}

#[test]
fn a_non_success_status_is_an_error_rather_than_an_empty_list() {
    // Reading the body of a 404 as JSON would silently produce "no
    // containers", which is indistinguishable from a healthy idle host.
    let sock = TempSocket::new("404");
    let listener = UnixListener::bind(&sock.0).unwrap();
    let handle = serve_unix(listener, 1, |_| {
        b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n{\"message\":\"no such endpoint\"}"
            .to_vec()
    });

    let err = http_get_on(&sock.endpoint(), "/v1.41/containers/json").unwrap_err();
    assert!(
        err.to_string().contains("404"),
        "error should name the status: {err}"
    );
    handle.join().unwrap();
}

#[test]
fn a_reply_with_no_header_terminator_is_an_error() {
    let sock = TempSocket::new("noterm");
    let listener = UnixListener::bind(&sock.0).unwrap();
    let handle = serve_unix(listener, 1, |_| b"HTTP/1.1 200 OK".to_vec());

    assert!(http_get_on(&sock.endpoint(), "/v1.41/containers/json").is_err());
    handle.join().unwrap();
}

#[test]
fn a_socket_that_is_not_there_is_an_error_not_a_hang() {
    let endpoint = DockerEndpoint::Unix("/tmp/multitop-no-such-docker.sock".into());
    assert!(http_get_on(&endpoint, "/v1.41/containers/json").is_err());
}

#[test]
fn a_tcp_endpoint_is_dialled_over_tcp() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = thread::spawn(move || {
        let (mut sock, _) = listener.accept().unwrap();
        let mut req = [0u8; 1024];
        let _ = sock.read(&mut req);
        let _ = sock.write_all(&plain_response(CONTAINERS));
    });

    let endpoint = DockerEndpoint::Tcp(format!("tcp://{addr}"));
    let body = http_get_on(&endpoint, "/v1.41/containers/json").unwrap();
    assert_eq!(String::from_utf8(body).unwrap(), CONTAINERS);
    handle.join().unwrap();
}

#[test]
fn an_unreachable_tcp_endpoint_is_an_error() {
    // Port 1 on loopback refuses rather than accepting.
    let endpoint = DockerEndpoint::Tcp("tcp://127.0.0.1:1".into());
    assert!(http_get_on(&endpoint, "/v1.41/containers/json").is_err());
}

// ------------------------------------------------------------------ endpoint

#[test]
fn docker_host_selects_the_transport() {
    assert_eq!(
        DockerEndpoint::from_docker_host(Some("tcp://192.0.2.1:2375")),
        DockerEndpoint::Tcp("tcp://192.0.2.1:2375".into())
    );
    assert_eq!(
        DockerEndpoint::from_docker_host(Some("unix:///run/user/1000/docker.sock")),
        DockerEndpoint::Unix("/run/user/1000/docker.sock".into())
    );
    // A bare path is taken as a socket, which is what the CLI accepts too.
    assert_eq!(
        DockerEndpoint::from_docker_host(Some("/run/docker.sock")),
        DockerEndpoint::Unix("/run/docker.sock".into())
    );
}

#[test]
fn an_absent_or_empty_docker_host_falls_back_to_the_standard_socket() {
    let default = DockerEndpoint::Unix(DEFAULT_SOCKET.into());
    assert_eq!(DockerEndpoint::from_docker_host(None), default);
    assert_eq!(DockerEndpoint::from_docker_host(Some("")), default);
    assert_eq!(DockerEndpoint::from_docker_host(Some("   ")), default);
    // `unix://` with nothing after it names no socket, so the default stands
    // rather than the agent dialling the empty path.
    assert_eq!(DockerEndpoint::from_docker_host(Some("unix://")), default);
}

// `from_env` read only DOCKER_HOST and so missed Colima, which the docker
// CONTEXT selects. Its replacement, `discover`, is tested over explicit
// inputs in `docker_ops_tests.rs`.

// ---------------------------------------------------------------- collection

#[test]
fn a_full_collection_pass_reports_a_row_per_container() {
    // One list request plus two stats requests per container, twice over
    // (the CPU percentage needs two samples).
    let sock = TempSocket::new("collect");
    let listener = UnixListener::bind(&sock.0).unwrap();
    let served = AtomicUsize::new(0);
    let handle = serve_unix(listener, 5, move |path| {
        if path.contains("/stats") {
            let n = served.fetch_add(1, Ordering::Relaxed) as u64;
            // Later samples report more CPU, so a percentage comes out.
            plain_response(&stats_json(
                1_000_000 * (n + 1),
                10_000_000 * (n + 1),
                128 << 20,
                512 << 20,
            ))
        } else {
            plain_response(CONTAINERS)
        }
    });

    let mut rows = collect_from(&sock.endpoint(), no_cli).unwrap();
    handle.join().unwrap();

    rows.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].name, "db");
    assert_eq!(rows[1].name, "web");
    assert_eq!(rows[1].status, "Up 3 days");
    for r in &rows {
        assert!(
            r.cpu.ends_with('%'),
            "cpu column must be a percentage: {}",
            r.cpu
        );
        assert_eq!(r.mem_bytes, Some(128 << 20));
    }
}

#[test]
fn a_daemon_that_lists_nothing_yields_no_rows_and_asks_for_no_stats() {
    let sock = TempSocket::new("empty");
    let listener = UnixListener::bind(&sock.0).unwrap();
    // Exactly one connection is served: a stats request would block here and
    // the join below would never return.
    let handle = serve_unix(listener, 1, |_| plain_response("[]"));

    assert_eq!(collect_from(&sock.endpoint(), no_cli), Ok(Vec::new()));
    handle.join().unwrap();
}

/// A host without the `docker` command.
fn no_cli(_: &[&str]) -> Option<String> {
    None
}

/// The `docker` command of a host with one container and no stats for it.
fn one_container_cli(args: &[&str]) -> Option<String> {
    (args[0] == "ps").then(|| "web\tUp\tnginx\taaa111\n".to_string())
}

fn missing_socket() -> DockerEndpoint {
    DockerEndpoint::Unix("/tmp/multitop-no-such-docker-collect.sock".into())
}

#[test]
fn an_unreachable_daemon_falls_through_to_the_cli() {
    let rows = collect_from(&missing_socket(), one_container_cli).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "web");
}

#[test]
fn a_host_with_neither_daemon_nor_command_says_why() {
    assert_eq!(
        collect_from(&missing_socket(), no_cli),
        Err("no docker socket".to_string())
    );
}

/// `collect_from` over a daemon that answers its one request with `reply`.
fn collect_answered(
    tag: &str,
    reply: &'static [u8],
    cli: impl Fn(&[&str]) -> Option<String>,
) -> Result<Vec<Row>, String> {
    let sock = TempSocket::new(tag);
    let listener = UnixListener::bind(&sock.0).unwrap();
    let handle = serve_unix(listener, 1, move |_| reply.to_vec());
    let got = collect_from(&sock.endpoint(), cli);
    handle.join().unwrap();
    got
}

#[test]
fn a_daemon_that_gives_no_list_is_a_reason_not_an_empty_list() {
    let failed = b"HTTP/1.1 500 Internal Server Error\r\n\r\n{\"message\":\"no\"}";
    assert_eq!(
        collect_answered("500", failed, no_cli),
        Err("docker said 500".to_string())
    );
    let not_a_list = b"HTTP/1.1 200 OK\r\n\r\n{\"message\":\"starting\"}";
    assert_eq!(
        collect_answered("object", not_a_list, no_cli),
        Err("unclear answer".to_string())
    );
    // Something that is not a daemon at all behind the address.
    assert_eq!(
        collect_answered("no-http", b"220\r\n\r\n", no_cli),
        Err("unclear answer".to_string())
    );
    // The command line is asked then too, as when the daemon did not answer.
    let rows = collect_answered("object-cli", not_a_list, one_container_cli).unwrap();
    assert_eq!(rows.len(), 1);
}

#[test]
fn every_reason_fits_the_sentence_in_a_40_column_terminal() {
    use std::io::{Error, ErrorKind};
    for (kind, why) in [
        (ErrorKind::NotFound, "no docker socket"),
        (ErrorKind::ConnectionRefused, "docker is down"),
        (ErrorKind::PermissionDenied, "access denied"),
        (ErrorKind::TimedOut, "docker timed out"),
        (ErrorKind::WouldBlock, "docker timed out"),
        (ErrorKind::InvalidData, "unclear answer"),
        (ErrorKind::ConnectionReset, "no docker answer"),
    ] {
        assert_eq!(unread_reason(&Error::from(kind)), why, "{kind:?}");
        assert!(why.len() <= 16, "{why}");
    }
}

#[test]
fn a_container_keeps_the_figure_that_was_read_when_the_other_was_not() {
    // One list request, then two stats requests for the one container. The
    // first is refused, so there is no window for a CPU percent; the second
    // still says what memory is in use.
    let sock = TempSocket::new("half");
    let listener = UnixListener::bind(&sock.0).unwrap();
    let asked = AtomicUsize::new(0);
    let handle = serve_unix(listener, 3, move |path| {
        if !path.contains("/stats") {
            plain_response(r#"[{"Id":"aaa","Names":["/web"],"Status":"Up","Image":"n"}]"#)
        } else if asked.fetch_add(1, Ordering::Relaxed) == 0 {
            b"HTTP/1.1 500 Internal Server Error\r\n\r\n".to_vec()
        } else {
            plain_response(&stats_json(1_000_000, 10_000_000, 128 << 20, 512 << 20))
        }
    });
    let rows = collect_from(&sock.endpoint(), no_cli).unwrap();
    handle.join().unwrap();
    assert_eq!((rows[0].cpu.as_str(), rows[0].cpu_pct), ("--", None));
    assert_eq!(rows[0].mem_bytes, Some(128 << 20));
    assert_eq!(rows[0].mem, "128.0MiB/512.0MiB");
}

// ------------------------------------------------------------ row assembly

#[test]
fn a_container_the_stats_pass_missed_still_gets_a_row() {
    let containers = vec![
        Container {
            id: "aaa".into(),
            name: "web".into(),
            status: "Up".into(),
            image: "n".into(),
        },
        Container {
            id: "bbb".into(),
            name: "db".into(),
            status: "Up".into(),
            image: "p".into(),
        },
    ];
    let mut stats = HashMap::new();
    stats.insert(
        "aaa".to_string(),
        Stats {
            cpu_pct: Some(12.34),
            mem_used: Some(100),
            mem_limit: Some(200),
        },
    );

    let rows = rows_from_stats(containers, &stats);
    assert_eq!(rows.len(), 2, "a container with no stats must not vanish");
    assert_eq!(rows[0].cpu, "12.3%");
    assert_eq!(rows[0].mem, "100B/200B");
    // No stats: neither figure was taken, and neither is a zero.
    assert_eq!((rows[1].cpu.as_str(), rows[1].cpu_pct), ("--", None));
    assert_eq!((rows[1].mem.as_str(), rows[1].mem_bytes), ("--", None));
}

#[test]
fn an_unconstrained_container_shows_its_use_alone() {
    let containers = vec![Container {
        id: "aaa".into(),
        name: "web".into(),
        status: "Up".into(),
        image: "n".into(),
    }];
    let mut stats = HashMap::new();
    stats.insert(
        "aaa".to_string(),
        Stats {
            cpu_pct: Some(0.0),
            mem_used: Some(4096),
            mem_limit: None,
        },
    );
    let rows = rows_from_stats(containers, &stats);
    assert_eq!(rows[0].mem, "4.0KiB");
    assert_eq!(rows[0].cpu, "0.0%", "a measured zero stays a zero");
}

#[test]
fn the_cli_fallback_joins_its_two_tables_on_the_container_name() {
    let ps = "web\tUp 3 days\tnginx\taaa111\ndb\tUp 1 hour\tpostgres\tbbb222\n";
    let stats = parse_cli_stats("web\t12.5%\t128MiB / 512MiB\n");

    let rows = rows_from_cli(ps, &stats);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].name, "web");
    assert_eq!(rows[0].cpu, "12.5%");
    assert!((rows[0].cpu_pct.unwrap() - 12.5).abs() < 0.001);
    assert_eq!(rows[0].mem, "128MiB / 512MiB");
    // The command prints memory as text only.
    assert_eq!(rows[0].mem_bytes, None);
    // A container the stats table did not mention keeps its row, not measured.
    assert_eq!(rows[1].name, "db");
    assert_eq!((rows[1].cpu.as_str(), rows[1].cpu_pct), ("--", None));
    assert_eq!((rows[1].mem.as_str(), rows[1].mem_bytes), ("--", None));
}

#[test]
fn a_cli_percentage_that_is_no_number_is_not_measured_and_keeps_its_text() {
    for text in ["--", "n/a", "NaN%"] {
        let stats = parse_cli_stats(&format!("web\t{text}\t128MiB / 512MiB\n"));
        let rows = rows_from_cli("web\tUp\tnginx\taaa\n", &stats);
        assert_eq!((rows[0].cpu.as_str(), rows[0].cpu_pct), (text, None));
    }
}

#[test]
fn an_empty_cli_listing_yields_no_rows() {
    multitop_testassert::assert_empty!(rows_from_cli("", &HashMap::new()));
}
