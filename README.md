# multitop — multi-server TUI dashboard

SSH into multiple servers and watch a compact real-time system monitor
for each one, side by side in a single terminal. Written in Rust
([ratatui](https://ratatui.rs) + tokio).

Self-deploys a tiny static agent binary to each host on first connect —
zero setup on the remote side. Also monitors the local machine, runs
upgrade commands across servers with power-loss detection, and includes
a Docker container view. Works on macOS (Apple Silicon) and Linux; Windows
x86_64 and aarch64 builds exist as best effort (see below).

<img width="1902" height="1232" alt="image" src="https://github.com/user-attachments/assets/d145f190-03b3-49e3-8fa7-1501e1aa73a7" />


## Installation

### Homebrew (macOS Apple Silicon & Linux)

```bash
brew tap ztomer/tap
brew install multitop
```

### Windows (best effort, untested)

Each GitHub release carries `multitop-windows-x86_64.exe` and
`multitop-windows-aarch64.exe` (Windows on ARM), each built by CI on a Windows
runner of its own architecture. **Windows builds are best effort and untested**: CI builds
them and checks that they answer `--version`, and nobody runs them against a
host before a release. A Windows build monitors remote Linux hosts over the
`ssh` that ships with Windows (OpenSSH); it does not sample the Windows
machine itself, shares no SSH connections (Windows OpenSSH has no
`ControlMaster`), and has no signal-driven diagnostic dump. 32-bit Windows
is not supported and does not build.

### From source

```bash
./install.sh    # builds (./build.sh) and installs to $(brew --prefix)/bin
multitop
```

## Quick start

```bash
# This machine, as a top replacement: no SSH, no config file:
multitop --local-only

# The same from the repo, without installing:
./build.sh
./multitop --local-only
```

### Your own servers

The addresses here are examples; put in your own.

```bash
# Servers named on the command line (config.toml is not read):
multitop --remote 198.51.100.5,198.51.100.6

# This machine beside them:
multitop --local --remote 198.51.100.5

# Or keep them in a config file (~/.config/multitop/config.toml):
mkdir -p ~/.config/multitop
cp config.example.toml ~/.config/multitop/config.toml
# uncomment the server in it, put in your own, then:
multitop
```

### The Ops view as a job

```bash
# Run the Ops poll as a job, and install the launchd agent that runs it.
# The agent paces ITSELF by the cadence the estate publishes, so the
# installed job carries no interval at all:
multitop --ops-poll        # one pass: gather what is due, keep the answer
multitop --ops-agent       # the agent: pass, wait the published cadence, again
./tools/install_ops_poller.sh

# Print the Ops frame for one host, uncoloured: the lines the Ops view
# draws, from this client's own answers. The other client's parity check
# reads it:
multitop --ops-frame gallery
```

## What you see

Each panel shows:

- **Hostname/IP** — cyan header center-aligned dynamically on window resize
- **CPU** — per-core bars, with each core's temperature where the processor has a sensor for it and
  the whole processor's on a line of its own (`TMP`), when the panel is wide enough, otherwise one
  aggregate bar (green < 50 %, yellow 50–80 %, red ≥ 80 %)
- **MEM** — used / total
- **DSK** — root filesystem usage
- **NET** — aggregate up/down across non-loopback interfaces
- **Top processes** — by instantaneous CPU, in two columns on wide panels,
  sized to fill the space available

Additional views accessible via keys:

- **Graphs view** (`G`) — history per pane as braille area graphs: CPU with its
  current core clock, memory, and download and upload on separate graphs sharing
  one scale so the two are comparable by eye. Fed by the stats stream already
  running, so it costs nothing extra on the wire. Time without a sample is left
  empty in its true width; an idle host is a line along the bottom
- **Docker view** (`d`) — container list with CPU/memory usage, sorted by load
- **Update view** (`u`) — per-server update status; press `u` again to run
- **Alerts view** (`H`) — threshold breaches over the last 30 minutes, from the stats stream already running
- **Ops view** (`p`) — what each host's `mcp_host` says that the agent does not
  stream: its health checks' last verdicts, its cron jobs, its containers' health,
  the alerts its cron wrapper logged in the last 24 hours, the machine's tunnel
  (where it exits, whether it leaked, and which stack declares it) and the
  machine's capacity (its CPUs, its memory, its free disk). One line per
  section, and under a section in trouble one line per thing in trouble. A
  machine may run several roots, so every row names the stack it came from —
  the containers are one row per stack, with its count. A remote host needs its
  `mcp` command in its `[[servers]]` entry, and one without says so; give the
  entry a `name` and the panel's banner says the machine's name beside its
  address. This machine needs nothing: with no `mcp` it is served by the
  agent's own `mcp` mode -- cron from your launchd agents
  (`~/Library/LaunchAgents`), containers from whichever daemon your docker
  context names (Colima included); health and alerts show as absent, with the
  reason. **The poll is a job, not a screen:** `multitop --ops-poll` gathers
  the hosts whose answer is due and keeps it beside the config, and
  `tools/install_ops_poller.sh` installs the agent that runs that pass from
  launchd -- and the agent paces ITSELF: it reads the cadence the estate
  publishes with its verdict and waits the rate that cadence implies, so
  the installed job carries no interval at all and a publication that moved
  is followed a cycle later rather than after a reinstall. The view shows
  what the poll found, and asks the estate itself only when the answer is
  older than that. The rate is read, not carried: the server publishes its
  publication cadence with the verdict, and this client samples at half of
  it, so a server that publishes faster than its clients read is a warning
  the client prints rather than a silent aliasing. A cadence the server
  could not read is said, and the rate this client had is kept
- **`multitop --ops-frame <HOST>`** — the Ops frame for one host, printed
  and uncoloured: the same lines the Ops view draws, from this client's
  own answers, so the other client can compare the two renderings
  (`routines parity` reads it). The host is named by the name in its
  `[[servers]]` entry or by its address, and it asks the estate for
  nothing
- **`multitop-agent mcp`** — that same server, on stdio, for any MCP client.
  Register it with Claude Code as this Mac's ops server:
  `claude mcp add --scope user mac -- multitop --agent mcp`
- **Settings screen** (`e`) — servers, their passwords, and the vault
- **Filter** (`/`) — narrow the grid to hosts matching what you type, searching
  whatever the panes are currently showing

The update view is deliberately two presses. The first switches to it and
starts nothing, showing for each server what command would run, when it last
ran and how that went, whether a sudo password is ready, and — for a server
with no `upgrade_cmd` — what to add to the config. Only the second press asks
for confirmation and runs, so you always see what you are about to do first.

The stats stream keeps running underneath the Docker and upgrade views, so
returning with **s** is instant rather than reconnecting. It is also what fills
the graph history, so **G** has a past to draw the moment you press it. That
history is kept in memory only: a restart starts an empty graph, which says how
many samples it has until they fill it.

Stats and Graphs are the only views that survive a restart. Docker, Fetch,
Ops, Alerts and Upgrade need a live task behind them, so panels always reopen in
Stats (or Graphs, if that is where they were) — a restarted Docker view would
otherwise sit on "connecting..." with nothing behind it.

## Notices

What multitop itself has to say — a state file it could not write, a vault that is busy — stands once under the
panels, whatever they show. What is about one host stands in that host's pane, and the result of something done in
Settings on that screen. Each starts with a sign: `✗` an error, `⚠` a warning, `·` for information.

A notice stays until it is read, until a newer one on the same matter takes its place, or until its cause is gone.
Only whole notices are drawn, the most serious first; a row counts the ones that did not fit. **n** lists all of them.

## Keys

| Key | Action |
|-----|--------|
| **ESC** / **Q** / **q** | Quit (terminates every SSH session). With a filter applied, the first **ESC** clears it. **With an upgrade running it asks first**, naming the hosts — **Q** confirms, **ESC** stands down |
| **c** | Sort processes / Docker containers by CPU load |
| **m** | Sort processes / Docker containers by Memory usage |
| **d** | Toggle the Docker view on all panels |
| **s** | Back to live stats |
| **G** | Toggle the graphs view: CPU (with core clock), memory, and download/upload history per pane |
| **u** | Show the update status view; press again to run the updates. **The run is scoped to the filter** — what is on screen is what gets upgraded |
| **f** | Toggle the Fetch view |
| **p** | The Ops view: health, cron, containers, the tunnel, the pools, the disk and alerts from each host's `mcp_host` |
| **e** | Open Settings: servers, passwords, vault |
| **n** | Every notice in full: what it is about, how serious it is and when it was said. Closing the list ends the ones it has shown to their end |
| **/** | Filter the grid. Matches the host and user in every view, plus whatever the panes are showing right now: process names in **Stats** and **Graphs** (every process the host is running, not only the ones its table had room to draw), container names, images and status in **Docker**, the OS/kernel/model card in **Fetch**, check, job and container names and alert subjects (and why a session failed) in **Ops**, the log in **Update**. **Enter** keeps it, **ESC** clears it |
| **1**–**9** | Select a panel |
| **t** | Cycle the active theme |
| **H** | Toggle the alerts view: threshold breaches over the last 30 minutes |
| **y** | Yank — copy the selected panel's SSH target (`user@host`) to the clipboard |
| **z** / **Enter** | Focus the selected panel alone; again (or **ESC**) to unzoom |
| **x** | Kill the top process on the selected host (asks first) |
| **o** | Journal of the top process on the selected host |
| **r** | Renice the top process on the selected host |
| **l** | Tail the syslog on the selected host |
| **+** / **-** | Zoom graphs in / out |
| **:** | Command palette (`yank`, `copy`, …) |
| **?** | Help overlay listing every key |

## The agent

`multitop-agent` is uploaded to each monitored host on first use and cached at
`$HOME/.cache/multitop/agent-<hash>`, keyed by a hash of the binary. A new
release has a new hash, so it is uploaded once and the old one is swept -- a
stale agent is never executed. Run it by hand for what it is:

```bash
multitop-agent --help
```

## Configuration

`~/.config/multitop/config.toml`:

```toml
# How the panel banner draws the host name: "plain" (default) or "wide".
# Wide uses fullwidth Latin glyphs, which most mono terminal fonts do not have
# -- multitop cannot see your font, so this is your call. Toggle with B in
# Settings.
banner_style = "plain"

[[servers]]
host = "198.51.100.5"
port = 22            # optional, default 22
user = ""            # optional
# The machine's name, as you know it ("gallery"). The Ops view's banner says it
# beside the address; without it the banner says the address alone.
# name = "gallery"
# The command runs as the SSH user, so it needs its own `sudo`. Without it apt
# exits 100 with "are you root?" -- the per-host sudo password does not save
# you, because the preamble authenticates sudo and the command then runs
# without it.
# upgrade_cmd = "sudo apt update && sudo apt upgrade -y"
# The Ops view (`p`): the command, run by the host's own shell over the same
# ssh session, that starts its mcp_host. `ssh` passes it as a single argument
# and the host runs `$SHELL -c <command>` -- not interactive, and not a login
# shell, so `~/.profile` and `~/.zprofile` are never read and the PATH they
# add (pipx writes to `~/.local/bin`) is not there. A stateless 2026-07-28
# MCP client speaks to it; it only reads. Nothing listens on the host.
# mcp = "/mnt/fast-nvme/projects/media_server/bin/mcp_host --root /mnt/fast-nvme/projects/media_server"
```

Pass a different path with `--config`.

## Encrypted Sudo Password Vault

Multitop includes an encrypted vault for sudo passwords with biometric unlock:

- **macOS**: Touch ID / Face ID via Secure Enclave (ECIES P-256)
- **Linux**: Fingerprint via fprintd (D-Bus)
- **Fallback**: the vault master password (Argon2id, RFC 9106 second option)

The master password unlocks the vault. It is not a sudo password: each server
has its own, kept inside.

### Features

- **AES-256-GCM** encryption with **Ed25519** signature verification
- **HKDF key separation** — distinct encryption and signing sub-keys
- **Argon2id** key derivation (RFC 9106 second recommended option: 64 MiB, t=3, p=4; an older vault is re-wrapped at it on its next password unlock)
- **No wrong-password delay** — a wrong password is answered at once; the Argon2id cost is the only price of a guess
- **Rollback protection** — monotonic counter stored in OS keychain; rejects replaced/old vault files
- **mlock** — vault key locked in RAM (best-effort on macOS/Linux)
- **Keychain storage** — rollback counter stored in OS keychain (`multitop-vault-rollback`)

### Vault Integration

- **Upgrade flow**: Press `u` to open the update view → press `u` again → if the vault is locked, biometric prompt → fallback to master password → confirm modal → passwords auto-loaded into panels
- **Created on demand**: the first time you save a sudo password, multitop offers to create the vault and asks for a master password. There is nothing to set up in advance.
- **Priority**: Vault passwords take precedence over OS keychain entries

## Configuration and passwords

Press **e** for the full-screen Settings screen: one list of servers with
the password status of each.

| Key | Action |
|-----|--------|
| **Enter** / **E** | Edit this server — host, user, port, upgrade command, password |
| **A** | Add a server |
| **D** | Delete a server (asks first) |
| **I** | Add hosts from `~/.ssh/config` that are not configured yet |
| **R** | Change the vault master password |
| **B** | Banner style — plain, or wide glyphs if your font has them |
| **ESC** / **Q** | Return |

**Every server has its own sudo password**, typed in that server's row. There is
no shared one. A password set for one host is set for that host and no other;
leaving the field empty removes the one already stored — from the vault as well
as from the credential store, so it does not come back on the next unlock. Passwords go to the OS
credential store — macOS Keychain, or the Linux desktop Secret Service — and to
the vault when it is unlocked. Saving the first password offers to create the
vault, over this screen: answering the offer leaves you where you were.

Once a vault exists it is the source of truth, and the credential store is not
consulted to *report* on credentials — only to fall back on if the vault turns
out not to hold a host's password when a run needs it. That keeps a single
upgrade to a single unlock instead of an OS credential dialog followed by the
vault prompt.

Server changes are written to the config file and take effect immediately;
panels are rebuilt without a restart. Only `[[servers]]` is written. A
`[[panels]]` entry is listed here too, and is edited in the config file itself:
**E** and **D** on its row say so. A `[[servers]]`
entry that is not on screen, such as a second local host, stays in the file.

A host given on the command line (`--local`, `--local-only`, `--remote`) is
never written. **E** on its row changes its password and nothing else, and with
`--local-only` or `--remote`, where the file's servers are not read, nothing can
be added, deleted or imported.

Password values are never displayed or written to `config.toml`. A
`sudo_password` key there is not supported — it is plaintext on disk and was
never read. If one is found at startup it is moved into the credential store
and deleted from the file.

## How it works

`multitop` uploads a small static agent binary (~650 KiB) to each server on
first connect, caching it at `~/.cache/multitop/agent-<hash>`. Every later
start is a single SSH round trip that execs the cached copy — nothing is
installed on the server, and there is no runtime dependency on it beyond a
POSIX shell.

The agent samples `/proc` directly and streams compact binary telemetry
packets back over the SSH connection. The client decodes the stream and
renders Ratatui views locally in real-time. Terminal window resizes happen
100% locally in 0 ms without restarting SSH tasks. Connections are
multiplexed (`ControlMaster`), so the Docker and upgrade views reuse the
session the monitor already opened.

Every remote view is told the size of the pane it is drawn into, and lays its
output out for it: a 200-column terminal gets a 198-column pty, so `apt` and
`docker` build their progress bars and tables for the window you are reading
rather than for a fixed eighty. Resizing takes effect on the next run or poll.

When monitoring locally (`--local` or `--local-only`), `multitop` executes
the local agent directly without SSH overhead or network connections.

## Performance

`multitop` is engineered for extreme efficiency, sub-millisecond execution,
sub-kilobyte bandwidth utilization, and zero memory growth over sustained
sessions.

| Metric | Measurement |
|--------|-------------|
| **Remote agent footprint** | ~650 KiB binary / ~2.7 MiB RSS (~316 KiB private) |
| **SSH bootstrap latency** | 142.98 ms |
| **Network bandwidth** | 1.18 KiB/sec per host |
| **Packet decoding** | 1.11 µs / packet (898K packets/sec) |
| **Full TUI draw (4 panels)** | 0.42 ms / draw (2,381 FPS) |
| **Memory drift (5 min)** | 0 bytes |

## Requirements

- **Local**: macOS on Apple Silicon, or Linux (64-bit); Windows x86_64 and aarch64 as
  best effort and untested (see Installation). The latest stable Rust
  (`rust-toolchain.toml` selects it through rustup; no older version is
  built or claimed), `ssh`, and a cross-compilation backend for the agent
  (see below).
- **Remote**: Linux with `/proc`, a POSIX shell, x86-64 or aarch64. No
  package installs. This is the agent's architecture, not the machine you run
  multitop on.

## Building

The agent is a static musl binary for Linux, so building on macOS needs a
cross-compilation backend. `build.sh` picks whichever is available:

```bash
./build.sh                      # auto-detect
./build.sh --backend zigbuild   # cargo-zigbuild + rustup musl targets
./build.sh --backend docker     # pinned rust alpine container
```

For the zigbuild path:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl
cargo install cargo-zigbuild    # requires zig
```

`build.sh` cross-compiles both agents and embeds them in the local binary, so
the result is a single self-contained executable.

## Tests

```bash
cargo test --workspace
```

The test suite covers panel rendering across multiple terminal dimensions, window resizing, docker table parsing/formatting, `/proc` parsing, vault operations (init, unlock, rate limiting, rollback, biometric), and TUI app state transitions across dedicated test files in `tests/`.

## Documentation

| Document | What it is for |
|----------|----------------|
| [DEVELOPMENT.md](DEVELOPMENT.md) | Build, the gate of record, the checker inventory, and the hand-over invariants (`Hello`, agent embedding, signing) |
| [RELEASE.md](RELEASE.md) | Cutting a release, and why there is exactly one release script |
| [docs/roadmap.md](docs/roadmap.md) | The forward-looking backlog: the `--serve` HTTP API and the Android companion that reads it, and the parked post-quantum KEM |
| [docs/detection-record.md](docs/detection-record.md) | Per-defect record since v0.47.0 — what was wrong, why, and what now stops it recurring |

## Design notes

- **Center-aligned headers.** Server headers are dynamically centered within horizontal rule borders on window resize.
- **Adaptive layout & grid scaling.** Automatically switches between 1-column and 2-column panel grids based on terminal size and server count.
- **Per-core CPU & thermal readings.** The renderer shows individual core utilisation and core thermal readings when the panel is wide enough.
- **Instantaneous process CPU.** CPU percentage is differenced from `/proc/<pid>/stat` between samples, so a daemon that is busy *right now* reads correctly.
- **Standalone local monitoring.** Use `--local-only` as a fast local top replacement without requiring SSH or config files.
- **Docker stats read the daemon socket.** The agent takes two one-shot samples 250 ms apart in parallel across containers.
- **Upgrade output stays on screen** until you press **s**, and streams live rather than appearing only when the command exits.
- **Zero-allocation sampling & minimal memory footprint.** The agent reuses internal buffers (`scanned`, `active_pids`, `temp_procs`) across ticks, deallocates platform IPC handles, and defers process string allocations until after sorting and truncation. Memory usage remains constant at < 2.7 MiB RSS (< 320 KiB private) over long-running sessions.
- **Upgrade state machine.** Per-server `UpgradeState` enum (NIL/STARTED/DONE) with power-loss detection via `upgrade_started_at` marker, exit-code-aware completion, and concurrent upgrade locking.
- **Agent cache cleanup.** After each agent upload, stale `agent-*` binaries are removed from `~/.cache/multitop/`, keeping only the current x86_64 and aarch64 builds.
- **Binary protocol.** The agent streams compact `b"MTOP"` packets over SSH — >10× more network efficient than ANSI text streaming. The first packet on every stream is `Hello` (`agent_version` + `proto_version`/`min`) — the client validates `is_valid`/`is_compatible`, rejects duplicate Hello, and the `replace_agent` loop has a circuit-breaker for stale embedded agents (`build.rs` `panic!` for `release` + `tools/check_agent_version.py`).

## Project structure

```
├── build.sh                  # cross-compiles agents, then builds release binary
├── install.sh                # builds, then installs to $(brew --prefix)/bin
├── multitop                  # launcher for target/release/multitop
├── config.example.toml
├── crates/
│   ├── agent/                # multitop-agent - runs on monitored host
│   │   ├── src/{color,consts,docker,fmt,lib,main,monitor,proc,render}.rs
│   │   └── tests/it/         # every integration test, one binary (rss_bound_test.rs alone)
│   ├── multitop/             # local TUI dashboard
│   │   ├── src/{ansi,app,config,consts,lib,main,run,ssh,tasks,ui,vault,mlock,rollback,fprintd,secure_enclave}.rs
│   │   └── tests/it/         # one binary; process-mutating suites beside it
│   └── vault/                # encrypted password vault (separate crate)
│       ├── src/{api,crypto,format,mlock,rollback,fprintd,secure_enclave}.rs
│       └── tests/it/         # one binary
```

## Security

The vault implementation has undergone three rounds of security review. Key properties:

- **No plaintext secrets** in memory after lock — `zeroize` on drop
- **Signature verification before decrypt** — prevents ciphertext malleability
- **Canary in plaintext** — detects wrong password vs corruption
- **Rollback detection** — counter stored in system keychain, survives vault file replacement
- **mlock best-effort** — prevents swapping vault key to disk (logs warning on EPERM/ENOMEM)
- **Secure overwrite** — 3-pass on key rotation (random/zero/random); full-disk encryption recommended for true protection

## License

MIT