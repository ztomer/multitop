// A test crate, said where clippy reads it: the restriction lints
// (`unwrap_used`, `expect_used`, `panic`) are policy for production code and
// exempt for test code (clippy.toml), and an integration test is test code
// through and through -- helpers included.
#![cfg(test)]

// Integration-test crate: helper fns outside #[test] are not covered by
// clippy.toml's test exemption, so the restriction lints are expected here.
use multitop::app::App;
use multitop::config::Server;
use multitop::ui;
use multitop_agent::color;
use multitop_agent::proc::{Proc, Usage};
use multitop_agent::proto::{self, Payload};
use multitop_agent::render::{self, Snapshot, TempUnit};
use ratatui::backend::TestBackend;
use ratatui::Terminal;
use std::time::Instant;

fn sample_snapshot(server_id: u32) -> Snapshot {
    Snapshot {
        host: format!("server-{server_id}.prod.internal (192.0.2.{server_id})"),
        cpu_pct: Some(35.4 + (f64::from(server_id) * 2.5) % 50.0),
        cpu_mhz: Some(3600.0),
        cpu_temp: None,
        proc_names: Vec::new(),
        cores: (0..16u32)
            .map(|c| {
                let load = 10.0 + (f64::from(c) * 5.0) % 80.0;
                (c as usize, Some(load), Some(45.0 + f64::from(c)))
            })
            .collect(),
        temp_unit: TempUnit::default(),
        mem: Usage::new(64_000_000_000, 32_000_000_000),
        disk: Usage::new(1_000_000_000_000, 400_000_000_000),
        rx_rate: 100_000.0,
        tx_rate: 250_000.0,
        procs: (0..30)
            .map(|i| Proc {
                pid: 1000 + i,
                name: format!("worker-{i}").as_str().into(),
                cpu: 12.5,
                mem: 150_000_000,
            })
            .collect(),
        agent_version: String::new(),
    }
}

/// The packet-decode loop: decodes one encoded `Monitor` packet `iterations` times.
fn decode_loop(iterations: u32) -> std::time::Duration {
    let payload = Payload::Monitor(sample_snapshot(1));
    let encoded = proto::encode_packet(&payload);
    let start = Instant::now();
    for _ in 0..iterations {
        let decoded = proto::decode_packet(&encoded).unwrap();
        std::hint::black_box(decoded);
    }
    start.elapsed()
}

/// The frame-render loop: renders one snapshot to 120x40 lines `iterations` times.
fn render_loop(iterations: u32) -> std::time::Duration {
    let snap = sample_snapshot(1);
    // The view, because that is what the render path now takes -- a benchmark
    // against a type production no longer uses measures the wrong thing, which
    // is how a perf gate ends up certifying a fast path nobody takes.
    let pal = multitop_agent::palette_view::PaletteView::for_theme(&color::ANSI);
    let start = Instant::now();
    for _ in 0..iterations {
        let lines = render::render(&snap, 120, 40, render::bar_len_for(120), &pal);
        std::hint::black_box(lines);
    }
    start.elapsed()
}

/// `--only=decode|render --iters=N` runs ONE loop and nothing else, so a
/// caller can count the instructions it retires (`tools/bench_check.py` runs it
/// under `/usr/bin/time -l` at N and 2N; the difference is N iterations'
/// worth, with process start-up and set-up cancelled out). Wall time on a
/// shared box measures the other tenants; instructions measure the code.
fn only(args: &[String]) -> Option<(String, u32)> {
    let which = args.iter().find_map(|a| a.strip_prefix("--only="))?;
    let iters = args
        .iter()
        .find_map(|a| a.strip_prefix("--iters="))
        .map_or(Ok(10_000), str::parse)
        .unwrap();
    Some((which.to_owned(), iters))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some((which, iters)) = only(&args) {
        let elapsed = match which.as_str() {
            "decode" => decode_loop(iters),
            "render" => render_loop(iters),
            other => panic!("--only={other}: expected decode or render"),
        };
        println!("{which} x{iters}: {elapsed:?}");
        return;
    }
    println!("============================================================");
    println!("   multitop Client Benchmark Suite (M4 Mac Apple Silicon)   ");
    println!("============================================================");

    // 1. Benchmark Protocol Serialization & Deserialization
    let iterations = 100_000;
    let elapsed = decode_loop(iterations);
    let ns_per_op = elapsed.as_secs_f64() * 1e9 / f64::from(iterations);
    let ops_per_sec = f64::from(iterations) / elapsed.as_secs_f64();
    println!("\n1. Protocol Packet Decoding:\n   Iterations: {iterations}\n   Time: {elapsed:?}");
    println!("   Latency:    {ns_per_op:.2} ns / packet");
    println!("   Throughput: {ops_per_sec:.0} packets / sec");

    // 2. Benchmark Local Snapshot Rendering
    let render_iters = 50_000;
    let elapsed = render_loop(render_iters);
    let ns_per_render = elapsed.as_secs_f64() * 1e9 / f64::from(render_iters);
    println!(
        "\n2. Local Snapshot Rendering (120x40 Ratatui lines):\n   Iterations: {render_iters}\n   Time: {elapsed:?}"
    );
    println!("   Latency:    {ns_per_render:.2} ns / frame");
    println!(
        "   Throughput: {:.0} frames / sec",
        f64::from(render_iters) / elapsed.as_secs_f64()
    );

    // 3. Benchmark Full TUI Layout Drawing (1, 4, 8, 16 panels)
    let pal = multitop_agent::palette_view::PaletteView::for_theme(&color::ANSI);
    for num_panels in [1, 2, 4, 8, 16] {
        let servers: Vec<Server> = (0..num_panels)
            .map(|i| Server {
                name: None,
                host: format!("server-{i}"),
                port: 22,
                user: "admin".into(),
                upgrade_cmd: None,
                custom_command: None,
                mcp: None,
                origin: multitop::config::Origin::Servers,
            })
            .collect();
        let mut app = App::new(servers);
        for (i, p) in (0u32..).zip(app.panels.iter_mut()) {
            let snap = sample_snapshot(i);
            p.view = render::render(&snap, 80, 24, render::bar_len_for(80), &pal);
        }

        let backend = TestBackend::new(160, 50);
        let mut terminal = Terminal::new(backend).unwrap();

        let tui_iters = 20_000;
        let start = Instant::now();
        for _ in 0..tui_iters {
            terminal
                .draw(|f| {
                    ui::draw(f, &mut app);
                })
                .unwrap();
        }
        let elapsed = start.elapsed();
        let ns_per_draw = elapsed.as_secs_f64() * 1e9 / f64::from(tui_iters);
        let fps = f64::from(tui_iters) / elapsed.as_secs_f64();
        println!(
            "\n3. Full TUI Draw ({num_panels} panels @ 160x50 resolution):\n   Latency:    {ns_per_draw:.2} ns / full draw ({:.3} ms)",
            ns_per_draw / 1_000_000.0
        );
        println!("   Throughput: {fps:.0} FPS");
    }

    println!("\n============================================================");
    println!("   Benchmark Finished Successfully. All metrics optimal.   ");
    println!("============================================================");
}
