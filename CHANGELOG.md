# Changelog

All notable changes to `monitor`. Format follows
[Keep a Changelog](https://keepachangelog.com/en/1.0.0/).

Entries from v0.34.2 to v0.46.2 are short: they were written from git history on
2026-12-16. Anything older is in git (`git log`), and the per-defect record is
`docs/detection-record.md`.

## Unreleased

## v0.74.0 — Readings that say when they were not taken, one list of notices, a phone page that names what is over its limit, and a closed terminal window that no longer aborts the program _(2026-12-27)_

### Fixed — on Linux another program can no longer cut multitop off from the password store (MON.ZBUSADVISORY)

The library that speaks D-Bus stopped reading at a message with a header field it did not know, so any local program
could end multitop's connection to the system's password store and the fingerprint reader (RUSTSEC-2026-0724). It is
zbus 6.9.0 now, with the password store's library on the same release; 22 packages fewer are in the build. Saved passwords
are found as before, on Linux and on the Mac, where nothing of this is built.

### Fixed — a figure that was not taken shows `--`, never 0 (MON.READINGS)

A container whose stats call failed read `0.0%` and `0B`, a Mac that refused its memory statistics read 0% used, and
a memory or disk that could not be read lost its row without a word. A reading that was not taken is drawn as `--`
now, muted and without a bar, and sorts below a measured zero.

- A container list that could not be read says why (`Containers not read: access denied`) instead of
  `No running containers`. An answer from the daemon that is not a list is asked again of the `docker` command, as
  when the daemon does not answer. A host without docker says `no docker socket`.
- A container without a memory limit shows what it uses, where it showed `-`.
- A container that restarted between the two samples has no CPU percent for that moment, not 0.
- `cpu<50` and `mem<50` no longer find a host whose figure was not read, such a figure costs no health points and
  raises no alert, and it is no sample in the graphs.
- `/api/snapshot` and `/api/mtop` send `null` for it. `/api/health` counts a host with neither processor, memory nor
  disk read as `unread`, not as healthy, and its `health` in `/api/hosts` is `null`.

The agent and multitop speak protocol 7 for this and for the temperatures below; an older agent is replaced at the
first connection, as always.

### Fixed — a notice is said once, and none is lost unread (MON.READINGS)

What multitop has to say was a line in some panel. One about the app stood in every panel, a panel kept four and
dropped the oldest unread, and the Settings screen glued two results of one key into one text. There is one list now.

- A notice about the app stands once, under the panels; one about a host in its pane; the result of something done in
  Settings on that screen, and under the panels when it comes, or is still unread, after that screen has closed.
- **`n`** lists every notice in full, with what it is about, how serious it is and when it was said. Closing the list
  ends the ones it has shown to their end.
- A notice also ends when a newer one on the same matter takes its place or its cause is gone: a state file that can
  be written again ends the error. An unread error only gives way to a newer error on the same matter.
- Each starts with a sign, `✗`, `⚠` or `·`, and the most serious stand first. Where one does not fit whole, a row
  counts it: `✗ 3 more notices  [N] read`.
- Notices no longer push the processor and memory rows out of a pane: the frame is drawn for the rows that are left.
- A low Settings screen keeps the question it asks, the answer to the last key and the row it is about.

### Fixed — time without a sample is a gap in the graphs, not closed up (MON.READINGS)

A sample carries its time now. A lost link, a sleeping laptop and a figure that was not taken used to vanish from `G`
and `H`, and the curve before and after was joined as if nothing had happened.

- A gap is empty columns, one for every 2 s without a sample. A host that measures 0 draws a line of dots along the
  bottom instead, so the two no longer look the same.
- While a link is down the gap grows at the right edge, and the headings say `--` instead of the last figure.
- `H` follows each new sample; it stood still from the moment it was opened. It counts judged samples only.
- `/api/history` keeps its shape, with `null` where a figure was not taken and one row of nulls where a link was lost,
  and has the time of each sample in `at` (Unix milliseconds).

### Fixed — the server answers for the host that was asked, and only that one (MON.READINGS)

- `/api/snapshot/HOST` and `/api/history/HOST` take a host exactly as the config has it. Any other name is a 404 where
  a part of a name, or the name a machine gives itself, was answered with whichever host was found first.
- `/api/mtop` has one row a host, not two.
- `reachable` in `/api/hosts` and `/api/overview` turns `false` when the link is lost. It stayed `true` for ever after
  one reading.

### Changed — the phone names what is over, and shows the hosts first (MON.READINGS)

A host in trouble read `breaching, health 40/100` on the phone, never which of its figures it was, and the
certificate's fingerprint stood above the hosts every time the app was opened.

- A host's row names what is over its limit, the worst first: `db-02: processor 97%, memory 96% and 1 more`. A disk
  has its mount: `web-01: disk (/) 94%`. A server older than this one is still worded as before.
- The hosts stand first. The fingerprint is behind **Pairing details**, in full. Right after a pairing it stands first
  until you say that it is the same.
- `/api/hosts` and `/api/overview` have it as `over`: `what`, `mount`, `pct` and `limit` of each. It is empty for a
  host whose link is down, and so is `breaching` false: its last reading says nothing of now.
- `/api/health` counts such a host as `unread`, no longer as healthy or breaching, and has a new count,
  `unreachable`. The phone's first line says `1 unreachable` where a lost host was counted as healthy.
- One function judges what is over. An alert was sent at 79.6% for a line of 80, where nothing else in the app called
  that over.

### Fixed — a core's temperature is that core's (MON.READINGS)

- On Linux the first sensor of any device was taken for core 0, a disk's too, and then shown for every core without
  one. Only the processor's own driver counts now, and a core is found by its sensor's label.
- A sensor for the whole processor is shown once, as `TMP`. That is what AMD, ARM boards and Macs have: on a Mac each
  core showed the figure of a die that is not its own, or the mean of them all.
- `/api/snapshot` has it as `cpu_temp`.

### Fixed — a low Docker pane shows containers, and a cut memory file is not read (MON.READINGS)

- Two hosts in a 40x12 terminal showed `+4 more` and no container. The table's rules and heading give up their lines
  before a container does.
- A `/proc/meminfo` that ended after its first line read as 100% used. It is not read now, and says `--`.

### Fixed — saving the server list keeps each panel's view (MON.EDITKEEPSVIEW)

Adding, changing or removing a server in Settings put every panel back on Monitor, and moved the selection to
another host when a row above it was removed.

- Every host that is still there keeps its view, and the command behind Docker, Fetch and Ops is started again. A
  changed user, name or upgrade command does not matter; another address is another machine.
- A new host opens in the view the other hosts share, or on Monitor when they differ.
- The selected host stays selected, and a host shown alone stays the one shown.
- The Upgrade view goes back to Monitor: the save stops a running upgrade, and says so, as before.
- `state.toml` is written with the list, not at the next key.

### Fixed — a server and your own panel on one account each come back as you left them (MON.PANELKEY)

Both were saved under the account's name, so the panel's view was written over the server's, and a selected panel
came back as the server. Each panel has a name of its own in `state.toml` now (`[panels]`, `selected_panel`); for
your own panel it carries a hash of the command, never the command. Files of older versions are still read. The old
names (`[views]`, `selected_host`) are written for one release more, so that going back one version works.

### Fixed — closing the terminal window ends multitop instead of crashing it (MON.DROPABORT)

When its window or tmux session was closed, multitop aborted (SIGABRT, a crash report on macOS): the terminal
library shows the cursor on the way out, and reported that failure on the terminal that was gone. multitop now
exits as it does on any other quit.

### Fixed — the repo holds no private network address, and the example config monitors nobody (MON.PUBLICADDRESSES)

The example config, the README, the tests and the benches carried addresses and machine names of a real home
network. They use the addresses reserved for documentation now, and `tools/check_no_private_address.py` refuses a
private IPv4 address in any tracked file, in the commit gate and in CI. Older commits still hold them.

- The example config had three live servers, so a copy of it opened three dead panels. It has one, commented out.
- Its settings for all panels stood under a `[[servers]]` line, where an uncommented `alert_cpu` belonged to that
  server and did nothing. They stand above the servers now.
- The live tests and the ssh benchmark have no default host: they take it from the environment and say which
  variable is missing.

### Fixed — a broken pairing text on the phone gives one plain sentence, and never repeats the text (MON.PUBLICADDRESSES)

A cut or doubled paste was answered with a piece of itself, which could be a piece of the token. The app now says
"The pairing text is cut or has extra text. Copy all of it again." A text cut inside the certificate at some
lengths crashed the app; it gets the same sentence. `multitop --serve` no longer repeats a piece of a hand-written
token either.

### Changed — code under the full-screen view cannot print (MON.PRINTGATE)

A printing macro that ran while multitop held the terminal wrote over the frame, and once the terminal was gone it
ended the program. That was fixed by hand twice. clippy refuses `println!`, `eprintln!` and `dbg!` now in every
library multitop is built from. `--serve`, `--ops-poll`, `--ops-agent` and `--ops-frame`, which print and have no
view, are part of the program itself.

### Changed — the Android check shares the everyday build's libraries (MON.ONEBUILDSET)

The guarded multitop the phone's end-to-end test drives had a cargo profile of its own, and with it a second copy of
all 242 libraries. It is built with the dev profile now, in the same build folder, and is written to
`target/android-e2e/`: 3 units compiled where it was 256, and 0.6 GB less for each checkout. `target/debug/multitop`
stays the plain build, also when the check is stopped halfway. An old `target/e2e/` can be deleted.

## v0.73.0 — Saving servers in Settings leaves panels, hidden rows and command-line hosts alone, and a push builds less _(2026-12-23)_

### Fixed — Settings no longer writes hosts from the command line into the config file (MON.SAVECLIHOSTS)

With `--local`, any save in Settings added `localhost` with port 0 to `[[servers]]`, and the file did not load
at the next start. With `--remote` or `--local-only`, where the file's servers are not read, a save **replaced
the file's `[[servers]]` with the hosts from the command line**. Hosts given on the command line are never
written now. Beside `--local` the file's own servers are added, edited, deleted and imported as before. Edit
on a host from the command line opens on its password, saved where every other password is, and changes nothing
else; what would change the file says that the host came from the command line.

### Fixed — a save keeps the `[[servers]]` entries that are not on screen (MON.SAVEDROPSROWS)

multitop shows one local host, and none on a build that cannot sample its own machine. A second local entry
in the file was left out of the list, and **the next save in Settings deleted it**. The save now compares the
list before and after the edit: an entry that was never on screen, or that was added to the file by hand while
multitop ran, stays as written, comments and place included. In the same function:

- An entry without a `port` is recognised, so its comment and its own keys no longer move to another entry.
- A list written as `servers = [{ host = "..." }]` keeps the keys multitop does not know.
- A file that cannot be read as text is left alone and the save says so; it was replaced by the list alone.

### Fixed — saving a server no longer copies the custom panels into `[[servers]]` (MON.SAVEPANELSASSERVERS)

Adding, editing, deleting or importing a server in Settings wrote every `[[panels]]` entry under
`[[servers]]` as well, without its command, so each custom panel came back at the next start with a plain
host panel beside it. Only `[[servers]]` rows are written now, and `[[panels]]` stays as you wrote it, byte
for byte. **A file this already happened to is not repaired**: a copied entry looks like any other server,
so check `[[servers]]` for hosts you only have under `[[panels]]` and delete those entries.

In the same path:

- Edit and Delete on a `[[panels]]` row say that the row is edited in the config file, and change nothing.
- Editing a server keeps its `name`, which every edit deleted from the file, and keeps its `mcp` and
  `command` working without a restart.
- The last `[[servers]]` entry cannot be deleted while only `[[panels]]` rows are left: such a file does
  not load.
- A new or imported server is listed before the custom panels, where the next start puts it.
- After an edit a custom panel runs its command again; it got a monitor agent instead, and the command of
  a panel that had moved kept running behind another host. Changing the sort (`c`, `m`) started an agent
  on every custom panel too, and now leaves them alone.
- A password in the file (`sudo_password`) or typed for a server stays with that account's server row. A
  custom panel on the same account no longer picks it up, from the list or from the saved passwords, and
  a password moved out of the file no longer reaches another account on the same machine.

### Changed — a push links the fuzz targets only when something they link changed (MON.FUZZBUILDSCOPE)

Every push ran the full sanitizer build of the fuzz targets, about 258 s each and 4.7 h in 30 days. The
push gate now has two steps: `tools/fuzz_check.sh check` compiles the targets on every push, which is
what catches a type that changed under them, and `tools/fuzz_check.sh build` runs when `fuzz/`, a
manifest, the lock, `crates/multitop/build.rs` or the toolchain changed, and at every release. A push
that leaves it out says NOT RUN. `build` on a machine with no cargo-fuzz now fails instead of passing;
with no argument the script does both layers, as before.

### Changed — the bench budgets and the installed binary are judged at a release (MON.RELEASEONLYCHECKS)

`tools/bench_check.py` and `tools/installed_freshness.py` each built a release-grade `multitop` on every
push. They now run on a push with a tag, which `release.sh` makes after it installs, and on a push that
changes the check, its allow file or the benches; any other push says NOT RUN for both.

## v0.72.0 — The graph history stays in memory, and the agent starts fewer programs and writes only on change _(2026-12-22)_

### Changed — the graph history is kept in memory only (MON.HISTORYSAVE)

While the window was open, every 2 s sample rewrote one history file per host, about 0.5 to 0.7 GB an
hour with four hosts, and a restart drew the old samples on to the new ones as if no time had passed.
Nothing is written now. A restart starts an empty graph that says how many samples it has, a panel
rebuilt after a settings change keeps its graph, and the first start deletes `~/.cache/multitop/history`.

### Changed — a Mac's cron section starts one program a pass (MON.AGENTLABELS)

`multitop-agent mcp` started `plutil` once per launch agent, `launchctl` four times and `ps` once for one
read of the cron section, about 30 programs. It now reads the property lists and the start times itself
and starts `launchctl list` once, asked anew each pass, so a job that failed since the last one shows as
failed. A Mac whose `launchctl` does not answer says so in the section, where it used to claim it had no
launchd.

### Changed — a host's Ops answer is written when it changed (MON.OPSWRITEONCHANGE)

Every pass rewrote every host's whole answer, 169 KB for four hosts about every seven minutes, though
most passes move only ages, loads and the time. The answer file (`ops/<user@host_port>.json`, same name,
now compact) is written when the answer changed; what moved goes to a small file in `ops/latest/`, and
the panel reads the two together, so its figures and its age line are still those of the last pass. A
program that opens the answer file itself finds the pools as they are now, under the time of the last
write. The agent's log has a line, with its time, when a host's state or the tick changes, not one per
host per pass.

### Changed — a custom panel's command starts every 2 s, and a hung one is ended (MON.PANELINTERVAL)

A `[[panels]]` command started up to every 250 ms, over ssh for a remote host: up to 240 starts a
minute. It now starts every 2 s, or every `interval_s` seconds if the panel sets one, and starts missed
during a slow run are not caught up. An interval under 2 s is kept, and a notice in the panel says how
many starts a minute it may cost. A run still going after 30 s (or after `interval_s`, when that is
longer) is stopped and the panel says so, so a command that never ends by itself is now restarted; it
used to run for as long as the panel was open.

### Changed — `--serve` speaks TLS through aws-lc-rs, with a post-quantum key exchange (MON.KOTLIN25)

rustls 0.23.48 deprecated its ring provider, which has no post-quantum key exchange. `--serve` now uses
aws-lc-rs, rustls's own default, and a client that offers X25519MLKEM768 gets it. Android 9 still
connects over TLS 1.2. The same window moved Kotlin to 2.5.0, the ktlint plugin to 15.0.1 (ktlint
2.0.0), org.json to 20261213, mach2 to 0.8, windows-sys to 0.101 and every compatible crate in both
lockfiles.

### Fixed — messages count properly (MON.SEEDS)

"2 password(s) could not be written" is now "could not write 2 passwords to the new vault; still in the
OS credential store." Every count with a noun goes through `fmt::counted`.

### Fixed — the repo's checkers run without goh again (MON.SEEDS)

`tools/_house.py` falls back to plain words where goh is not installed, as on a contributor's clone and
the hosted CI job.

### Changed — this file has an entry for every tag (MON.SEEDS)

v0.34.2 to v0.46.2 had none; theirs are written from git history. 0.47.1 was bumped and never tagged, so
its entry sits under v0.47.2, the release that shipped it.

- **A hosted run that cannot read gates_of_heck no longer fails (MON.PUBLICCIGOH).** goh is private and this repo is public, so every push went red at job setup before any check ran. A `goh` job (goh's `goh-probe.yml`, written by goh's `install.sh --goh-probe`) asks GitHub first; when it may not read goh, each job and step that needs goh is skipped with a notice and a summary saying "goh gate NOT RUN -- skipped, not passed", and the checks that need no goh (fmt, clippy, the repo's own structural checks, doc tests, benches, fuzz build) still run and still fail on a defect. When goh is readable every job runs unchanged; the local pre-push gate stays the record.

## v0.71.0 — multitop: best-effort Windows x86_64 and aarch64 builds (MON.WINDOWS), untested _(2026-12-13)_

### Added — Windows x86_64 and aarch64 builds, best effort and untested (MON.WINDOWS)

Owner rulings 1027, 1041 and 1044 (from ztomer/multitop#1): Windows x86_64 and aarch64 builds, as
best effort. A new workflow (`.github/workflows/windows.yml`) builds `multitop.exe` for each arch
on a Windows runner of that arch (`windows-2025`, `windows-11-arm`) with both Linux agents
embedded, runs `--version` and `--help`, and attaches `multitop-windows-x86_64.exe` and
`multitop-windows-aarch64.exe` to each published release. **Windows builds are best effort and untested**; README and every release's
notes (`tools/release_notes.py`) say so. The Unix-only code sits behind `cfg` seams whose Windows
half is implemented (`VirtualLock` for the vault's mlock, the console's close/logoff/shutdown
events for SIGHUP/SIGTERM, `CREATE_NO_WINDOW` for detached children, `USERPROFILE` for `~`, the
ops agent's hand-over as a child) or degraded with its reason (no local sampling: the agent says
why and the local host is left out with a note; no SSH connection sharing; no SIGUSR dump; no
OSC 11 probe). The platform policy is one const function (`crates/multitop/src/platform.rs`):
Intel macOS, 32-bit Windows, Windows on any other arch (`arm64ec`) and every 32-bit target are
compile errors, proven per target by
`tests/test_target_platform.py`.

### Changed — the release kit's tests build their git repository once a run (MON.SPAWNRELEASEFIXTURE)

`tests/test_ship_release.py` built a repository (init, add, commit, tag) for each of its 13 cases.
One template per run, behind a lock xdist's workers share, now holds the seed commit and one commit
per CHANGELOG a case needs; each case copies it and moves its ref, index and file in process. Git
started by the test process fell from 69 to 27 a run (eslogger, two runs each side).

### Changed — no process per value, per question or per own-binary start without a reason (MON.SPAWNGRACESITES)

goh's spawn checks (spawn-rules, sh-values, test-subjects) warned of 53 sites here that turn red at
their grace end. The shell scripts read paths, names, the host and their own matches with bash
builtins (`${p%/*}`, `${c##*/}`, `$UID`, `$HOSTTYPE`, `[[ =~ ]]`) and return a function's value
with `printf -v`; the tmux harness asks libproc (or /proc) for a pane's process and its children
instead of starting `ps`; Gradle's generated wrapper is excluded as generated; and each test that
starts the repo's own binary or script because the process boundary is its subject says so with a
`spawn-ok` marker naming the subject. The goh fallbacks name the goh pointer, not the old path.

### Changed — the Android gate starts no process per value (MON.GATESHVALUES)

`tools/android_gate.sh` read the build host from two `uname` starts, the end-to-end binary's path from
a substitution of a `python3 -c` pipe, and the APK's ABI list from another; goh's sh-values check
(SP6) warns of each and turns red on its grace end. The host now comes from bash's `$OSTYPE` and
`$HOSTTYPE`, spelled as uname spells it (`tests/test_android_gate.py` holds it to `os.uname()`), the
binary from `tools/android_e2e_binary.py`, and the ABI check exits non-zero itself.

### Changed — a newer upstream release is the upgrade window's finding, not a push red (MON.ANDROIDLINTNEWER)

Android lint's version detectors (GradleDependency, NewerVersionAvailable, AndroidGradlePluginVersion)
ask Google Maven, Maven Central and services.gradle.org, so a release someone else published turned the
push gate red with no change here; it blocked v0.70.0. Those three ids, listed in
`android/lint_upstream_ids.txt`, are now informational: the push gate prints each as a warning and
still fails on every other finding at any severity, and on a listed id saying anything but "a newer
version is available". The upgrade lane's step (`tools/android_lint_upstream.sh`, `.gatesrc`
GOH_UPGRADE_STEPS) re-runs lint afresh and fails naming each newer release.

### Fixed — a release is titled after what it ships (MON.SHIPTITLEWRONG)

`tools/ship_release.sh` let goh's cut title a stanza from its first list item. monitor writes a
change as a `### Kind — headline` section of prose, so v0.70.0 was titled after the one list item
it held, an older advisory note, and v0.70.1, which held none, came out bare with the commit
`release v0.70.1: release`. The title now comes from `tools/release_title.py`: ship's summary when
it says something, else the release's own headlines joined with "; ". A stanza with no title, or a
generic one, is refused before anything is committed.

## v0.70.2 — the vault's rollback anchor pins its key, a re-wrap moves it, and Touch ID reports a tampered vault _(2026-12-12)_

### Fixed — a tampered vault says so on the Touch ID path (MON.VAULTBIOMETRICMSG)

Biometric unlock reported every failure as a failed touch, so a vault that failed its signature,
had been rolled back, or was not the vault this machine pinned put up the master password prompt as
if the sensor had not liked a finger. It now reports the refusal itself (Corrupted,
RollbackDetected, a malformed file) and the prompt comes up carrying that reason. Touch ID is also
offered only on a header whose signature verifies and whose key the rollback anchor pins; an
unsigned or wrongly signed Secure Enclave wrapper no longer earns a prompt.

### Fixed — the rollback anchor pins the vault's key, and a re-wrap moves it (MON.VAULTANCHORKEY)

The anchor kept outside `vault.bin` held only a counter and a timestamp, so a whole vault built
under someone else's key, its counter set high and its key sealed to this machine's Secure Enclave
or TPM2 (which needs only a public key), opened by touch and raised the anchor. It now also holds
the vault's header key: a vault under another key is refused ("the vault's key is not the one this
machine pinned") on every path. Only a password unlock (or creating the vault) pins a key; Touch ID
and the TPM2 are offered only once the anchor pins the key the header names, and are refused before
the platform store is asked. The re-wrap to the standard Argon2id parameters now stamps a later
timestamp and moves the anchor, so the pre-re-wrap file put back is refused as a rollback. The
anchor's account is the vault's path as configured, no longer one resolved through a symlink.
An anchor written before this release opens as before; the next password unlock adds the key, so
Touch ID is offered again from the unlock after that.

## v0.70.1

### Fixed — the vault opens only under a header signed by its own key (MON.VAULTUNLOCKPK)

Unlock checked the header's Ed25519 signature against the key the header itself names, so anyone
able to write `vault.bin` could name their own key and re-sign a header of their choosing (a raised
rollback counter over an old ciphertext) and it opened. Every opening path (password, Secure
Enclave, TPM2, and the re-wrap's check of its own file) now refuses a header whose signing key is
not the one the vault key derives ("header signing key is not the vault key's"), and verifies the
signature under that key, before anything decrypts and before the rollback anchor is consulted.
Vaults written by multitop are unaffected: every writer signs with the derived key.

### Removed — phone push: UnifiedPush over ntfy, the FCM fallback, the alert watcher (MON.PUSHRETIRE)

Owner rulings 1009 ("remove the ntfy feature completely. it's useless") and 1010 ("Remove them
all"). multitop no longer pushes alerts to the phone. Gone from the crate: `src/push/` (the
distributor, FCM, Web Push sealing, the HTTP sender, the routes and the `--serve` alert watcher,
with their tests and key fixtures), the `/api/push`, `/api/push/register` and `/api/push/test`
routes, the loading of `push-distributor.toml` and `push-registrations.json`, and the direct
dependencies only they used (`ring`, `hyper`, `hyper-util`, `webpki-roots`; `try-lock`, `want`
and `webpki-roots` leave `Cargo.lock`). Gone from the Android app: the `push` package (Push,
PushPlan, PushCopy, PushJson, PushController, PushPanel, AlertNotifier, UpService, FcmService) and
its tests, the push panel under the hosts, the UnifiedPush connector and Firebase Messaging, the
`google-services.json` reader, the two services, the Firebase manifest flag, the
`POST_NOTIFICATIONS` permission and its runtime ask, the disabled
`MissingFirebaseInstanceTokenRefresh` lint check (docs/DECISIONS.md D1), and `ServerApi.post`.
Desktop notifications on the Mac and the webhook alerts are unchanged. `tools/check_no_phone_push.py`
(commit gate, pre-push and CI) fails on any mention outside this file: 431 at the parent commit.

## v0.70.0 — no wrong-password delay; the vault at RFC 9106 Argon2id _(2026-12-12)_

### Changed — the vault's Argon2id is RFC 9106's second option, and older vaults are re-wrapped at it (MON.VAULTKDFSTD)

Owner ruling 1011. `Argon2Params::default()` was a per-machine pick, a quarter of free RAM clamped
to 64 MiB..1 GiB at six to ten passes, so every password unlock took seconds. It is now the
constant `RFC9106_SECOND`: m = 64 MiB, t = 3, p = 4. New vaults store it, and a vault written at
any other parameters inside the unchanged MIN/MAX bounds still opens and is re-wrapped at it on
its next password unlock (`api/rewrap.rs`): a fresh salt and a new password wrapper of the same
vault key, re-signed; ciphertext, nonce, rollback counter and the enclave wrapper are carried byte
for byte, so no keychain write happens. The new file is written beside the old one, fsynced,
checked on disk (exact bytes, parameters, signature, the password unwraps the same key, the
canary decrypts) and only then renamed over it, and only if the vault on disk is still the one
opened. A refusal anywhere leaves the old vault in place and the unlock still succeeds. A pinned
`argon2_params` (tests) never re-wraps; a biometric unlock cannot (no password). Every vault
writer now takes a persistent `vault.bin.lock` first: the temp file's own lock is per inode and
its path is reused, which let one writer reclaim or rename another's live temp file (Gemini
Neon's design read). Tests: the header of a new and of a re-wrapped vault, an injected failure
between write and rename leaves the old vault byte-identical and opening, a save landing during
the re-wrap is not overwritten, a held writers' lock refuses a save.

### Removed — the wrong-password delay: no backoff, no hard stop (MON.VAULTNOLOCKOUT)

Owner ruling 1011. `unlock_with_password` no longer counts failures: the doubling backoff from
the third wrong password, the ten-attempt five-minute hard stop, their keychain and companion-file
persistence and `VaultError::RateLimited` are gone, with the `lockout` module, `Vault::with_clock`
and their tests. Ten wrong passwords in a row are each answered at once and the right one then
unlocks (a test, red on the old code at the fourth attempt). The Argon2id cost is the only price
of a guess. The old state (`vault.bin.lockout`, keychain service `multitop-vault-lockout`) is
inert; it was deleted on the Mac by hand.

### Changed — the Configuration panel's key sweep walks distinct states, 18 s to 2 s (MON.TAUDSWEEP)

`every_short_key_sequence_in_the_panel_renders` drove all 4,096 three-key sequences from the open
panel, each through a fresh harness with a draw after every press: 18 to 21 s alone, the slowest
test in the workspace. Most sequences re-reached a state an earlier prefix had already drawn. The
sweep now walks breadth-first over distinct states: each state is copied and pressed once with
each of the same 16 keys to the same depth, and a child already seen is drawn but not expanded.
A state is the whole rendered frame and cursor, every app, panel and password-manager field, the
files in the config directory and the credential store. A one-off run against the per-sequence
walk drew exactly the same set of 469 distinct frames (505 states, 864 children instead of
16,384 presses); alone it takes 1.8 to 2.0 s. A render panic planted in a state only three
presses deep still fails it, and so does a state key that stops telling states apart.

### Changed — AGP 9.5.3, and the Android deprecation ratchet holds each one by caller (MON.GRADLESETVISIBLE)

Gradle 9.9.3 prints `Configuration.setVisible(boolean) method has been deprecated` (removed in
Gradle 11) while configuring the app. Run with `--stacktrace`, the 55 calls came from two
callers: AGP 9.4.1 (51) and Kover 0.9.11 (4). AGP 9.5.3, the newest stable, makes none of them;
Kover's four are fixed upstream (Kotlin/kotlinx-kover#838) and retire with its next release. The
ratchet held the message alone, under the reason "AGP 9.4.1 calls it", so it never saw Kover and
would not have seen AGP call it again. `tools/android_gate.sh` now runs Gradle with
`--stacktrace`, and `tools/android_deprecations.py` names each finding's caller (the first
non-platform frame, or the class the JVM says made the call): an entry is
`<substring> @ <caller prefix> | <reason>`, holds only that caller, and a finding with no caller
printed cannot be held. The JVM's `sun.misc.Unsafe` warning (ktlint 1.8.0, the newest release,
whose embedded kotlin-compiler-embeddable 2.2.21 makes the call) prints its caller on a later
line of a four-line block; ktlint's three workers print their blocks at once, which interleave
on a loaded push gate, so each header pairs with the class's next "has been called by" line
rather than the line after it. On AGP 9.4.1 the ratchet now reports eight new
`com.android.build` callers; on 9.5.3 the gate is green.

### Changed — every process starts by absolute path, resolved in process (MON.SPAWNPATHPROBE)

`Command::new("ps")` hands a bare name to `posix_spawnp`, which on macOS creates one failed
process for every PATH entry ahead of the program's: with /usr/bin at PATH entry 17, each
`pbcopy`, `plutil`, `launchctl`, `pgrep`, `ps`, `kill` the binaries and tests started cost 16
first (4,384 in one coverage run on 2026-12-05, eslogger). The new `multitop-spawn` crate walks
the PATH the child gets in process (the maintained `which` crate over the entries ahead of the
first relative one), spawns the absolute path, keeps argv[0] the name the caller wrote, and
leaves a name nothing holds bare. It reads PATH per call, so PATH-prepended test fakes and a
Linux host's layout still win; a contract test holds it to `command -v`. clippy.toml disallows
`std::process::Command::new` and `tokio::process::Command::new` everywhere but that crate (its
own clippy.toml is the exemption), so a new bare spawn is a clippy error. Measured under
`tools/coverage_check.sh` with eslogger (calibrated: 50 planted `posix_spawnp` of `ps`, 850 of
850): failed PATH probes 3,165 at the base commit (06ea6ca, 2026-12-06; 0.53 s of summed lifetime, load 29-32), 0 after.

### Changed — one integration test binary per crate, not 110 (MON.SPAWNTESTBINS)

Every `tests/*.rs` and `tests/*/main.rs` was a test binary of its own: `cargo test
--workspace` linked and started 110 integration binaries. Each crate's tests are now
modules of one `tests/it/main.rs`; eight files stay their own binary because sharing a
process would change what they or their neighbours see (a counting global allocator,
`set_var` of a seam other tests read, signals to their own pid, a re-run of their own
executable, the capture suite `tools/capture_ui.sh` runs by name).
`tests/test_rust_test_binaries.py` holds the layout: a new standalone target, a module
`main.rs` never declares, a `[[test]]` table, a process mutator inside the shared
binary, or a stale exception fails. Measured: 110 integration binaries started by the
runner before, 11 after; 2,133 passed and 23 ignored both times. Single tests now run
as `cargo test -p multitop --test it server_settings_test::`.

### Fixed — the live exec suite runs where it is claimed, and fails instead of skipping (MON.TAUDLIVEINERT)

The push gate's pytest step set `MULTITOP_LIVE=1` for `tests/test_exec_live.py`,
but no gate step builds the cross agents it uploads, so all nine tests skipped
on every push ("no agent built for aarch64, x86_64"). The step now runs with
`MULTITOP_LIVE` unset and `tests/conftest.py` does not collect
`tests/test_*_live.py` there at all (0 skipped, was 9); `make test-all` runs
`make test-live` (`./build.sh`, then the live suites with `MULTITOP_LIVE=1`)
beside `make test-ignored` (the Rust `#[ignore]` ones). Opted in, a missing agent, an unreachable host or an empty
host list is an error naming the cause, never a skip; named without the opt-in
it says to use `make test-all`.

### Changed — the push gate runs three steps at once and stops paying for fat LTO twice (CIP.MONITOR.REGRESS)

goh budget had the monitor push gate BREACHED at 19.0 min (1141 s at load
24.6, 2026-12-03), with ~580 s of CPU behind it: the fourteen steps ran one at
a time. `GOH_CI_JOBS=3` with goh's resource tags now runs coverage, fuzz,
Android and the docker lint beside the cargo chain, a `[cargo]` tag keeping
the workspace builds apart; `tools/fuzz_check.sh` builds every fuzz target in
one cargo run instead of seven; and `[profile.bench]` is thin LTO over 16
units, so `tools/bench_check.py` stops rebuilding multitop single-threaded
with fat LTO (190 s to 35-95 s; its instruction counts moved +3.0% and +0.1%).
Release builds keep fat LTO. Measured 2026-12-05 on one tree: the steps one at
a time summed ~850 s at load 12-130 with eight workers; three at once ran green
in 921 s at load 75-267 with the admission's ONE worker, where coverage's test
binaries alone took ~15 min and every other step had finished by minute 11.

### Added — an offscreen capture of every screen, declared to goh (MON.CAPTUREDECL)

`tools/capture_ui.sh` is the repo's `GOH_CAPTURE`: `render_views` draws every
screen through `multitop::ui::draw` into ratatui's TestBackend from fixture
state and, with `MULTITOP_VIEWS_CELLS` set, writes each frame's styled cells;
`tools/capture_png.py` paints the 120x35 frames as PNGs over a dark and a light
terminal. No screen grab, no Screen Recording grant, no real host. goh's
pre-push capture step runs it and judges every PNG non-blank; the filter's
empty state is the one frame left out, by design and by name.

### Added — `vault biometric` binds Touch ID or the TPM to an existing vault (MON.NOCALLERFNS)

`Vault::rebind_biometric` was the only way a vault made without a biometric
wrapper could gain one, and nothing called it. The `vault biometric` palette
command now reaches it: the master password prompt goes up titled "Enable
Biometric Unlock", Enter binds and then opens the vault, and a refusal comes
back to the prompt with its reason. `tools/check_test_only_code.py` now flags a
public function nothing calls at all, not only one called only by tests; the
other six it found were deleted (`disable_mock_store`, both `with_device` and
both `with_timeout` on `FingerprintVerifier`) or wired (`current_theme_name`,
which the two theme-save sites now call, as its doc said they did).

### Changed — the coverage gate judges every crate, not only the total (MON.COVPERCRATE)

With `tools/coverage_floors.json` lowering no crate, `tools/coverage_check.sh`
judged only the workspace total, so a crate under 95% inside a passing total
went unseen (agent read 94.99% beside a 95.09% total at 20de3fa). The gate now
prints each crate's percent against the floor (or the crate's own, when the
floors file lowers it) and fails on any crate under it
(`tools/coverage_per_crate.py`, over the per-crate counts goh's merge writes).

### Fixed — "every 1 days" and "1 days ago" in the ops tick (MON.CADENCEPLURAL)

A day-long cadence and a reading a day old now count their noun ("every 1 day",
"1 day ago") through the ops renderer's counted-noun helper.

### Fixed — the Android gate's end-to-end multitop cannot kill a real process (MON.ANDROIDGATEGUARD)

`tools/android_gate.sh` built the `multitop --serve` its end-to-end test drives
with a plain `cargo build`, which has no guard against a real kill, journal or
renice. It now builds it with the `test-suite` feature under its own `e2e`
profile (target/e2e/, so target/debug/multitop stays the plain build), reads
the features from cargo's own output, and refuses a build that lacks the guard.

### Fixed — the agent's monitor mode leaves when its stdin is /dev/null (MON.STDINNULLHANG)

The agent read stdin for its client leaving only when stdin was a pipe or a
socket, so run with stdin at /dev/null (a test harness, a LaunchAgent,
`nohup`) or a file it never saw an end and sampled forever. Every stdin but a
terminal's is now the client's: it is read to its end, and the end is the
client gone, so such a run draws its frame and leaves after one tick.

### Fixed — a test can no longer read or write your history cache (MON.TESTREALCACHE)

A panel loads `~/.cache/multitop/history/<host>.zst` and every Monitor packet
saves it. The library decided whether to from the keychain mock alone, so a
bare `cargo test` (no `.gatesrc`) read the owner's history into its panels and
wrote test hosts into the cache. The spill is now off in the library until the
binary's `main` turns it on.

### Changed — a push no longer needs a hand ./install.sh first (MON.FRESHINSTALLPUSH)

The push gate `tools/installed_freshness.py` refused any push whose commit moved
multitop's bytes until someone ran ./install.sh by hand and pushed again (twice
on 2026-12-01). From a clean tree on a branch it now installs the build being
pushed itself, says so, and passes only if the installed bytes then match. A
pinned older build recorded in `tools/installed_freshness_allow.json` is never
overwritten, and a dirty tree, a named path or a symlinked install keep the
refusal with their reason.

### Fixed — a token FCM refuses is not used again for the rest of its hour (HS.MONITOR)

The FCM access token was cached until near its expiry and left the cache no
other way, so a token FCM answered 401 for (revoked, or the key rotated) failed
every push until its hour ran out. A 401 now drops it, and the next push
exchanges a fresh one.

### Fixed — a finished upgrade no longer reads as interrupted (HS.MONITOR)

The run's start time was cleared only when the last host to finish succeeded,
so a run whose last host failed showed "previous run interrupted" on the next
confirmation, and the same run finishing in the other order did not. The last
host to finish now ends the run whatever its outcome; each host keeps its own.

### Fixed — confirming an upgrade never restarts a host already upgrading (HS.MONITOR)

`vault unlock` from the palette opens the upgrade confirmation without asking
whether a run is in flight, and confirming it restarted every shown host, the
running ones too: a new generation that orphaned the running run's report, a
cleared log, a reset start time, and a second upgrade sent to a host whose first
was still going. A panel's run state and generation now move only through
`upgrade_run.rs` (begin, skip, end at its generation, abandon), which refuses
started -> started; the confirmation starts and times only the hosts it began.

### Fixed — a late start marker can no longer drop a run's output (HS.MONITOR)

The agent's pump kept stdout's side of the command as `held` and `done`, two
fields whose moves were spread over three places. A `Started` marker read after
`Done` cleared the hold, so a run whose shell never said it had started lost the
output it was holding. `StdoutPhase` (holding, forwarding, finished) now owns
those moves in one table, and finished is final.

### Fixed — a confirmed quit no longer stays armed (HS.MONITOR)

The quit was two flags, `should_quit` and `quit_armed`, and confirming an armed
quit with `q` or Ctrl-C set the first without clearing the second: armed and
requested at once, so the quit row still claimed the keys of an app already
quitting. It is now one `QuitState` (running, armed, requested) whose moves are
`request` and `stand_down`; requested is final, and a test refuses the old pair.

### Fixed — a release embeds the agent its own sources build (MON.PUSHRED1120)
- `crates/multitop/build.rs` took any agent binary an earlier build had left
  under `target/` before building one, so goh's kept push tree embedded 11-22
  agents in an 11-29 release (same version string, so the version check could
  not see it) and `installed_freshness` refused the push. It now builds the
  agent first (cargo decides it is current; a no-op when it is) and discovers
  only without a toolchain, and the nested build drops the outer cargo's
  compiler settings (clippy's driver, coverage flags), so the agent's bytes do
  not depend on who builds multitop.

### Fixed — a deep TMPDIR no longer turns agent tests red (MON.PUSHRED1120)
- The cpufreq sampler built its path in a 96-byte stack buffer sized to the
  live `/sys` root, so a root that did not fit read as "no clock"; the buffer is
  `PATH_MAX` now, held once per pass. The fake Docker socket of
  `docker_transport_test` falls back to `/tmp` when the temp dir leaves no room
  in `sun_path`. The gate's per-step TMPDIR (~70 bytes) turned both red.

### Security — curve25519-dalek 5.1.0 for RUSTSEC-2026-0620 (MON.PUSHRED1120)
- The AVX-512 scalar multiplication advisory (published 2026-11-29) covers
  curve25519-dalek below 5.1.0, reached through ed25519-dalek in multitop-vault;
  `Cargo.lock` and `fuzz/Cargo.lock` both resolve 5.1.0.

### Changed — dependencies current again, so the push gate passes (MON.PUSHRED1120)
- qrcode 0.14.1 -> 0.15.0 (a major, in its own commit): the rust gate's dependency
  currency refused the push. The pairing QR golden test passes unchanged.
- Gradle 9.9.1 -> 9.9.3: lint's AndroidGradlePluginVersion is an Error here. The
  wrapper names 9.9.3 with its published sha256.
- UnifiedPush connector 3.3.5 -> 3.3.6 (lint's NewerVersionAvailable).
- CameraX 1.6.2 -> 1.7.0 (camera2, lifecycle, view).
- lifecycle-runtime-compose 2.11.0 -> 2.11.1.
- Compose BOM 2026.09.00 -> 2026.11.01 (lint's GradleDependency, an Error here).

## v0.69.9 — Move docker agent cargo target to named volume and pin base image (old_phones penumbra out of scope: vendored interactive tool with no cargo target) _(2026-11-13)_

### Fixed — `build.sh` docker backend keeps its cargo target in a named volume (`EST.HOSTMOUNTTARGET`)
- `build.sh`'s docker backend mounted `$PWD:/src` read-write with `CARGO_TARGET_DIR=/src/target/docker` on moving tag `rust:alpine`. The container now mounts the repo read-only (`/src:ro`), builds with a pinned compiler/alpine release (`rust:1.100.0-alpine3.23`), keeps the cargo target and registry in named volumes (`multitop-agent-target`, `multitop-agent-cargo`), and copies only the built agent binary out through `/out`. Pinned by `tests/test_build_docker.py`.

## v0.69.8 — A release kit so goh ship tags, installs and records monitor releases _(2026-11-13)_

### Added — a release kit for `goh ship` (MON.SHIPKIT)
- monitor tagged releases and named no `GOH_SHIP_RELEASE`, so `goh ship` refused it and agents fell
  back to a bare `git push`, which tags nothing and installs nothing. `tools/ship_release.sh` is the
  kit: it writes the version into `[workspace.package]`, `Cargo.lock` and `fuzz/Cargo.lock` (the
  three crates that follow it; the vault keeps its own), cuts the stanza from Unreleased, commits,
  then runs `./release.sh`, which installs before its one atomic push of main and the tag.
  `.gatesrc` declares it with `GOH_SHIP_CHANGELOG=cut`, `GOH_SHIP_RELEASE_PUSHES=1` (the push gate
  compares the installed binary, so the install must come before the push) and `GOH_INSTALLS`.
  The first ship stopped in the release commit's `check_agent_version.py` (the bump left both musl
  agents on the old number) and its rollback kept the staged bump: the kit now runs `./build.sh`
  after the bump and restores from HEAD, index and tree. Pinned by `tests/test_ship_release.py`.

### Fixed — `tools/lint_linux.sh` could read PASSED while its container failed (MON.LINTLINUX)
- On 2026-11-13 the Linux lint read PASSED while its container died of input/output errors on a
  full disk. The verdict was the container's exit status alone, in a `bash -c` whose `a && b`
  lines exempt `a` from errexit, whose tar pipe had no pipefail, and whose output all went to
  /dev/null. The container now prints `MONITOR_LINT_LINUX_OK <rustc>` only after clippy
  succeeded, and the step passes on exit 0 AND that line on the pinned compiler; anything else
  is FAILED with the log's tail. A real run also showed the first FAILED: `docker build
  --progress` is unknown without buildx.
- One pin (`RUST_VERSION`, 1.100.0) names the image (`monitor-linux-lint:1.100.0-bookworm`, the
  libraries and clippy baked in) and `RUSTUP_TOOLCHAIN`, so the container no longer fetches a
  different compiler at run time than its image tag claimed (rust:1.99.1 pulled 1.100). The
  cargo target and registry are docker named volumes.

### Fixed — clippy 1.100 refused the workspace (EST.REDGATES3)
- rustc/clippy 1.100.0 extended `map_unwrap_or` to `.map(f).unwrap_or_default()`
  (now `map_or_default`, stable in 1.100) and made `std::process::ExitCode`
  `#[must_use]`, so `#[must_use]` on the three `headless` passes was
  `double_must_use` and the agent-tick test discarded the loop's exit code.
  Twelve sites rewritten, three attributes removed, the test's task returns
  the code. No `#[allow]`.
- cargo 1.100's unused-dependency lint fired on `multitop-vault`'s `tokio`,
  used in the library only by the Linux-only fprintd poll: it is now a Linux
  dependency (`time`) plus a dev-dependency for the async tests.

## v0.69.7 — rmcp 3.9.0 for RUSTSEC-2026-0462 _(2026-11-10)_

### Security — rmcp moved past the Streamable HTTP buffering advisory (SEC.RMCP.MONITOR)
- RUSTSEC-2026-0462 (unbounded response body buffering in Streamable HTTP
  clients) covers rmcp below 3.9.0; `Cargo.lock` held 3.7.0 and
  `fuzz/Cargo.lock` 3.8.0. Both now resolve 3.9.0.

### Fixed — Android lint failed on a superseded Gradle (SEC.RMCP.MONITOR)
- Gradle 9.9.1 shipped and lint's AndroidGradlePluginVersion is an Error here,
  so `tools/android_gate.sh` went red on the 9.9.0 wrapper. The wrapper names
  9.9.1 with its published sha256.

### Changed — CI runs goh v0.93.0 (CI.PUBLIC2)
- `.github/workflows/gate.yml` moves to goh v0.93.0, whose install lines no
  longer call `brew` on Linux, with its floors pinned to d1205a2.

## v0.69.6 — macOS process RSS was 4x too high _(2026-11-08)_

### Fixed — the macOS scan divided resident bytes by 4096, not the OS page size (M.PAGESIZE)
- `proc_taskinfo.pti_resident_size` is bytes. `scan_macos` stored it divided by
  a 4096 constant as `rss_pages`, and `proc.rs` multiplied by
  `sysconf(_SC_PAGESIZE)`, which is 16384 on Apple silicon: every process's RSS
  read 4x high (4456448 B against `ps`'s 1114112 B for one idle `sleep`). The
  scan now divides by the same `sysconf` page size; `scan_macos_test`
  `rss_matches_ps_for_a_live_process` holds it to `ps -o rss=` within 5% and
  was red on the constant.

## v0.69.5 — a stopped run ends its shell on Linux too _(2026-11-08)_

### Fixed — a run's interactive shell outlived its teardown on Linux (M.REAPFLAKE)
- `pty::terminate` signalled the session leader's group and the terminal's
  foreground group. The foreground group is the running JOB's (a loop's
  `sleep`), not the interactive shell's, so `bash -i` was never signalled and
  kept running, orphaned to init. Seen as CI run 42549434587's one survivor
  (`reap::the_run_shell_dies_with_a_test_that_is_killed`); on Linux the old
  teardown left the shell alive in 3 of 5 probes and 6 of 6 runs of the new
  `exec_reap_test` case. The teardown now signals every process group in the
  run's session, read from the process table, and reads it again before the
  `SIGKILL`.

### Fixed — the macOS process list read a quarter of the processes
- `proc_listallpids` answers a count of pids, and the scan divided it by four
  as though it were bytes: 323 of 1294 pids were read, and 599 of this user's
  868 processes were missing (`tests/scan_macos_test.rs`).

## v0.69.4 — a closed terminal no longer aborts multitop _(2026-11-08)_

### Fixed — SIGABRT when the terminal went away (M.CIPARITY)
- Closing the window multitop ran in (a `SIGHUP`, which is a quit) aborted it:
  the terminal restore failed on the dead tty, reporting that with `eprintln!`
  failed too and panicked inside `TerminalGuard::drop`, and the panic hook's
  second restore panicked again. Every one of the 12 crash reports of
  2026-11-08 was this stack. The restore and its report can no longer panic,
  multitop installs its own terminal panic hook in place of `ratatui`'s, and
  everything said on stderr after the TUI ends is written the same way.

### Changed — the release runs CI's test steps
- `release.sh` ran a plain `cargo test --workspace`, which neither CI nor the
  pre-push hook runs. It now runs `bash tools/coverage_check.sh` and
  `cargo test --workspace --all-features --doc`, the `GOH_CI_STEPS` strings CI
  also runs (`tests/test_release_test_set.py`).
- CI actions are named releases: `Swatinem/rust-cache@v2.9.3`,
  `dtolnay/rust-toolchain` by commit, `upload-artifact@v7.0.2`.

## v0.69.3 — a client stop lets the exec agent tear down _(2026-11-08)_

### Fixed — stopping a run left a HUP-ignoring command at PPID 1 (M.KILLDROP)
- The client stopped the exec agent with `SIGKILL` (tokio `kill_on_drop`), so
  the agent's teardown never ran. Dropping the agent now sends `SIGTERM`, then
  `SIGKILL` after a 5 s grace; the agent turns `SIGTERM`/`SIGHUP` into a stop
  that ends both process groups of the run and reaps them.
- New tests bite on the old drop, on a missing handler, and on the
  foreground-group kill being removed, which no earlier test caught.
- `release.sh` and `tools/commit_gates.sh` use `mktemp` templates GNU accepts,
  so `step()` runs on Linux CI.

## v0.69.2 — FCM by installation ID, no deprecated token API _(2026-11-08)_

### Fixed — the FCM route on Firebase Messaging 26 (M.FCMDEPR)
- The app now registers with FCM by Firebase installation ID: the manifest
  carries `firebase_messaging_installation_id_enabled`, without which
  `register()` failed ("API disabled") and only the deprecated token path ran.
  The deprecated `onNewToken` override is gone; `onRegistered` receives the ID.
- The server sends to it as HTTP v1's `fid` (its `token` target is deprecated).
- Android lint's `MissingFirebaseInstanceTokenRefresh` predates this API and is
  disabled with its reason (`docs/DECISIONS.md`, D1); a new unit test fails on
  any deprecated declaration or deprecated override in the app.
- Android app 0.2.1.

## v0.69.1 — a run's shell dies with its client _(2026-11-08)_

### Fixed — orphaned upgrade shells (M.FLOODREAP)
- An exec agent whose client was gone (killed at a timeout, or died without
  reaping) kept running its command: every write failed with `EPIPE` and was
  dropped. It now stops the run at the first failed write.
- Stopping a run ends the shell's whole session: the leader's process group
  and the terminal's foreground group (where `zsh -i`/`bash -i` run the
  command), with SIGHUP, SIGTERM, then SIGKILL after 2 s. One such shell had
  been left blocked for 12h23m.

## v0.69.0 — alerts through the fleet's own ntfy _(2026-11-08)_

### Added — a private UnifiedPush distributor (servers SRV.NTFY)
- `push-distributor.toml` (`0600`, beside `config.toml`) names a self-hosted
  distributor: its `origin`, the publisher `token` (sent as a bearer) and an
  optional `ca` PEM. Token and roots apply to that origin only; FCM and any
  other endpoint see neither. Without the file nothing changes.
- Why: ntfy.sh answers 507 when the sender and the phone share one public
  address, so the fleet runs its own ntfy - `deny-all`, under the fleet's
  private CA - and the push client could reach neither before this.

## v0.68.0 — alerts reach the phone: UnifiedPush first, FCM after it _(2026-11-08)_

### Added — A3 push (roadmap A3; owner ruling OW.26, "both, ntfy first")
- `--serve` now watches each host and pushes a notification when one goes
  unreachable, crosses an alert threshold, or recovers. A change is reported
  once it has held for two 15-second looks; a steady state sends nothing.
- One seam, two transports, chosen per alert from what the phone registered:
  UnifiedPush (ntfy) first, FCM when there is no distributor or the
  distributor fails, nothing when neither is set up. The UnifiedPush body is
  RFC 8291 Web Push ciphertext, so ntfy carries bytes it cannot read; the app
  drops any message that did not decrypt.
- New routes behind the serve token: `GET /api/push` (which route an alert
  takes), `POST /api/push/register`, `POST /api/push/test`. Registrations are
  kept `0600` in `push-registrations.json` beside the token.
- Android: the hosts screen registers the phone, shows the alert route, and
  sends a test alert. FCM needs the owner's Firebase files (roadmap A3): it is
  built and tested, and says it is not set up until they exist.

## v0.67.6 — the agent reads whole files and sizes rows for the real panel _(2026-11-01)_

### Fixed — a pseudofile the host sizes was read only to a fixed buffer (roadmap M2)
- `/proc/net/dev` was 5,991 bytes on a busy server and read into 2 KiB, so the
  network rate counted only the first interfaces. `/proc/stat`,
  `/proc/meminfo` and `/proc/net/dev` now stream line by line through one
  4 KiB stack buffer to their end. The per-tick read of
  `/proc/self/mountinfo` (90 KB there) is gone: `statvfs("/")` needs no row.
- The process filter carries 2,048 distinct names (was 512; a Mac runs 778).

### Fixed — the stream's process rows came from a pretend 120x50 panel
- The agent sent 72-92 rows whatever the panel was; a full-screen panel draws
  up to ~190, and the panel is resized at will. The client now tells the agent
  its panel size on stdin (`size <cols> <lines>`, after the Hello and on every
  change), and each tick lays out at that size. An older agent discards the
  line; an agent never told keeps the old layout.

### Changed — a warm tick allocates nothing on Linux
- Row names are inline, and CPU, temperature and clock readings fill buffers
  the monitor keeps. Measured 0 allocations per tick + emit (was ~140); the
  gate `rss_bound_test` asserts exactly zero on Linux.

### Fixed — `release.sh` installs the build before its push
- The push gate checks the installed binary is fresh; the release now installs
  first, so its own push passes.

## v0.67.5 — the agent's memory stays flat while it runs _(2026-11-01)_

### Fixed — the remote agent's resident memory grew for as long as it ran (roadmap M1)
- The static musl agent grew to 12.5 MB of anonymous memory on a busy server
  (~900 processes, 409 distinct names) and 5.9 MB on the Pi, against a 1.1 MB
  working set. Nothing leaked in Rust's sense; musl's allocator kept what each
  tick freed. Two per-tick patterns set it off: a fresh `String` per process,
  three times a tick, and a fresh packet buffer per frame that doubled its way
  to 16 KiB.
- A warm tick now does no heap work in proportion to the host: process names
  are held inline (`ProcName`, 32 bytes), `/proc` is walked with `readdir(3)`,
  and the process table, the filter's name list and the packet are buffers the
  loop keeps, which grow only past a new high-water mark. Measured on the same
  server: 700 kB, flat for 14 minutes, where the previous agent passed 15 MB.
- New gate `crates/agent/tests/rss_bound_test.rs`: a counting allocator around
  the real tick at two process populations, red if one tick's allocations grow
  with the host, and on Linux if resident memory grows over 600 ticks.

### Fixed — the fuzz crate is its own workspace root
- In a git worktree nested inside the main checkout, cargo resolved
  `fuzz/Cargo.toml` to the main checkout's workspace and refused every build,
  the commit gate's fuzz check included. `fuzz/Cargo.toml` now declares
  `[workspace]`; `tests/test_standalone_manifest_root.py` proves it from inside
  a parent workspace.

## v0.67.4 — fix live repaint title duplication and open line chunk splitting _(2026-10-28)_

### Fixed — local updates title duplication and open line cursor tracking (queue REPAINT.LOCAL)
- Live interactive status tables in `sys_updater local` and Docker Compose that
  streamed output across chunk boundaries duplicated the section title and table
  lines. When a line was split across chunks, open line handling reset `self.up = 0`
  mid-rewind, causing subsequent lines to be treated as appends rather than in-place
  rewrites. Fixed by preserving cursor vertical position via `self.up = line_up.max(1)`
  across open lines and unifying `back = line_up`.
- Multi-row rewinds stepping across unchanged lines in Docker Compose without
  clearing or writing them now correctly preserve existing lines on the terminal.
- Added automated regression tests with live `sys_updater local` captured stream
  fixture verifying that title lines are never duplicated under chunk splitting.

## v0.67.3 — docker compose and stderr tty progress update in place _(2026-10-28)_

### Fixed — docker compose and stderr progress updates render in place (queue REPAINT.DOCKER)
- Docker Compose writes interactive progress exclusively to `stderr` and queries
  `isatty(2)`. The agent's child execution previously connected stderr to an
  anonymous pipe, causing Docker Compose to revert to `--progress=plain` line-by-line
  output. Allocated a dedicated PTY master/slave pair for stderr with pane window
  dimensions (`ws`) and exported `COMPOSE_PROGRESS=tty BUILDKIT_PROGRESS=tty`.
- Multi-line rewinds (`\x1b[3A\x1b[0G\r\n`) jump up to the header line and step
  down with `\r\n` to redraw container lines. The stream painter previously had
  an exception for movement-only frames that ignored the downward step of `\n`,
  leaving `self.up` 1 line too high and overwriting header lines. Unified line
  termination handling so `\n` descent is always accounted for.
- Added automated tests for stderr TTY detection in the agent runner, painter
  cursor movement across lines, and real Docker Compose pull sequence agreement
  against the `vt100` oracle.

## v0.67.2 — live repaint rewinds with erase in display do not duplicate or leak stale rows _(2026-10-28)_

### Fixed — docker compose and sys_updater block rewinds stay in place (queue REPAINT.ED)
- Tools using ANSI block rewinds (`docker compose pull`, `docker compose up -d`,
  `sys_updater` / `update-local`) output `\x1b[NA\x1b[J` to jump up N rows and
  erase down to the end of the screen.
- Bare rewinds arriving in their own I/O chunk without text were previously
  misclassified as content lines because `movement_only` checked `erased == 0`.
  This painted a blank line, opened the row, and shifted content lines 1 row
  too high, duplicating a line on every tick.
- `\x1b[J` previously hardcoded `state.erase = 1`, so shrunken blocks left
  stale trailing rows unblanked. `erase_below` now covers the full span down
  to the bottom of the screen (`line_up.max(erased)`).
- Tested against chunk splits, shrunken progress tables, multi-tick e2e runs,
  and vt100 terminal emulation agreement.

## v0.67.1 — a reading by the build before the host's deploy says so _(2026-10-26)_

### Fixed — the Ops view names the deploy its answer predates (queue MON.STALE)
- The Ops poll keeps one session per host open, and a deploy replaces
  `mcp_host` on disk without stopping the process that session started: the
  panel went on saying `mcp-host 1.103.0` from a host deployed to 1.103.1,
  and the printed age could not say so.
- `host.facts`'s `repo` block (the checkout's `VERSION` and `head`, read on
  every call) is parsed now. When the answering `serverInfo` version is not
  the checkout's, the frame draws `⚠ stale` with the deploy named by version
  and commit, under a live answer and under the last answer of a failed
  session alike.
- The poll drops a session that predates the deploy, so the next gather
  reaches the deployed build.
- Not covered: a cached reading taken before a deploy, with no gather since,
  cannot know of the deploy (no host reports a deploy time, and the frame
  asks the estate for nothing); it is at most one poll interval old, and
  its age is printed.

## v0.67.0 — the agent's MCP server and the Ops view's client are rmcp _(2026-10-26)_

### Changed — MCP is the official SDK on both ends (owner ruling OW.60, queue MCP.MON)
- `multitop-agent mcp` is rmcp 3.7 instead of a hand-rolled JSON-RPC loop:
  2026-07-28 statelessly through `server/discover`, the older versions
  through `initialize`. The wire was pinned against the real binary first
  (`crates/agent/tests/mcp_stdio.rs`, green on 0.66.0 and on this release).
- Every tool states readOnlyHint, destructiveHint, idempotentHint and
  openWorldHint, and declares an `outputSchema`; a destructive tool is never
  listed or called. goh's MCP wire gate now judges the server on every push.
- The Ops view's client opens each session with rmcp's Discover lifecycle
  and sends every request through it; the kept tool list, the absent
  reasons and the catalogue digest are read exactly as before. Proven
  against `mcp_host` 1.99.25 on all three hosts and against the 0.66.0
  agent; an older multitop is answered by the new agent too.
- Upstream's deltas: a line that is not JSON is dropped (was -32700); a
  stateless request without the 2026-07-28 `_meta` is -32602.
- The musl agents grow (x86_64 774K to 1.6M, aarch64 700K to 1.4M): rmcp
  and its runtime, uploaded once per build per host.


### Added — the phone reads the server (ROADMAP A2.5)
- The paired screen of the Android companion shows the server's own count
  (`/api/health`) and one line per host (`/api/hosts`), read over the pinned
  TLS and nothing else; each line carries its state in a glyph and words.
  Proven end to end against a real `multitop --serve` the test starts.

### Added — the Ops view draws the machine's verdict (servers ROADMAP O92)
- `machine.triage` is the first row of every Ops card: what needs the
  owner's hand, one row per item naming its stack, with the owner's own fix
  quoted (or the plain fact that there is none) and the sources' words
  under it; then each stack's quiet line, saying what was read there.
  A cache kept by an earlier version does not parse and is asked again.

### Fixed — a host nobody had read was counted healthy
- `/api/hosts` gave a host with no reading `"health": 100`, and `/api/health`
  counted it in `healthy`: a server that had read nothing said every host was
  well. `health` is now absent until there is a reading, `/api/health` adds
  `unread`, and `/api/hosts` adds the host's `name` and `breaching`.

## v0.66.0 — the agent's tick is read from the cadence the estate publishes _(2026-10-21)_

### Changed — the installed agent paces ITSELF, and the launchd job carries no interval (servers ROADMAP E53)
- **THE TICK WAS A NUMBER THIS REPO CARRIED, AND LAUNCHD FIXES IT WHEN
  THE JOB IS LOADED.** The installed agent
  (`com.ztomer.multitop.ops-poll`) ran on a `StartInterval 390` written by
  `tools/install_ops_poller.sh` — a number in this repo, and an interval
  launchd cannot change while a job is loaded. So the tick could not follow
  the estate: had the publication moved from every 15 minutes to every 5,
  the agent would still have read every 6.5 minutes — slower than the
  publication, so its verdict could be two publications behind — and the
  client's own warning would have fired on every tick, correctly, with
  nothing anyone could do about it but reinstall the agent.
- **THE AGENT NOW READS THE CADENCE AND WAITS THE RATE IT IMPLIES.**
  `multitop --ops-agent` is the poll in a loop: one pass, then the tick.
  The tick is the **shortest cadence any host published, halved** (the
  rule, DECISIONS D15), less a five-second margin so the tick's own jitter
  can never land a second past the rule — and the cadence is read from what
  the estate published with its verdict (`health://latest`), through the
  answers this client already keeps. A publication that moves is followed a
  cycle later, with no reinstall and nothing for the operator to do.
- **THE INSTALLED JOB CARRIES NO INTERVAL AT ALL.** The launchd job the
  template writes keeps the agent **ALIVE** (`RunAtLoad` + `KeepAlive`) and
  nothing else: there is no rate in this repo for the estate's cadence to
  move under. `--interval` is **REFUSED** by the template — a rate handed
  to it is the defect the tick was raised about — and the only number in the
  job is the restart throttle for a failed agent, which says nothing about
  how often the agent reads. Installing over a job that carried one says
  what is being dropped: *"the job being replaced carried an interval of
  390s - dropped: the agent paces itself by the published cadence"*.
- **THE OTHER WAY ROUND WAS NOT CHOSEN, AND WHY.** The tick could have been
  re-installed when the cadence moved: the agent rewrites its own plist and
  re-bootstraps it. That was not chosen because `bootout` kills the job
  that is running it — the agent would have to be killed from inside its
  own pass — and because a failed swap leaves the estate with **no agent at
  all**, which is a worse failure than a tick that is one cycle behind. The
  other way round is now impossible to get wrong: there is no interval to
  install, and no way to ask for one.
- **A CADENCE THE AGENT COULD NOT READ IS SAID, AND THE RATE IS KEPT.** A
  host that published no cadence keeps the rate this client was keeping for
  it, and the log says so in the client's own words (*"the cadence could not
  be read: this client keeps its rate"*); a host this client has never read
  keeps the client's fallback rate, and the log says that too. Neither is
  called a published rate, because neither was published — and the tick's
  own line names the cadence it followed, the host it read it from, and how
  old that reading is.
- **THE AGENT PICKS UP A REPLACED BINARY.** The agent is a long-lived
  process — that is what lets it pace itself — so an upgraded binary would
  otherwise leave it running the old one, and the old one keeps the old
  rule. It hands the process over to the binary that is installed (`exec`),
  so the estate is read by the binary on disk and the launchd job keeps its
  identity.

### Measured (2026-10-21, on the live estate)
- **BEFORE — the tick was the launchd interval this repo carried.**
  Measured on this machine from the `at` each kept answer carries (the
  epoch second the PASS STARTED — the moment the client itself measures
  its sampling rate against): **396 s**, against a `StartInterval` of 390.
  The same tick read from the cache's write times: **392 s, 393 s, 395 s,
  395 s, 395 s** — the write lands when the gather lands, and the gather
  takes a different number of seconds each cycle.
- **AFTER — the tick is the rate the published cadence implies: 445 s**
  (the rule, 450 s, less the five-second margin), measured the same way
  from the `at` the kept answers carry: **446 s**, **446 s** (the tick is
  445 s, and the second is the sleep's own overshoot).
- **THE CADENCE IT FOLLOWS, AND WHERE IT READ IT FROM** — the agent's own
  log line, every cycle:
  `tick every 7.4 min (445 s) · the shortest cadence any host published:
  every 15 min (900 s), read from health://latest on 198.51.100.5, 5 s ago`
  — the `900 s` is the estate's own published cadence (`cadence_s` in
  `health://latest`), not a number this repo carries, and the client keeps
  it at `rule_every_s: 450` — so its own warning does not fire.
- **THE FALLBACK, MEASURED** — the local host publishes no cadence (it has
  no health suite), so the agent's log carries, every cycle:
  `127.0.0.1 · the cadence could not be read: this client keeps its rate
  (every 7.5 min)` — the rate it was keeping, said in words, and not passed
  off as a published rate.
- **THE HANDOVER, MEASURED** — the agent noticed the installed binary had
  been replaced under it and said so: `the installed binary was replaced:
  this agent is now the new one`.

## v0.65.0 — a timed-out call reads as UNKNOWN, and the estate's other readings stand _(2026-10-21)_

### Fixed — the poll's timed-out call is a GAP in the reading, not a fault of the estate (servers ROADMAP E74)
- **THE LOCAL HOST'S READING WAS THROWN AWAY WITH THE CALL THAT MISSED
  ITS DEADLINE.** The launchd poll's local host failed intermittently with
  `tools/call: no answer in 20s` — **20 of 133 passes** in the poll's own
  log (measured 2026-10-21 at 16:38: **11** at a `tools/call` deadline
  and **9** at a `server/discover` one, so **15.0%** of the passes). A
  missed deadline ENDED the session, so the host's whole reading was
  discarded, the host was reported as failed, and the sections the estate
  had answered were never asked. The estate's health is read from these
  answers, so an intermittent local failure was an intermittent **blind
  spot** — and it was read as "a flaky tool", which is a failure that is
  not a fault.
- **A MISSED DEADLINE IS A GAP IN ONE ANSWER, AND THE SESSION SURVIVES
  IT.** A late answer carries the id of the request it answers, and this
  client matches that id — so a late answer is read and discarded, never
  taken for the next one. The old reason for ending the session ("a late
  reply could be mistaken for the next one's") could not happen, and
  paying for it was the whole of E74: the estate's other readings are
  read again. A test drives a server that answers late and reads the
  NEXT answer back, to keep the id match honest.
- **THE SECTION THAT MISSED IT READS UNKNOWN, AND NAMES THE CALL.** The
  frame draws `⚠ containers unknown: docker.containers: no answer in
  20s` — the TOOL is named, where the old wording named the JSON-RPC
  method (`tools/call: no answer in 20s`) and so named no tool at all: a
  log of timeouts said nothing about which call had missed its deadline.
  A section is now in one of three states and they are not the same:
  **ABSENT** (the host does not offer it, and says why), **FAILED** (the
  estate's own report — `failed: ...` — a finding), **UNKNOWN** (the
  answer did not arrive — `unknown: ...` — a gap, never an all-clear and
  never a fault of the estate).
- **THE HOST IS NOT FAILED, AND THE PASS IS NOT ALL-CLEAR.** The pass
  gathers the host, keeps the reading, and names the fact that is
  missing: `127.0.0.1 · gathered · containers unknown: docker.containers:
  no answer in 20s`. The pass's exit code is still a failure while a gap
  stands — a gap is not an all-clear, and a fresh answer that still
  carries one says so too.
- **THE 20-SECOND BUDGET IS THE ESTATE'S, AND IT WAS NOT RAISED.** The
  deadline is the estate's own (`OPS_TIMEOUT`), the agent was not given a
  longer or a second one of its own, and a missed deadline is reported
  rather than waited out.

### Measured (2026-10-21, on the live estate)
- **THE LOCAL HOST FAILED ON 20 OF 133 PASSES.** The poll's own log, read
  at 16:38: **20 failures in 133 local passes** — **11** at a `tools/call`
  deadline and **9** at a `server/discover` one — so **15.0%** of the
  passes (the finding recorded 17 of about 124; the log keeps growing and
  the ratio holds).
- **THE LOCAL CALLS ON AN AWAKE MACHINE NEVER MISS IT.** 100 runs of the
  local agent's `docker.containers`: **max 5.039 s**, **1** over the
  agent's own 5-second IO timeout (the daemon did not answer, and the
  tool said so), **0** over 20 s. 100 runs of `cron.status`: **max
  0.094 s**, **0** over 20 s. The 20-second timeouts in the poll's log
  are therefore not the call being slow — they are the **machine not
  answering within the estate's budget**, which is also why 9 of the 20
  failures were a `server/discover` deadline: the agent did not even
  answer the first request.
- **THE SAME ESTATE, THE SAME MISSED DEADLINE, TWENTY TIMES OVER.** With
  a local agent that answers everything except `docker.containers`, on
  the live estate, twenty passes each:
  - **before** (v0.64.0), **20 of 20**: `127.0.0.1 · failed: tools/call:
    no answer in 20s`, exit 1, and **no answer file at all** — the
    reading was discarded and the card went stale;
  - **after** (this build), **20 of 20**: `127.0.0.1 · gathered ·
    containers unknown: docker.containers: no answer in 20s`, exit 1, and
    the answer is **kept** — `cron` a value, `containers`
    `{"Unknown": "docker.containers: no answer in 20s"}`, and the
    absences keep their own reasons.
  - the frame it draws: `✓ cron 1 job ok` beside `⚠ containers
    unknown: docker.containers: no answer in 20s`.
- **THE GAP STAYS SAID WHILE THE ANSWER IS FRESH.** A pass that finds
  the answer it already has says so and names the gap with it: `127.0.0.1
  · already fresh · containers unknown: docker.containers: no answer in
  20s`, exit 1.

### Verified
- `tools/gate.sh --full` green (14/14); the Rust suite and the pytest
  suite as the gate of record ran them.
- The red before the fix: the four tests that carry E74 failed on the
  shipped behaviour — *"tools/call: no answer in 200ms"* (the tool not
  named), *"a missed deadline does not end the session"*, *"the section
  that could not be read does not say so"*, and *"the host was thrown
  away with the call that timed out"*.

## v0.64.0 — the kept catalogue is checked against the server's own DIGEST _(2026-10-21)_

### Changed — the kept list is checked against the server's WORD, not a guess (servers ROADMAP E72)
- **THE KEPT LIST WAS CHECKED BY A GUESS.** The client decided that its
  kept copy of a host's tool list was still the truth by INFERring it from
  two things it could see cheaply: the server's advertised **version** and
  the set of tools the server says it does **not** offer. Both are hints,
  not facts — and the guess was wrong often enough to measure: it sent the
  client back for the whole catalogue at every release, and **four of the
  last ten releases touched no tool table at all** (v1.99.13→14, 15→16,
  16→17, 17→18), so those downloads were needless — and, the other way
  round, a table that moved WITHOUT a release was invisible to it.
- **THE SERVER NOW PUBLISHES THE DIGEST OF THE EXACT LIST `tools/list`
  ANSWERS**, in `server/discover`, beside the absent map this client
  already reads: `dev.multitop/catalogueDigest`, the SHA-256 of the
  list's own canonical bytes, in the estate's spelling (`sha256:` and 64
  lowercase hex). That is the server's own word about the list it serves,
  and it is the fact the client checks its copy against — the server's
  half is `media_server` `7c3b02b1`, shipped there and not written here.
- **A DIGEST THAT MATCHES KEEPS THE KEPT LIST — ACROSS A RELEASE.** The
  version moving no longer costs a download: the digest says the list is
  byte-for-byte the one the client holds, so a release that touched no
  tool table leaves the catalogue alone (**149,997 B a gather** measured
  on the live estate today). The client asks for the list only when the
  digest says the list moved.
- **A DIGEST THAT CHANGED PUTS THE KEPT LIST ASIDE**, and the host is
  asked again — and this is the case the guess could not see at all: the
  same binary, the same absent set, a different digest. The frame says
  so: *"tool list: re-listed, the server's catalogue digest changed"*.
- **THE DIGEST IS REMEMBERED, NOT COMPUTED.** It is of the **whole** list
  — names **and** schemas — and this client keeps only the names, so it
  cannot compute it again: it keeps the digest it was **handed**, beside
  the list the word was given for. A digest over the names alone would be
  a smaller fact and a weaker one (a schema change would go unseen); the
  server publishes the stronger one, and the client takes it.
- **A DIGEST THE CLIENT CANNOT CHECK SAYS THE FACT IS ABSENT.** A server
  that publishes none — one too old to know the field, or the local
  agent, which publishes none — has said nothing about its list: the kept
  copy is then checked the OLDER way (the version and the absent set),
  the frame says *"the server published no digest"*, and **that is not an
  all-clear**: an absent fact is stated, never drawn as a copy-is-fine. A
  digest that is not in the estate's spelling is not a digest either, and
  is treated the same way.
- **AND THE CLIENT DOES NOT RE-LIST EVERY SESSION.** The absent digest
  does not turn into a download on every pass — that is the defect this
  closes, not a new one. A kept list taken before the server published a
  digest is put aside **once** (it cannot be checked), and the digest is
  remembered with the list from then on.
- **THE KEPT LIST IS STILL THE WHOLE LIST** — an optimisation, never a
  filter (E61's rule): every tool of it, every page of it, by name.

### Measured (2026-10-21, on the live estate and on the shipped binary)
- **THE ESTATE'S HALF OF THE BYTES**: the digest costs **+105 B per
  session per host** on the wire — measured on the live estate, the
  `server/discover` answer grew by exactly that on every host when the
  fleet shipped v1.99.21: **667 → 772 B** on `host-a`, **1,097 → 1,202 B** on
  `host-b`, **1,711 → 1,816 B** on `host-c` — and it saves the **149,997 B a
  gather** the version inference forced at every release: the three
  `tools/list` answers, 65,557 B on `host-a`, 51,716 B on `host-b`, 32,724 B on
  `host-c`. A release that touched no tool table now costs **315 B** (three
  digests) instead of **149,997 B** (three catalogues): **149,682 B a
  gather saved.**
- **THE CLIENT'S HALF, ON DISK**: the kept list grows by **87 B per host**
  (672 → 759 B on `host-a` — the 71-byte digest and the JSON around it) and
  the answer the poll keeps grows by **108 B per host per gather** (its
  catalogue field, 39 → 147 B — it now carries the proof). Neither is on
  the wire.
- **THE PASS, WITH AND WITHOUT THE KEPT LISTS**, measured with the
  counting shim in front of `ssh` (`tools/measure_poll.py`): **149,024 B
  a gather** with the kept list (no `tools/list` line in the per-answer
  table at all) against **299,023 B** with them dropped — the same
  149,997 B of catalogue, measured twice.
- **AND THE FRAME SAYS IT, ON THE LIVE ESTATE**: *"tool list: kept 24m
  old (window 1h), the server's digest matches"*.
- **THE MIGRATION, ON THE LIVE ESTATE**: the fleet shipped the digest
  while this was being written, and the lists this client had kept under
  the older servers carried **no digest** — so they were put aside ONCE
  (the one path where a kept copy cannot be checked at all), and the
  digest was remembered with the list from then on. Measured on `host-c`:
  the answer said `Relisted/Uncheckable` and the frame said *"the kept
  list carried no digest to check against"*; the next session said
  *"tool list: kept 4s old (window 1h), the server's digest matches"*,
  and the host was not asked for its list again.

### Verified
- `tools/gate.sh --full` green; the Rust suite green.
- The tests were **red first**: a changed digest did not put the kept list
  aside, a release that changed no tool re-listed the catalogue anyway,
  the digest was not kept with the list, and the frame said nothing about
  the digest — all four failed against the old code, and pass now.

## v0.63.0 — the Ops poll stops re-downloading the TOOL CATALOGUE _(2026-10-21)_

### Added — the tool list is kept, keyed to what determines it (servers ROADMAP E61)
- **THE OPS POLL PULLED THE WHOLE CATALOGUE, EVERY GATHER.** The list of
  tools a host offers is the biggest thing this client pulls off a host —
  **65,467 B on `host-a`**, 51,716 B on `host-b`, 32,724 B on `host-c`, measured on
  the live estate — and it is the SAME list every time: it changes at a
  RELEASE, not every six and a half minutes. At the scheduler's own rate
  (a pass every 390 s) that is **149,907 B a gather, 33.1 MB a day**, of
  one immutable list, over and over.
- **THE KEY IS (the server's advertised version, the set of tools it says
  it does NOT offer)**, and BOTH are read from the LIVE server on every
  session, so the kept list cannot hide a change: a release moves the
  version, and a host that gains or loses a tool moves the absent set. A
  kept list taken under another binary, or under another tool set, is put
  aside and the host is asked again — and the reasons the server gives for
  what it does not list are read live every session, so they are never
  the kept copy's.
- **THE SERVER'S OWN `ttlMs` BOUNDS IT** — an hour, for a list — so this
  client never keeps an answer longer than the answer's owner says it is
  good for. A window of zero is the protocol's "a live fact": there is
  nothing to keep, so there is nothing to use, and nothing is kept. A
  server that names no version is not keyed at all, so nothing is kept
  either: the version is the only thing that says which binary holds the
  tool table.
- **THE CACHE IS AN OPTIMISATION, NEVER A FILTER.** What is kept is EVERY
  tool the server listed, every page of them: a tool the kept list omitted
  would lose its section from the panel, and a list that kept only the
  first page would lose every tool on the second.
- **WHERE THE LIST CAME FROM IS ON THE PANEL.** The list is the panel's
  SHAPE — a tool the list does not name has no section — so the frame says
  it: *"tool list: kept 12m old (window 1h)"*, *"tool list: from the
  server (window 1h)"*, and, when a kept list was put aside, WHY: *"tool
  list: re-listed, the kept list was for 1.99.19, the server is 1.99.20"*,
  *"… the kept list had expired (2h old, window 1h)"*. A list nobody can
  date is a shape nobody can trust, and a list quietly replaced would hide
  the very thing the operator needs to know.

### Fixed — the kept lists cannot be taken for the answers
- **THE OTHER CLIENT READS THIS CACHE DIRECTORY TO FIND WHAT THE MONITOR
  KNOWS**, and it takes the FIRST file whose name holds the host — so a
  tool list kept beside the answer, named for the same host, would have
  been taken for the answer itself, and the parity check would have read a
  tool list where it expects the estate's own answers. The lists live in
  the cache directory's own `catalogue/` directory now: out of that
  reader's way, and the directory still holds one answer per host and
  nothing else.

### Measured, on the live estate (2026-10-21)
- **THE LIST, A GATHER:** `tools/list` costs **65,467 B** on `host-a`,
  **51,716 B** on `host-b` and **32,724 B** on `host-c` — **149,907 B** a gather
  across the estate.
- **THE PASS, BEFORE AND AFTER**, measured on the shipped binary with a
  counting shim in front of `ssh` (`tools/measure_poll.py`): the whole
  poll cost **298,728 B a gather** (66.0 MB a day) with the released
  client, and **148,817 B a gather** (32.9 MB a day) with the kept list —
  and the kept list is pulled an hour, not a gather (**3.6 MB a day**). So
  the poll's inbound bytes fall from **66.0 MB a day to 36.5 MB a day**,
  and the catalogue's own share from **33.1 MB a day to 3.6 MB a day**.
- **THE FALL IS THE CATALOGUE, TO THE BYTE**: 298,728 − 148,817 =
  **149,911 B** a gather, against the **149,907 B** the three `tools/list`
  answers cost on their own — and the warm pass's per-answer table has no
  `tools/list` line in it at all. The discover answer (667–1,711 B) is
  still read every session, because that is what says whether the kept
  list is still the truth.
- **A RELEASE STILL RE-LISTS**: every kept list was given another binary's
  version, and the next pass asked every host for its list again — the
  whole poll's bytes back to the cold figure (**298,726 B**) — and the
  client said why, in its own answer (*"Relisted — the kept list was for
  1.99.19-before-a-release, the server is 1.99.19"*) and on the panel
  (*"tool list: re-listed, the kept list was for 1.99.19-before-a-release,
  the server is 1.99.19"*).

### Reported, not written — the better place may be the server
- **THE CATALOGUE IS A PER-BINARY CONSTANT, AND THE SERVER KNOWS IT.** The
  estate's plan says the better place for this may be the server
  (`media_server`'s lane), and it is: the tool table is fixed in the
  binary, so the server could publish the list's DIGEST beside the absent
  map it already publishes in `server/discover` — a few dozen bytes — and
  then any client could check its copy against the server's own word
  instead of inferring it from the version and the absent set. That is
  reported to the estate's plan; **nothing was written in that repo.**

### Verified
- `tools/gate.sh --full` green; the Rust suite green.
- The kept lists are the client's own copy and nothing else: the cache
  directory still holds one answer per host, and the tool lists live in
  `catalogue/`, where the reader that looks for the answers does not look.

## v0.62.0 — the rate is READ from the estate, and the Ops frame can be PRINTED _(2026-10-21)_

### Changed — the client's sampling rate (servers ROADMAP E53)
- **THE RATE WAS A NUMBER COPIED INTO THIS CLIENT.** `MAX_SAMPLING_INTERVAL_S`
  (450 s) was half of a fifteen-minute publication, written down here, and
  the due rule and the staleness threshold were written against it. The
  estate's cron can move — and if it moved to every five minutes, this
  client would have kept sampling every 7.5 minutes and **neither** of its
  own staleness thresholds would have noticed. The server now publishes its
  publication cadence with the verdict (`health://latest`, beside the age:
  `cadence_s` and `cadence`), and this client **derives** its rate from
  what it read: half of the cadence the server published.
- **THE WARNING IS DRIVEN BY THE PUBLISHED CADENCE**, not by the local
  copy: a client that samples slower than half the cadence the server
  published says so where the verdict is shown — *"sampled every 15 min,
  server publishes every 5 min: two publications behind"*. The age on the
  line cannot say it: a verdict two publications behind looks exactly like
  a fresh one.
- **A CADENCE THE SERVER COULD NOT READ IS NOT A WARNING.** It is a gap in
  the reading, not a fault: the client says the rate could not be read
  (*"the cadence could not be read: this client keeps its rate (every 15
  min)"*) and keeps the rate it had.
- **THE STALENESS THRESHOLD FOLLOWS THE CADENCE TOO** — the published
  cadence plus a grace for a suite that is still running — so a verdict is
  stale against the estate's own publication, not against a number typed
  here.
- **THE CACHE CARRIES THE RULE AND THE TRUTH.** A kept answer holds the
  rate the client KEEPS (the rule) and the rate the answer was TAKEN AT
  (the rule, raised to the gap when the client missed its schedule). A
  missed cycle is not a new rate: a client that missed one must not keep
  sampling at half the rate for ever.

### Added — the Ops frame can be printed (servers ROADMAP O90)
- **`multitop --ops-frame <HOST>`** prints the Ops frame for one host,
  uncoloured: the same lines the Ops view draws, from this client's own
  answers (the cache the poll writes), and it asks the estate for nothing.
  The host is named by the name in its `[[servers]]` entry or by its
  address. The other client's parity check (`routines parity`) reads it
  through `--monitor-cmd`, so the two renderings can be compared without
  reading a terminal — the monitor draws its Ops view in its TUI and keeps
  no copy of it, so the check had to read the monitor's screen and say out
  loud that the rendered half was a stand-in.

### Fixed — a machine that declares nothing is not a fault (servers ROADMAP E26)
- **THE `vpn` LINE READ A HEALTHY MACHINE AS A FAULT.** The server's own
  reason for not offering `net.egress` reads *"the machine's instance
  declaration is missing or unreadable (…): its instances are unknown"*,
  and the monitor repeated it. E26's rule is that a machine which declares
  nothing has one instance — itself — and says so; the routines card says
  *"1 stack: adguard_server · no declaration"*. The monitor now says what
  it knows, in the card's words, and a declaration that EXISTS and could
  not be read still keeps the server's own reason — that one IS a fault.

### Measured, on the live estate (2026-10-21)
- **THE CADENCE IS PUBLISHED, on all three hosts:** `cadence_s: 900`,
  `cadence: "every 15 min"` (`host-a`, `host-b` and `host-c`, read over ssh with
  `resources/read health://latest`). The client's rate is therefore
  **450 s**, and the answers say so: `rule_every_s: 450`.
- **THE GATHERS A DAY: 221** per host — the launchd agent's tick is 390 s
  and every tick finds a gather due (measured over six ticks:
  **390–391 s** between them), against the rule's own floor of 192
  (450 s).
- **THE BYTES A DAY: 60.3 MB** across the estate, from **153,111 B**
  (`host-a`), **77,273 B** (`host-b`) and **42,341 B** (`host-c`) per gather —
  measured with `python3 tools/measure_gather.py <label> <ssh-target>
  <mcp-command>`, which asks the host's own `mcp_host` over ssh for exactly
  the requests the gather makes and counts the bytes each reply crossed the
  wire for.
- **THE FRAME FOR A HOST WITH NO DECLARATION** (`host-c`), from
  `multitop --ops-frame dnsbox`:
  `· vpn        no tunnel on this machine: adguard_server, no declaration`
  — where it read *"no Docker on this machine: no daemon socket; the
  machine's instance declaration is missing or unreadable
  (/home/ztomer/prj/adguard_server/config/instances.tsv): its instances are
  unknown"*. The machine's own facts are on the line above it
  (`· stacks     adguard_server: 1 instance, no declaration`), and the
  containers section still says whether the machine has Docker at all.

### Verified
- `tools/gate.sh --full` green (14/14); the Rust suite (1,794 tests across
  the workspace) and the pytest suite as the gate of record ran them.
- The other client's parity check now reads the monitor's RENDERED frame
  (`routines parity --monitor-cmd "multitop --ops-frame"`): **23
  differences across 3 hosts**, every one named, and the note that the
  rendered half was a stand-in is gone.

## v0.61.1 — the poll's rate lands INSIDE the rule, whatever the scheduler does _(2026-10-21)_

### Fixed — the poll's schedule
- **launchd's timer wheel has a granularity of its own.** Measured on this
  Mac on 2026-10-21: a 420 s `StartInterval` fired **425 to 470 s** after
  the last run, so the client's read rate was sometimes 7 minutes 50
  seconds — outside the rule's 7.5, and the card would have said so on the
  days it drifted. The agent's tick is now **390 s**, which puts every
  gather between 6.5 and 7.5 minutes: inside the rule every time.
- **THE DUE RULE FOLLOWS THE SCHEDULER.** The age a host must reach to be
  gathered is now 90 s under the poll's interval, so a tick that lands early
  still finds a gather DUE: the client's read rate cannot halve because a
  second was lost.
- **AN ANSWER SAYS WHEN THE CLIENT MISSED ITS SCHEDULE.** The rate an
  answer carries is the poll's own — unless the gap since the last answer
  is LONGER, in which case the gap is the truth. A client that slept
  through a cycle says so, rather than carrying a rate it did not keep.

### Measured, on the live estate (2026-10-21, after the fix)
- **The gathers:** every **390–450 s** on `host-a` (measured: 406 s between
  two gathers), against the retired rate's 30 s.
- **The answer carries 450 s**, so the aliasing warning stays silent
  because the client IS inside the rule — and it fires the moment the
  client is not.

### Verified
- `tools/gate.sh --full` green (14/14); the Rust suite (1,773 tests across
  the workspace) and the pytest suite as the gate of record ran them.

## v0.61.0 — the Ops poll is a JOB: it runs whether or not anyone is watching _(2026-10-21)_

### Changed — the Ops poll (servers ROADMAP E36)
- **THE POLL NEVER RAN.** It was spawned by the Ops VIEW's keypress and by
  nothing else, so the estate's fingerprint tools fired **0.3 a day** while
  the shared tools fired 87: the Ops view was shipped, installed, and nothing
  asked the estate for it. The code said so out loud — *"Polled every 30 s
  while the view is up, and never while it is not"* — so this was a design,
  not a bug, and the design was the defect.
- **THE POLL IS A JOB NOW.** `multitop --ops-poll` is one pass: it gathers
  the hosts whose answer is **due** and keeps what it found beside the
  config. `tools/install_ops_poller.sh` installs the launchd agent that runs
  that pass every 7.5 minutes. A pass that exits cannot be left half-dead;
  the next pass opens a fresh session.
- **THE RATE IS THE RULING'S.** DECISIONS D15 (owner, 2026-10-20): the
  estate publishes every 15 minutes, so a client reads at least every 7.5
  minutes. The 30 s rate is retired — it gathered **2,880 times a day**, ten
  times what the rule needs, and every gather moved the whole tool
  catalogue off the host. The interval is now DERIVED from the rule
  (`OPS_POLL = MAX_SAMPLING_INTERVAL_S`), so the two cannot drift apart.
- **ONE CARD, ONE READ OF THE ESTATE.** The answer a pass found is kept, and
  a host whose answer is younger than the interval is not asked again — by
  the pass, and not by the view either. The two pollers share one due rule,
  so the client's second reader costs the estate one read and not two.
- **THE ANSWER CARRIES THE CLIENT'S OWN RATE.** A client that samples
  slower than half the publication interval says so where the verdict is
  shown, on a line of its own (appended to the summary it was cut off by the
  panel's width, which left the meaning off the end of the sentence).
- **THE CACHE KEEPS THE SERVER'S OWN WORDS.** The raw answers are kept, and
  the client parses them when it draws: an answer read back from the cache
  is parsed by exactly the code that parses a live answer.

### Measured, on the live estate (2026-10-21)
- **One gather, in bytes the host sends:** `host-a` **128,455 B** (of which the
  tool catalogue is 63,749 B), `host-b` **75,574 B**, `host-c` **40,988 B**.
- **A day at the rule's rate** (192 gathers a host): `host-a` **24.7 MB**,
  `host-b` **14.5 MB**, `host-c` **7.9 MB** — **47.1 MB a day** for the estate,
  against **706 MB a day** at the retired 30 s rate: a fifteenth.
- **The client:** one pass over all four hosts is **0.55 s** of wall time, so
  **1.8 min a day** — against **26 min a day** at the 30 s rate.
- **The estate's own time** for one gather on `host-a` is **15 ms** of the
  server's own measurement (the audit log's `ms` column), so 2.9 s a day at
  the rule's rate.

### Verified
- `tools/gate.sh --full` green (14/14); the Rust suite (**1,772 tests**
  across the workspace), the pytest suite and the coverage gate as the gate
  of record ran them.
- **Each new behaviour was proven RED first**: the interval, the warning on
  the line, the due rule, the pass that gathers what is due, and the view
  that shows the answer it already has each fail with an assertion when the
  behaviour is taken away.

## v0.60.0 — the Ops view samples at TWICE the estate's publication rate _(2026-10-20)_
### Changed — the Ops view's health section (DECISIONS D15)
- **The owner's ruling, 2026-10-20:** *"don't we need to double the data
  polls at twice of routine's polls to keep with the sampling lemma?"*
  Yes. The estate publishes its health verdict every 15 minutes, and a
  client that samples at the PUBLICATION rate can ALIAS: its read can
  land just before a publication and then wait a whole cycle, so its
  verdict is two publications behind the truth.
- **THE OPS POLL IS NOT CHANGED.** The owner has not ruled on this
  client's interval, and E36 (the poll is not running) is not this
  release's to reopen. The Ops poll already samples every 30 s — far
  inside the rule — and the health section now carries the rule itself
  (`ops::MAX_SAMPLING_INTERVAL_S`), so a client whose interval was ever
  set too slow says so where the verdict is shown.
- **A client that samples TOO SLOWLY says so, in its answer** — not in
  silence. The age on the line cannot say it: a verdict that is two
  publications behind looks exactly like one that is fresh.

### Verified
- `tools/gate.sh --full` 14/14 green; the Rust suite, the pytest suite and
  the coverage gate as the gate of record ran them.
- **The Ops view still never runs the suite** — the same test as before.
- **Each new behaviour was proven RED first**: the sampling rule and the
  warning it carries each fail with an assertion when the behaviour is
  taken away.

## v0.59.0 — the Ops view's health verdict is the PUBLISHED one, and it is DATED _(2026-10-20)_

### Changed — the Ops view's health section (servers ROADMAP E12, the client half)
- **The verdict is READ, and it is the estate's own.** The Ops view already
  read `health://latest` and never ran the suite; what it did with the
  answer was to count the checks. It now carries the whole verdict: the
  machine's own freshness (`oldest_age`, in the SERVER's words — `13 min
  ago`), each check's own age, and the suite the verdict belongs to.
- **THE AGE IS ON THE LINE, and that is the point.** The clients read the
  PUBLISHED verdict instead of re-running the server's 50-check suite, so
  what the section shows is as old as the estate's last cron run. A reader
  that cannot date a verdict cannot tell a 3-minute-old answer from a
  29-minute-old one — and those are different answers about the same
  machine. So the age is on the line, in the server's own words (one
  formatter dates a verdict everywhere it is shown), and a verdict past the
  estate's interval says so and is NOT green.
- **THE VERDICT IS THE MACHINE'S PERIODIC SUITE.** The published table
  carries the DAILY checks' verdicts too, and those are a day old by
  design, so a count that included them would be paired with an age that
  does not describe them. The suite is the server's own answer
  (`health.list`), and the client asks: it never guesses which checks count.
- **A machine that published NO verdict says so** — `⚠ health no verdict
  published: nothing has run on this machine` — and it is never an
  all-clear: "could not ask is never fine", and an empty table is not a
  green tick.

### Verified
- `tools/gate.sh --full` 14/14 green; the Rust suite, the pytest suite and
  the coverage gate as the gate of record ran them.
- **The Ops view still never runs the suite.** A test drives `ops::gather`
  against a fake `mcp_host` and asserts that no request named
  `health.run_all` or `health.run` was made: the verdict is read, never
  run.
- **Each new behaviour was proven RED first** — the age on the line, the
  stale marking, the absent verdict and the narrowing to the suite each
  fail with an assertion when the behaviour is taken away.

## v0.58.1 — a status is an enum, and the frame's glyph is the renderer's _(2026-10-20)_

### Changed — the Ops view's models (servers ROADMAP E48)
- **A status travels as a STATUS, not as a word that can lie.** The owner,
  2026-10-20: *"V is a visual representation of a status. we should use
  enums, not utf symbols. it shouldn't be something we transport around."*
  The Ops view's models held their statuses as `String`s, and a string is
  compared as TEXT: `"ONLINE" == "ONLINE"` says a pool is whole, and a pool
  whose member is `REMOVED` says `ONLINE`.
- **OURS are enums, and a word we do not have is REFUSED.** The egress
  verdict (`confirmed` / `leaked` / `disagreement` / `unverified` /
  `unknown`) and the estate's verdict about a pool (`whole` / `not whole`)
  are the estate's OWN vocabularies — enums in the code, named words on the
  wire, and a word outside the set is a FAULT: the section is unreadable
  rather than read as some verdict it is not. The enum grows; the string
  does not.
- **A verdict's severity was a NUMBER wearing a status's clothes.** The
  bands were a `u8` compared with `max_by_key`, so "how bad is the worst
  verdict on this machine" was answered by arithmetic on a number rather
  than by asking a status. `Severity` is an enum now (`Ok` / `Unsettled` /
  `Bad`), ordered the same way, so the question is answered by asking it.
- **THEIRS stay open and are quoted VERBATIM.** ZFS's `ONLINE` /
  `DEGRADED` / `FAULTED` / `OFFLINE` / `REMOVED` / `UNAVAIL` / `SUSPENDED`
  and Docker's `running` / `exited` / `paused` / `created` / `restarting` /
  `removing` / `dead` and `healthy` / `unhealthy` / `starting` / `none`
  belong to OTHER programs, so they are parsed into enums AT THE EDGE —
  where the drawing happens — and each keeps an `Other(String)` arm: a
  closed list would make the answer fail its own schema the day ZFS adds a
  word, and the frame would show something the server never published.
- **THE FRAME'S GLYPH was already the renderer's, and still is.** `Tone` was
  the picture of a state, and the renderer chose it. This release moves the
  STATE out of the model and leaves the picture where it was — the same
  picture, drawn the same way.

### Verified
- `tools/gate.sh --full` 14/14 green; 1743 Rust tests (0 failed, 21
  ignored), 64 pytest tests and 40 subtests — the LIVE suite, against the
  real hosts — 0 failed; 96.34% of coverable lines (16070/16681).
- **The rendered output did not change.** Every frame line the suites
  assert — `✓ vpn        1 tunnel confirmed`, `✓ zfs        2 pools whole:
  pool0, pool1`, `⚠ stacks     …` — was authored against the OLD code and
  passes unchanged now; only the fixtures that BUILD the model changed,
  from strings to enum constructors. Three assertions were ADDED, for the
  cases the enums make explicit.
- **On the live estate, before and after** — the Ops view against `host-a`,
  `host-b` and `host-c`, through the crate's own `ops::gather` and
  `ops::render::render`, the same tree built at `6bd8d73^` and at
  `6bd8d73`: **the three frames are BYTE-IDENTICAL**, every glyph with it.
- **The two clients' vocabularies are the same WORDS** —
  `scripts/dev/check_client_vocabularies.py` in `media_server` compares the
  server's, this client's and the routines client's, and it is green: a fact
  cannot come back as `"ONLINE"` to one client and `"online"` to the other.

## v0.58.0 — the Ops view draws the machine's tunnel, its capacity and its stacks _(2026-10-20)_

### Added — the machine model in the Ops view (servers ROADMAP O92, the client half)
- **The machine's tunnel, with the stack that declares it.** `net.egress` is
  the estate's most consequential tool — where the tunnel exits, whether it
  LEAKED, and which stack owns it — and no client rendered it at all: the
  2026-10-19 incident was a tunnel in Zurich that every view called "fine",
  because no view drew one. The Ops view draws it now: the tunnel's
  container, the country it exits, the verdict, and the stack that declares
  it (`solver-vpn CH confirmed via solver`). The answer is a list, so a
  machine with two tunnels says so rather than hiding one, and a machine with
  none says so with the SERVER's own reason — never a green tick.
- **The machine's capacity.** The Ops view had the pools' state and no disk,
  no memory and no cpu: on the storage machine it could say "1 pool whole"
  and never how full the pool was. It draws the machine's free disk and the
  share used now — over the filesystems that count (each ZFS pool once, its
  datasets share its space), in the card's own arithmetic, so the two clients
  say the same number — and the machine's CPUs, its load and its memory, flat
  and unlabelled above the sections, the way the card keeps them.
- **The containers, one row per stack.** A machine may run several roots
  (`host-b` runs the storage root and the solver root), so the containers are
  grouped by the stack they belong to, each row with its count, and the
  containers in trouble named under their stack. The server resolves the
  instance on every row; the compose project label is the fallback.
- **The machine's name.** `[[servers]]` takes an optional `name`, and the
  banner says it beside the address (`archive (198.51.100.8)`). A card
  titled by a ROLE ("storage") that now carries the solver's cron announces
  the wrong owner.
- **One set of words with the other client.** The Ops view's sections are
  the estate's — the same ones the routines card uses — and no longer say
  `zfs.health` and `docker` where the card says `zfs` and `containers`. The
  pools' whole case says "2 pools whole: pool0, pool1" and not "ONLINE",
  which is the word that lies when a member is REMOVED.

### Fixed — a stated absence is not an alarm
- A machine with no instance declaration is not a fault. `host-a` — healthy,
  one instance, no `config/instances.tsv` — read `⚠ stacks media_server: the
  machine's instance declaration is missing`. A machine with no declaration
  has one instance (itself) and says so; that is a stated absence, and alarm
  is reserved for faults. It reads `· stacks media_server: 1 instance, no
  declaration` now. A declaration that EXISTS and could not be read, and a
  declared root that is not there, are still warnings — the two are told
  apart by the facts the server publishes, not by a flag.

## v0.57.0 — the Ops view reads zfs.health, and names it where the host does not _(2026-10-20)_

### Added — the Ops view's fifth section (servers ROADMAP O82)
- **The Ops view reads `zfs.health`**: a pool's name, its state, and the
  member that is not ONLINE — from the tool's own structured answer, never
  from `zpool status`. A pool that is not whole is drawn with the fault and
  what ZFS says to do about it (`✗ zfs.health 1 of 1 not whole`), so the
  2026-10-19 SUSPENDED pool on `host-b` — the one thing every other view of
  that host called "fine" — is visible to the client that was meant to show
  it.
- **A host that does not serve the tool says why**, in the server's own
  words (`· zfs.health no ZFS on this host: no /usr/sbin/zpool` on `host-c`),
  never a guess and never a green "none".
- **The section is named after the tool that answers it**, so the panel says
  whose answer it is showing.

### Fixed — the client and the local agent
- The client's comment claimed `mcp_host` published no absent reasons. It
  has, since its `dev.multitop/absent` meta landed; the comment now says
  what is true.
- The local agent names `zfs.health` in its absent map too, so this Mac's
  own panel says why the pools are not there instead of going quiet.

### Changed
- **The Android Gradle wrapper moves to 9.8.2** — the release the lint
  asked for (9.8.1 is refused by `AndroidGradlePluginVersion`). It was red
  on `main` before this change.

## v0.56.0 — the phone can pair, and the installer replaces the binary instead of rewriting it _(2026-10-19)_

Minor bump: the Android companion's pairing screen with its Keystore-sealed
store, and an installer that puts the new binary in place by rename.

**Upgrading:** the Android companion is new in this release, and it is the first
slice of it that talks to a server. Nothing on the desktop changes for you until
the read-only screens land (A2.5).

 — pairing in the Android app (ROADMAP A2.4)

- **The app pairs: scan the QR, or paste the string.** One Compose screen over
  the A2.1 pairing core, four honest states, each carried by a glyph and words
  and never by colour alone: `· Not paired`, `→ Pairing`, `✓ Paired to
  <host>:<port>` (with the certificate's `sha256=` for a human to compare
  against the server's line), `✗ Pairing failed: <why>`. CameraX 1.6.2 frames
  into ZXing core 3.5.4 with `ALSO_INVERTED`, so the light-on-dark code a dark
  terminal draws decodes as well as the dark-on-light one; the string can be
  pasted instead. Both go through `PairingPayload.parse`, so a wrong fingerprint
  is refused with its reason.
- **The pairing string is sealed under one Keystore key.** The canonical string
  (`PairingPayload.format`, byte for byte what the server prints) is sealed
  AES-256-GCM under a single Android Keystore key (alias
  `multitop-pairing-v1`), in one file in `noBackupFilesDir`; nothing in the
  clear, re-validated on every read, and an unreadable one (a lost key, a
  flipped bit) is reported and forgotten. Unpair deletes it. Proof:
  `QrDecoderTest` paints the QR the server really draws as a dark and a light
  terminal and decodes both, and calibrates that a stock reader finds nothing in
  the dark one; `PairingStoreTest` and `PairingControllerTest` hold the round
  trip, the absence of plaintext, unpair clearing, and a wrong key and a
  tampered file being unreadable. Not proven on a device: no phone or emulator
  is attached here, so the live camera path and the Keystore key are exercised
  only by building, not by a test.

 — the installer replaces the binary, it does not rewrite it

**Upgrading:** `./install.sh` now replaces the installed binary by rename instead
of rewriting it in place, so an install is a new inode every time. The old path
could leave a binary that macOS had already cached a signature for and then
SIGKILLed on every exec (exit 137); re-running the installer fixes that.

- **The installed binary is replaced by rename, never rewritten in place.** macOS
  caches a binary's code signature per vnode, and `cp -f` rewrote the executed
  file in place: the cache went on describing the old bytes and every later exec
  of that path was SIGKILLed (exit 137) -- the installed multitop was dead that
  way on 2026-10-19 while a copy of the same bytes ran. The installer now copies
  beside the target, signs the copy, and renames it over (a new inode, atomic),
  then runs the result's `--version`. Proof: `tests/test_install_replace.py`
  holds that a reinstall is a new inode that runs and leaves nothing staged (the
  old step kept the inode: 1173678144 -> same).

**Upgrading:** a `--serve` bound to anything but loopback now speaks **TLS only**,
with a self-signed certificate it creates once beside the token (`serve-tls.pem`,
`0600`) and reuses. Plain-HTTP clients of a LAN bind stop working; loopback binds
are unchanged.

 — `--serve` TLS, the server half of the Android companion's pinning (ROADMAP A2.3)

- **A LAN bind is TLS, a loopback bind stays plain HTTP.** On a LAN the bearer
  token and every response crossed the wire in the clear. The certificate is an
  ECDSA P-256 leaf (`CA:FALSE`), kept so the phone pairs once; a file others can
  open, or one whose key does not match its certificate, refuses to start rather
  than being replaced. Loopback keeps plain HTTP: the page at `/` and same-host
  `curl` are the one plaintext path, unobservable from another host. A plaintext
  request to the TLS port gets no HTTP answer. Handshakes run per connection,
  bounded and timed out, so a silent peer delays nobody.
- **The pairing string, printed to a terminal.** `multitop://pair?v=1&addr=...`
  exactly as the app parses it, with its QR code; the server reads its own
  string back by the app's rules before printing it, and says why when it cannot
  (a wildcard bind with no route, a hand-written token). A log gets the
  certificate's fingerprint, never the string, which carries the token. The
  `curl` line pins the key (`--pinnedpubkey`). A golden pair in
  `android/app/src/test/resources/` is written by the Rust tests and read by the
  Kotlin ones, so neither half can drift alone.

**Upgrading:** `--serve-token <TOKEN>` is refused. Put the token in a file only you
can read and pass `--serve-token-file <PATH>`, or pass nothing: `--serve` creates
`serve-token` beside the config file (`0600`) on first start and reads it after.

 — `--serve` before a second client exists to lose the token (ROADMAP A1)

- **The token lives in one owner-only file, not on argv and not in a log.** It
  reached three readers besides its owner: every local user via `ps` (it was a
  command-line argument), any service manager's log of stderr (`token=<t>` and a
  ready `curl` line on every start), and nobody at all after a restart, because a
  fresh one was made each time and the phone had to re-pair. A token file anyone
  else can open is refused with the `chmod 600` that fixes it; a hand-written token
  under 32 characters is refused. The token is printed only when stderr is a
  terminal; otherwise the banner names the file.
- **Authentication is a layer, default-deny.** Every path but the static index
  needs the token, unmatched ones included, so a new route cannot be added
  unauthenticated by forgetting a call, and an unauthenticated caller cannot map
  the routes. A 401 is one fixed body that echoes nothing the caller sent.

## v0.55.0 — the bench measures the code instead of the neighbours, and `render` stops rendering every frame twice _(2026-10-14)_

Minor bump: a real performance fix in the render path, a measurement that stopped
measuring the machine's load, and thirteen new gate floors a consumer can now tune.

**Upgrading:** `render` no longer renders every frame twice, which is a large win on
its own. The bench's budgets moved with it and are ~1.7x the new measurement, so a
deliberate 2x slowdown inside `render` is past both.

 — Phase 0 fallout (goh 0.27.0)

- **The latency bench measures the code, not the machine's load** (P0.7). It
  gated wall-clock frame render under 50,000 ns, which on this box is a gate on
  whoever else is running: the pre-push run at load ~35-65 read 54,976 ns on all
  three tries while the same tree alone read 33,919 ns fifteen minutes earlier.
  "Best of three" lowers the odds and does not change what is measured. The bench
  now runs ONE loop (`client_bench --only=decode|render --iters=N`) under
  `/usr/bin/time -l` and reports instructions retired, taken at N and at 2N so
  process start-up and set-up cancel. Across a 4x synthetic load the per-frame
  count moved 0.07%; wall time moved by tens of percent. Budgets are ~1.7x the
  measurement (decode 23,064 and render 566,614 instructions), and a deliberate
  2x slowdown inside `render` is past both.

- **`render` no longer renders every frame twice.** Found by the new bench gate,
  not by reading the diff: it went red at 1,134,630 instructions, which is the
  same code at almost exactly 2x. A `black_box(render_once(...))` throwaway had
  been left in front of the real call, so every production frame did the work
  twice. The gate is what made it visible and what pins it now.

- **Every scanner declares its floor** (P0.6). Thirteen `GOH_*_MIN_*` keys in
  `.gatesrc`, each at its measured read count, so a full-scope scan that stops
  reading its subject is red rather than clean. `GOH_SUBPROCESS_STDIN_MIN_CALLS`
  one past its count was proved to fail naming the key.

- **Every child process names its stdin** (P0.4): 39 calls across `tools/`,
  `tests/` and `scripts/` declared as `stdin=subprocess.DEVNULL` (a tmux or exec
  e2e child that must read the caller's terminal says so), with the floor at 42.

- **The gate's lock helper runs on goh's pinned interpreter** (P0.3), not bare
  `python3`.


## v0.54.0 — the local machine has an Ops view, and no section claims all is well over nothing _(2026-10-11)_

- **`multitop-agent mcp`: this machine's Ops view.** A local panel used to draw
  "no mcp_host command". The agent now serves MCP on stdio and lists only what
  the machine can answer -- `cron.status` from your launchd agents,
  `docker.containers` from the docker context's daemon (Colima is found) -- and
  says why each other section is absent. Register it with
  `claude mcp add --scope user mac -- multitop --agent mcp`.
- **An empty Ops section says so.** It used to read "✓ docker  0 running, all
  healthy", "✓ cron  0 jobs ok" and "✓ health  0 checks ok". Now: "no
  containers", "none running, N stopped", "no jobs", "no checks", on the quiet
  line. Re-check: a host you believed healthy because of a ✓ may have had nothing
  to judge.
- **The command bar is readable on dark terminals again** (broken v0.50.0 to
  v0.53.0: white on near-white, 1.02-1.73:1). Chrome ink is adapted against the
  surface it is drawn on, and the bar follows the theme.
- **apt's upgrade output no longer tears.** One escape reader (vte) serves the
  painter, the span renderer and `strip_ansi`; apt's pinned progress bar is a
  status line instead of text glued onto the next dpkg line.
- Gates: a failed commit gate prints the lines that name the failure; the e2e
  stale-binary guard reads cargo's dep-info; dependency currency is a ratchet
  (`tools/deps_ratchet.txt`, one entry: signal-hook 0.3, held by crossterm); the
  unchecked 1.85 `rust-version` is gone (the lock already needed 1.89), and
  `tools/check_msrv_claim.py` refuses a version claim no CI job builds.

## v0.53.0 — four majors moved, each proven where it touches the system _(2026-10-08)_

- **axum 0.7 → 0.8.** Route captures are `/{host}` now. The old test asserted a
  404, which an unmatched route also returns, so a broken route passed it; the
  new one asserts each handler's own error body (red with a route broken on
  purpose). The history route had no test at all.
- **dirs 5 → 7.** Both builds resolve the same path. The real vault is
  `~/.config/multitop/vault.bin`, derived from the config file and never from
  dirs, so no vault can move; a test pins the default path against the
  platform rule built from `$HOME`, not against dirs.
- **mach2 0.4 → 0.7.** It provides `mach_host_self` and `mach_port_deallocate`,
  so the agent's hand-written declarations are gone; a new test requires real
  CPU and memory figures from the macOS sampler, which nothing tested before.
- **zstd 0.13 → 0.14** (licence MIT → BSD-3-Clause, like zstd-safe/zstd-sys
  already were). 0.14 decoded all 9 history files the 0.13 build wrote.
- **signal-hook stays 0.3**: crossterm 0.29 (its newest) needs 0.3, and two
  versions in one graph make one type two types. `diag.rs` keeps its own
  thread so a dump works with the runtime stuck.
- `cargo update` in the workspace and `fuzz/`: 10 duplicate crate pairs gone.
- Hooks: the stock gates_of_heck delegates (O39); `check_codesign` builds the
  binary it checks instead of reading `target/`; CI checkouts no longer leave
  the job token in git config; early-exit consumers on a pipe read to
  completion.

## v0.52.0 — the gate is green, and it can now prove the binary is this build _(2026-10-05)_

**Nothing you use changes.** This is the currency and freshness pass: 115 test
assertions rewritten through one helper, a test leak fixed, three dependency
majors moved, and a new gate that fails when the installed `multitop` is not the
binary this source builds. Every vault on disk still opens -- there are tests
that pin the exact bytes now, which is the only reason that sentence is a
measurement rather than a hope.

### Fixed
- **A test could leak an `sshd`.** `ssh_tests.rs` reaped its child *after* a
  `write_all` that could panic first, so a failing write skipped the reap and
  left the upload script -- which starts an `sshd` and holds a port -- running on
  the machine. The reap is now a guard's `Drop`, which unwinding runs. It has its
  own test, because the house gate that caught the original cannot tell a guard
  from a wrapper (see `docs/roadmap.md`).
- **`painted_states` carried a `#[must_use]` that duplicated the return type's.**
  `Iterator` is already `#[must_use]`, so the attribute was a second copy of a
  property `impl DoubleEndedIterator` already had. Removed, not renamed.

### Changed
- **115 `assert!(x.is_empty())` sites are now one helper.** `clippy 1.99.0`
  (2026-10-01) added `assert_is_empty`, and the house added
  `check_no_empty_assert`, which also counts the message-carrying form clippy is
  silent about. Rather than 115 type ascriptions, `crates/testassert` is one
  `assert_empty!` / `assert_not_empty!` pair shared by all three crates. The
  failure line names the expression, which is what identifies which of a dozen
  assertions failed -- and it requires no trait of the value, because
  `mlock::LockedMemory` has no `Debug` on purpose (it holds a vault key) and
  `ratatui`'s `Modifier` has no `len()`.
- **`tower` 0.4 -> 0.5, `sha2` 0.10 -> 0.11 (with `hkdf` and `argon2`), `zbus`
  4 -> 5.** Each was pinned below a version the graph already resolved, so the
  tree carried two majors of one crate and the house gate calls that FATAL. No
  type crossed any of the three boundaries, and none does now. The lockfile's
  duplicated crates: **31 -> 16**, and every one of the sixteen is transitive --
  `secret-service 5.1.0` alone holds what is left of the 0.10 crypto generation.
- **`tools/check_doc_paths.py` no longer fails on a shallow clone.** CI checks
  out with `fetch-depth: 1`, so the checker could not see any deletion and
  reported six docs that correctly record a removal as broken. `main` had been
  red on CI since 2026-10-01 for that reason alone. It now refuses with the
  three commands that fix it, and CI fetches the history it needs.

### Added
- **`tools/installed_freshness.py`** — fails when the installed binary is not
  what this source builds, comparing **bytes**. The installed copy was 64,608
  bytes away from a fresh build of the same commit, with the same version string,
  because the stable toolchain was replaced after it was installed; no gate could
  see it, and every end-to-end suite was evidence about the wrong artifact. Runs
  on the pre-push list, because its subject is the machine's install.
- **Known-answer tests for the vault's key derivation.** Argon2id, the HKDF
  signing sub-key, the Ed25519 verifying key and SHA-256 are pinned to bytes
  computed from the *previous* dependency generation. Every other vault test is a
  roundtrip, which cannot detect a KDF change that makes existing vaults
  unopenable -- which is the failure a major bump actually risks.

## v0.51.0 — the remote MCP command is not a login shell _(2026-09-30)_

**If you configured an `mcp` command that needs a binary from `~/.local/bin`,
it may have been failing with `command not found`.** The docs, the example config
and the doc comment all said the remote runs the command "in the host's login
shell". It does not.

Measured on `host-a`, with a positive and a negative control:

```
zsh -l            -> PATH carries /home/ztomer/.local/bin
ssh host '<cmd>'  -> ~/.local/bin absent
```

`mcp::spawn::open` passes the command as a single `ssh` argument, so the remote
runs `$SHELL -c <command>` — not interactive, not a login shell. `~/.zprofile`,
where pipx adds its directory, is never read. Corrected in all three places the
claim appeared (`config.example.toml`, `README.md`, and the `types.rs` doc
comment) rather than the one the failing run happened to hit.

Also: `host-c` is not Pi-hole — it is AdGuard Home with unbound, no `pihole` CLI
and no `pihole-FTL`; only its old label says otherwise. Nothing in this repo
called it Pi-hole, so nothing changed here.

## v0.50.0 — every theme was illegible on a light terminal _(2026-09-28)_

**If you run multitop in a light-coloured terminal, your colours have changed**,
and the alert banner has changed most. Dark terminals are unaffected: the theme
values you had are the values you still have.

### Added
- **Background detection.** The client asks the terminal what colour it is
  (OSC 11), then `COLORFGBG`, then falls back to the theme's own keybar
  background, and adapts all eight palettes for what it finds.
  `multitop --print-background` reports which, and from which source.
- **`tools/light_terminal_check.py`** — runs the built binary in a pty and
  measures every colour it actually drew, on a light and a dark background, with
  a negative control that fails if the two arms draw identical palettes.

### Fixed
- **The alert banner was unreadable on a light terminal, and 1380 tests could not
  have told you.** The breach and warning branches hard-coded colour escapes.
  On a dark terminal those literals *are* the theme's values, so nothing looked
  wrong, and a literal does not pass through the adaptation layer, so nothing
  could fix it. Measured on the real app, the alert red came out at **3.14:1**
  on white — the only one of eight rendered colours under the 4.5:1 bar. Both
  branches now ask the palette.
- **The detected background reached nothing.** For one commit the client probed
  the terminal, stored the answer, adapted a palette for it, and then rendered
  with a view built *before* the probe ran. Everything was green and the app was
  unchanged. `tools/check_no_hard_coded_colour.py` now fails any colour literal
  in either render crate, and the wiring test drives `boot_app_with` and reads
  the `App`'s own view — a test that calls the rebuild itself would have proved
  the function works and not that anything calls it.
- **Four themes were illegible on their own background, not just on light.**
  Nord's gray, purple and red; Gruvbox's red; Monokai's red. Corrected, and the
  contrast table is in the detection record.
- **The OSC 11 probe accepted its own echo as a reply.** Terminal.app echoes what
  the app writes, so the "response" was the query. The reply is now distinguished
  from the echo.

## v0.49.1 — the release script and the docs could not be trusted _(2026-09-28)_

Housekeeping only. No behaviour in the shipped binary changed; the pane-width
fix, the mux-noise fix and everything in v0.49.0 are what this builds on. What
changed is that two of the things that certify the build were themselves wrong.

### Fixed
- **`RELEASE.md` step one named a script deleted on 2026-09-14.** "Run the gates
  first -- `python3 scripts/local-ci.py`" was correct the day it was written and
  wrong from the day after, with no signal: the file was eleven days past the
  script's death and every release in that window would have started with
  `No such file or directory`. Nothing in the repo could see it, because no gate
  looked. A doc that no longer applies is worse than no doc, because it is
  trusted.
- **`DEVELOPMENT.md` had the same defect, worse.** It told a reader to run
  `python3 scripts/release.py v0.23.0 --cut` in a copy-pasteable block --
  thirteen minor versions stale, and naming the second of two release tools.
- **A second release tool was still shipped, carrying the bug it was written to
  prevent.** `scripts/release.py` (429 lines) rewrote the Homebrew formula with
  `re.sub(r'sha256 "[^"]*"', ..., no count)`, which sets **every** `sha256` line
  in the file -- tarball and both agent binaries -- to the tarball's digest, and
  it had no concept of the agent resources at all. Used, it would produce a
  formula that installs and then fails every agent checksum. Deleted rather than
  fixed: the last release was cut with `release.sh`, this predates the change
  that made the formula carry agents, and the previous release tool
  (`local-ci.py`, retired 2026-09-14) was deleted for exactly the same reason --
  a second copy of a list, drifting.
- **`tools/check_no_emoji.py` no longer exists** and the development docs still
  named it. It moved to the shared house gates; the table now says so and where.

### Added
- **`tools/check_doc_paths.py`** -- a gate that fails when a doc names a path
  that does not exist. It found the two defects above on the real tree, which is
  the only reason to believe it works; the `--self-test` cases were all
  insufficient on their own, and calibrating against the real defect caught three
  design flaws in the checker itself (a code-fence-only scope that missed the
  prose the defect was actually in; a deletion exemption so permissive it
  blessed the very sentence it was written to catch; and a per-line marker test
  that could not see a marker three lines up a wrapped sentence).
  Scope is deliberately a floor: a path in a command, a "Key Files" label, or
  multi-segment prose in an instructing doc must exist, and a path git records
  as deleted is accepted **in prose only** -- naming a removed file in a command
  is wrong however true the removal is. The oracle is `git log
  --diff-filter=D`, not a hand-kept allowlist, so a new deletion needs nobody to
  remember the docs.
- **The roadmap is a backlog again.** It had accumulated a hand-over notes
  section that was 24 days stale and carried two wrong file:line pointers; those
  invariants live in `DEVELOPMENT.md`, which is where a developer looks. The
  mobile companion entry claimed greenfield while the serving half shipped
  (`--serve`, `--serve-token`, 404 lines of `/api/*`), and named a WebSocket
  transport for work that is an HTTP client.

### Removed
- **`scripts/release.py`** and **`scripts/clean_slskd_history.py`** (see above,
  and: the latter is a tool for a different project's slskd music server and has
  no referent in this repository at all).

## v0.49.0 — the upgrade stops being drawn 80 columns wide _(2026-09-27)_

### Fixed
- **The upgrade is rendered at the wrong width.** Every remote channel was
  handed the live pane size — Monitor, Docker, Fetch, Ops — and the two exec
  callers that draw into that same pane passed `cols: 80, rows: 24`. Measured
  on a live host over a multiplexed connection, `stty size` asked *inside* a run
  on a 199-column terminal answered `24 80`: `apt` laid out its progress bar
  and its "After this operation" table for eighty columns and the pane drew the
  result into two hundred. `journalctl -f` and `tail -F` were following a
  screen nobody was looking at. The pane's size is now a required argument of
  every exec spawner, so the next one cannot be added without deciding.
- **`ssh`'s own multiplexer chatter could be quoted as a diagnosis.** The rule
  that recognises it lived in the upgrade reader alone. A plain file at the
  `ControlPath` — measured on OpenSSH 10.3p1 — makes `ssh` print two lines
  about the socket and carry on unmultiplexed, and the other three readers of
  that pipe had never seen them: a monitor panel could be told
  `ControlSocket … already exists, disabling multiplexing` was the reason it
  went dark, those two lines could clear a genuine missing-agent report, and a
  failed upload quoted a full local path. One definition, beside the socket it
  describes, asked by all four.
- **The remote host's own verdict is no longer swallowed.** The old rule also
  matched `Connection to %s closed by remote host.` on a bare
  `contains("connection to") && contains("closed")` — the host telling us it
  hung up, which is exactly the diagnosis the rule exists to protect. The
  vocabulary is now built from the format strings in the `ssh` binary itself,
  so every phrase matched is one only `ssh` prints.
- **Three timing suites that fired under load, which is what the coverage gate
  caught.** A `sleep` standing in for "the loop has read the key" passes when
  the machine is quiet and fails when it is not — 6 of 20 warm runs on
  unmodified `main` for one of them — and one collector gave each message 5
  seconds and stopped collecting *silently* when the window closed, so a
  truncated list failed a later assertion about output that was never missing.
  Every wait is now on a condition: the key is re-sent until the loop's own
  durable record shows it acted, which is correct rather than a retry because
  the app defers a confirm until the credential lookup lands, so an early press
  is queued rather than lost.
- **`tools/lint_linux.sh` had never run here.** `cp -r` cannot stat git's
  fsmonitor socket through a bind mount, and the three commands shared one `&&`
  line, so the failure skipped only the `cd` and cargo then reported
  `could not find Cargo.toml in /tmp` — a message naming neither the cause nor
  the directory it was in. Now copies with `tar --exclude`, and says so when
  the copy produces no manifest. `✓ linux clippy clean` for the first time on
  a macOS checkout.
- **`brew upgrade` was broken by v0.49.0, for about ten minutes, and the
  release script is why.** The Homebrew transform paired a digest with a url by
  LINE ORDER — it armed `pending` on a url line and wrote the sha onto the next
  sha line. That works only while every url in the formula names the same tag,
  and two agent urls had been left at v0.47.3 by a release four versions
  earlier. So on v0.49.0 it matched nothing, changed nothing, and every
  assertion it had still passed: `pending` had simply never been armed. The
  formula shipped 0.49.0 digests beside v0.47.3 urls, and `brew fetch` refused
  it. The final check that should have caught it only looked for the *tarball's*
  old tag, so a different old tag walked straight past. Fixed in
  `tools/bump_formula.py`, which rewrites one resource block at a time by name
  with every count asserted, and requires every tag anywhere in the formula to
  be the tag being released. `tests/test_bump_formula.py` runs the v0.49.0
  input through both transforms: the old one ships the breakage silently, the
  new one repairs it.
- **Two constants claimed to be the resize debounce.** `consts::RESIZE_DEBOUNCE`
  said 250 ms; `run::RESIZE_DEBOUNCE`, which is the one the loop reads, says
  30 ms. Nothing referenced the first, and a reader asking "how long until a
  resize takes effect" in the constants file would have been wrong by 8×. Both
  dead copies removed with their duplicate `RECONNECT_BACKOFF`.

### Added
- `exec_window_test`: the child's own `stty size` has to report the pane it is
  drawn into, at a wide pane, a narrow one, and two at once.
- `ui::layout` pins the geometry for 1–9 panels: the published size is never
  larger than any pane it is drawn into, and for a single panel it is exactly
  the pane. Includes the one case where the render floor publishes more rows
  than the shortest pane has, which is a trade rather than an oversight and is
  now named as one.
- `check_magic_numbers.py` gained a `window` rule. The gate could not see this
  class at all: a struct field initialised to a literal is not a `let`
  binding, and none of its six rules matched one.

### Verified
- The upgrade's pty tracks the pane: 198×29, 118×39, 78×29, 58×29 on
  terminals of 200, 120, 80 and 60 columns, over a shared `ControlMaster`
  connection to a real host — against a hard `24 80` at every size.
- The multiplexer is not the cause of anything else here, and that was checked
  before anything was changed: cold, warm and deliberately-unmultiplexed
  transports deliver identical bytes on all three hosts (`test_exec_live.py`,
  9 tests / 36 subtests), and `ssh` writes nothing to stderr in normal
  operation. Recorded in `docs/detection-record.md` along with one
  measurement that was wrong and the reason it was.

## v0.48.1 — "unchecked", never read as unhealthy _(2026-09-23)_

### Fixed
- **The Ops view's containers line.** "host-a: 44 running, 33 healthy" read as
  eleven unhealthy containers; none were - eleven declared no Docker health
  check. The line now reads "N running, all healthy", or warns "N running ·
  H healthy · U unchecked" (a container nothing checks is a gap). Unhealthy
  containers are still named, each on its own line.

### Changed
- **Hooks.** The commit hook runs coverage and the ratchet through the
  gates_of_heck proven-step cache, so the push gate skips a step already
  proven on the identical tree; `tools/gate_lock.py` works in a git worktree.

## v0.48.0 — the Ops view _(2026-09-23)_

### Added
- **`p`: the Ops view**. Per host, what its
  `mcp_host` says that the agent does not stream: the last verdict of each
  health check (`health://latest`, never a suite run), cron jobs, container
  health (`docker.containers`), and the alerts its cron wrapper logged in the
  last 24 hours. Each section says why it is absent (a host with no Docker) or
  unreadable, and one failing never hides the rest. A container outside any
  compose project that exited 0 is a finished one-shot, not trouble - the
  routines follower's rule. `/` searches check, job and container names,
  alert subjects and a failed session's reason.
- **A stateless MCP client** (`mcp::client`, protocol 2026-07-28):
  `server/discover` first, every request carrying the version in `_meta`, no
  handshake; an older server is refused with the versions it offers. Each
  request has a deadline, and after a timeout or a closed pipe the session is
  not trusted again. The server is started by the host's login shell over the
  panel's ssh connection (`mcp` in `[[servers]]`); nothing listens.
- The poll holds one session per host, reopens a broken one on the next poll,
  and shows why under the last answer it had. It runs only while its panel is
  in the Ops view (`Tasks::retire_ops` after every key).

### Changed
- **No source file is over 500 lines any more.** `handle_key.rs`, `diag.rs`,
  `state.rs`, `keybar.rs` and `server.rs` were grandfathered over the cap by
  the LOC ratchet; each is now split by responsibility (`run/commands.rs`,
  `run/confirm_keys.rs`, `run/palette.rs`, `ui/keybar_confirm.rs`) or has its
  tests in a sibling `*_tests.rs`, and their ceilings are gone from
  `tools/loc_baseline.txt`.
- The palette's view words go through `execute_cmds` like the keys; its
  Docker and Fetch branches were copies of it.
- The narrow keybar sheds keys by NAME: its index list, coupled to the row's
  order by a comment, overflowed at 8 columns the moment a key was added.
- `Mode` lives in `src/mode.rs`.

## v0.47.3 — no lint suppression, unsafe scope as a gate, keyring 4 _(2026-09-21)_

### Changed
- **Every `#[expect]` and `#[allow]` is gone from the workspace; the house
  gate (`gates_of_heck` `check_no_allow.py`, policy of 2026-09-20) now
  refuses both.** About 150 sites across the three crates, each fixed at the
  finding rather than annotated: lossy `as` casts became `try_from` +
  `unwrap_or`, or go through the new `agent::conv` helpers (`unsigned`,
  `count`, `signed`, `single`, `whole_*`) which convert exactly via
  `num-traits`; exact float asserts compare with `partial_cmp`; functions
  whose body differs per platform are defined once per `cfg` (a synchronous
  Secure Enclave path returns `std::future::ready`, the Linux path stays
  `async`), so neither `unused_async` nor `manual_async_fn` needs quieting;
  `cfg_attr(..., allow(unused_mut))` became a per-`cfg` `let`; oversized
  functions were split into named stages (`run/handle_key.rs`,
  `run/event_loop.rs`, `app/apply.rs`, `config/load.rs`, `config_ui.rs`,
  `exec/pump.rs`, `render_layout.rs`, `password_actions.rs`, `run/spawn.rs`);
  bool clusters became small enums and structs (`Overlay`,
  `CredentialLookup`, `QuitFlags`, `SudoSigns`, `Sections`, `Handshake`);
  `vault::initialize` and `rebind_biometric` are synchronous (they never
  awaited). Every integration-test and bench crate root carries
  `#![cfg(test)]`, so clippy's `allow-expect-in-tests` applies to them as
  it always did to unit tests; test helpers that could fail return `Result`.
- **`unsafe_code` is no longer a workspace lint; its scope is a checker.**
  The agent and the vault are FFI by nature and carried a per-module
  `#[expect(unsafe_code)]` under a workspace-wide deny. `multitop` (no FFI)
  keeps `#![deny(unsafe_code)]` at both crate roots; for the other two,
  `tools/check_unsafe_scope.py` lists the eleven files that may contain
  `unsafe` with the reason each needs it, fails on any other file, and fails
  on a listed file that no longer has any (a ratchet both ways). Wired into
  pre-commit and CI; `check_gate_parity` keeps the two in step.
- **The host-wide `~/.cache/cargo-target` is no longer a root anything
  looks in.** It was the shared target dir until the 2026-09-20 build-dir
  layout; `build.rs` still searched it for an agent to embed (after the
  checkout's own `target/`, before auto-compilation), the `./multitop`
  wrapper and the tmux harness would run a binary from it, and
  `check_agent_version.py` compared against one -- which is how the
  empty-scope sweep found the checker failing on an empty tree with a
  0.47.2 agent still parked there. Every site now resolves only this
  checkout's target dir (`cargo metadata`, `CARGO_TARGET_DIR`, `target/`).
- **`fuzz/Cargo.lock` is checked `--locked`.** The pre-commit fuzz check
  ran an unlocked `cargo check`, which rewrote the lockfile during the
  0.47.3 commit and left the tree dirty behind a green hook. A stale fuzz
  lockfile is now a red step naming its fix (proven red, then green).
- **The bench gate is best-of-three.** One sample under load (57 us for a
  28 us frame render, right after the fuzz ASan builds) refused a push;
  a latency gate measures what the code can do, and a real regression is
  slow every time.
- **The enclave rebind is macOS-only at its call site.** The pre-push
  container lint (`tools/lint_linux.sh`) caught the non-macOS stub as
  `unused_self`; the repair now takes the vault by value and the one call
  is `cfg`'d, so there is no stub and no `mut` a platform never uses.
- **`release.sh`'s tap bump ran for the first time since it was written
  and failed twice on its environment, not the formula.** The Python
  transform sat inside `python3 -c "..."`, so the `sha256 "..."` regexes
  lost their double quotes to bash and the agent-sha line was never
  matched; it is a quoted heredoc now. Then `ruby -c` rejected the
  formula's em dash as an invalid multibyte character because the tool
  shell had no locale; it runs under `LC_ALL=C.UTF-8`. The tag, release
  and assets had already landed, so the bump was finished by hand-running
  the fixed tail; the next release runs end to end.
- **Vault moves from `keyring` 3 to 4, matching `multitop`.**
  The workspace carried two majors of one crate: `multitop` on 4 since the
  August dependency refresh, `multitop-vault` still on 3 with the old
  `apple-native` / `sync-secret-service` feature flags (names that no longer
  exist upstream; the platform stores are built in and Linux secret-service
  selection is the default). The vault now declares
  `keyring = { version = "4", default-features = true }`, identical to
  `multitop`, and both lockfiles drop the second graph: `keyring` 3.6.3,
  `dbus` / `dbus-secret-service` / `libdbus-sys`, `security-framework`
  2.11.1 and `core-foundation` 0.9.4. The keychain calls in use
  (`Entry::new`, `get_password`, `set_password`) are identical across the
  bump and the vault file format is untouched — existing vaults open as-is.

### Fixed
- **Tests name this build's agent through a seam instead of guessing where
  it lives.** `spawn_exec` / `spawn_local_agent` used to look for a
  `multitop-agent` beside or above the running executable — a guess that
  held for exactly one build layout (`target/debug/deps/<test>` under
  `target/debug/<bin>`) and broke silently on 2026-09-20 when cargo's
  intermediates moved to a separate build-dir: ten integration-test crates
  spawned nothing (`NotFound`, reported as if the agent had not been built)
  and one of them parked forever, which is what a "10-minute commit" was.
  The resolver now takes `MULTITOP_AGENT_EXE`, then this process when it is
  a `multitop` build (`--agent`), then `multitop-agent` on `PATH`; the tests
  set the seam to `CARGO_BIN_EXE_multitop` (`tests/common`), which cargo
  hands every integration test in every layout. `local_agent_test`'s two
  tests are un-ignored — they had never run and had rotted past the `Hello`
  frame the stream opens with.
- **`test_concurrent_upgrade_generations_isolated` cannot hang.** It looped
  on the channel until both generations reported *success*, holding its own
  sender, so a failed upgrade left it waiting forever. It records every
  outcome and asserts on both (proven: fails in 0.00s when the agent cannot
  spawn).

## v0.47.2 — upgrade stderr through the painter, finish routing shared _(2026-09-13)_

### Fixed
- **Update screen showed progress text in duplicate.**
  `tasks/upgrade.rs` sent stdout through the `Painter` (append vs repaint by
  cursor movement) but buffered stderr per line in `Report::errbuf` and flushed
  it as plain appends at end of run. `apt` writes its progress display to
  stderr, so every tick appended one more near-identical line — and out of
  order, after all stdout. Stderr now feeds the same shared `Painter` (one
  cursor: the remote pty has only one), styled red and routed with `paint_msg`
  exactly like `exec_runner`. `keep_stderr`, `Report::errbuf` and
  `MAX_UPGRADE_ERR_LINES` are gone; the ring cap bounds memory. `sudo_help`
  detection, connection-noise filtering and blank-stderr dropping moved with
  the bytes, pinned by e2e tests that print progress to stderr.
- **An unterminated final line was appended twice on the exec path.**
  `exec_runner::drain_stdout` sent the painter's `finish()` as a bare
  `AuxLine`, ignoring `back`/`erase_below` — a tool killed mid-write left its
  last line on screen via the open-line paint and got a second copy at close.
  The tail now routes through `paint_msg` like every other paint, and
  `drain_stdout` is generic over the byte stream so the case is tested with
  synthetic framed packets instead of a live run.

### Fixed — unbreak Linux CI, keep chunked markers, fix upgrade hangs & PTY sizing (bumped as 0.47.1, which was never tagged)

- **Lingering agent processes and stuck upgrade view on remote hosts.**
  Commands like `us;ud` that launch Docker containers or subshells leave open
  descriptors (PTY slave, stderr) inherited across forks. The agent's `pump()`
  loop previously waited indefinitely for descriptor EOF without checking if
  the parent shell had exited. `pump()` now actively polls `try_wait(child.pid)`,
  drains queued bytes, closes descriptors, and emits `ExecFrame::Exit`
  promptly when the shell process completes.
- **Double lines on `update-local` and live-rendered tables.**
  `run_upgrade` passed `cols: 0, rows: 0` in `ExecFrame::Request`, which clamped
  to `ws_col: 1, ws_row: 1` in the PTY. Terminal tools like `rich.live.Live`
  detected a 1-column terminal and wrapped character-by-character, breaking
  ANSI cursor rewinds (`\x1b[1A`) and duplicating every row in the log. PTY
  dimensions now default to standard 80×24 when 0, and `run_upgrade` sets 80×24
  explicitly.
- **Interactive pager hangs and unframed reads during upgradable package check.**
  On Ubuntu 24.04/26.04, `apt list --upgradable` run inside a PTY spawned
  `/usr/bin/pager` (`less`), hanging forever waiting for input. The command wrapper
  now exports `PAGER=cat`, and `spawn_upgradable_check` sets `DEBIAN_FRONTEND=noninteractive`
  and properly decodes binary framed packets rather than attempting raw stdout reads.
- **Linux CI compiled nothing since the lint opt-in.** Opting the agent into
  the workspace lints tripped `unsafe_code = "deny"` on the pre-existing
  Linux-only `malloc_trim` block, which had never been named in the
  module-attribute policy — so clippy, test, coverage and fuzz all failed to
  build. `monitor` (and the already-attributed but unlisted `proc_disk`) join
  the FFI module list.
- **A marker split across two reads after a progress bar was lost.** The
  sieve's hold-back length budget measured the whole partial instead of the
  post-`\r` state, so `…\r__multitop_sudo_failed__` arriving in pieces was
  flushed as output. The budget now measures the carriage-return state, with
  deterministic `sieve_test.rs` regression tests.

## v0.47.0 — two advisories, a lint policy, and a crate that was linting nothing _(2026-09-07)_

### Security
- **RUSTSEC-2026-0253: use-after-free in `lru`'s `LruCache::pop()`.** Fixed by
  moving off the affected version. This was sitting in the lockfile.
- **The yanked `chacha20` 0.10.1 → 0.10.2.**

Both were found by wiring `cargo audit` as a gate rather than running it by
memory, and by configuring it to actually bite: `cargo audit` exits 0 on
`unmaintained` and `unsound` findings, so a gate without
`[output] deny = ["warnings", "unmaintained", "unsound", "yanked"]` passes over
precisely the class it was added to police.

### Fixed
- **`crates/agent` was subject to NO lint policy and nobody could tell.** The
  workspace had declared `pedantic` and `nursery` from the start; a member crate
  applies that with `[lints] workspace = true`, and this one — the biggest, the
  one uploaded to every monitored host — never said so. It had accumulated **254
  findings** that every green gate had agreed were absent. There is no warning
  for this anywhere: cargo does not mention the omission and `clippy -D warnings`
  passes, because the crate genuinely has no findings at the levels it is subject
  to. Now gated by `gates_of_heck/checks/check_lints_optin.py`.
- **`make clippy-targets`: every SHIPPED target is linted, not just this
  machine's.** Clippy reports on the cfg it compiled for and is silent about
  every other, so a crate that is half `cfg(target_os = ...)` had a Mac checking
  one half and the ubuntu runner checking the other — neither failing on the
  other's code, and nothing comparing them. That found ten findings in `src` the
  host cannot see, plus two `#[expect]`s that were UNFULFILLED for linux-musl,
  which under `-D warnings` is an ERROR: **the agent's build was broken for the
  platform it ships to while every gate was green.** A missing target std is now
  a hard failure naming the `rustup target add`, never a skip.
- **A 619-line test file was bounded by nothing.**
  `crates/multitop/tests/event_loop_e2e.rs` was named in `.gatesrc`'s
  `GOH_LINE_EXCLUDE` (so the 500-line cap did not apply) and absent from
  `tools/loc_baseline.txt` (whose sweep is `crates/*/src` only), so neither the
  cap nor the ratchet applied and it could grow without limit. Worse, the
  baseline's own header asserted the opposite, so the document read as though the
  hole did not exist. Split into a directory target; the exemption is gone; the
  pairing is now enforced by `check_exclusion_has_ceiling.py`, run from
  `tools/ratchet_check.py` so the hook, CI and local-ci all get it.

### Changed
- **`clippy::pedantic` + `nursery` adopted across the workspace**, in staged
  passes with the count recorded at each: the machine-applicable fixes, then the
  judgement calls, then the libc FFI casts in `sys.rs` scoped narrowly rather
  than blanket-allowed. `lib.rs` was split because the ratchet was right about it.
- **Two forbidden `#[allow]`s deleted** and the wire encoder tightened. `#[allow]`
  is banned here in favour of `#[expect]`, which errors when its lint stops
  firing and therefore cannot rot.

### Removed
- **Three unused dependencies**: `tower-http` (multitop), `rpassword` and
  `core-foundation` (multitop-vault). Each verified by REMOVAL and re-checked
  against all three shipped targets, not by grepping for the crate ident — that
  grep has exactly the blind spot that makes the tool wrong on `serde_bytes`,
  which is reached only through `#[serde(with = "...")]` and is now recorded as
  an ignore with its reason.

## v0.46.2 — a push probe, and a gate run that can be watched _(2026-09-06)_

- `tools/push_probe.sh` checks what `git push --dry-run` cannot: that the remote is reachable, the
  credential works and the account may push.
- `scripts/local-ci.py` writes its output line by line, so a background run can be followed.

## v0.46.1 — releases build their agents after the version bump _(2026-09-06)_

- `release.py` builds the Linux agents after the bump and reports a failed push.
- The stale-binary check ignores `tests/` and `benches/`, which are never linked into the binary.
- Gate runs in one clone take turns, through a lock.
- `check_key_hints.py` also reads the help table, so a help entry cannot name a dead key.
- Test timeouts were raised for parallel runs.

## v0.46.0 — the keybar shows help, and progress tables repaint _(2026-09-05)_

- The keybar shows the help key, and the help overlay lists every command.
- **Progress tables were logged once per repaint.** A renderer that moves the cursor up after it
  draws put a 7-line table into the upgrade log as 77 lines. stdout and stderr now share one painter.
- `release.py` stops when it has no commits to list, instead of publishing empty notes.

## v0.45.1 — a restored view no longer waits forever _(2026-09-05)_

- **A restored Docker, Fastfetch, upgrade or alerts view could show "connecting..." forever**, because
  nothing starts its task at launch. Those panels now start in the monitor view.
- `install.sh` builds multitop and installs it into Homebrew's bin directory.
- `release.py` resumes a release of its own that stopped after the version bump.

## v0.45.0 — alerts, health, history on disk, and serve mode _(2026-09-03)_

- Alert thresholds for CPU, memory and disk in `config.toml`; a breach tints the panel header and `H`
  opens the alerts view. The filter takes `unhealthy` and `/regex/`.
- History is kept on disk for each host, and the graphs zoom.
- `--serve`: an HTTP companion with a bearer token.
- A help overlay, a command palette, focus on one panel, copying a host's address, and a layout that
  is remembered between runs.
- Process actions, an upgrade dry run and alert notifications.

## v0.44.2 — a stale agent cannot be embedded _(2026-09-03)_

- A release build stops when an embedded agent does not carry the workspace version, and the client
  no longer uploads the same stale agent over and over.
- `tools/check_agent_version.py` and `tools/check_codesign.py` are new gates.

## v0.44.1 — stored passwords survive the move to a vault _(2026-09-03)_

- A host the vault does not hold falls back to the OS keychain, a new vault is filled from the
  keychain, and unlocking loads the passwords into the panels.
- `build.sh` signs the binary with a stable identifier, so the keychain's "Always Allow" holds across
  rebuilds.

## v0.44.0 — client and agent agree on a version first _(2026-09-03)_

- Every stream opens with a `Hello` frame that carries the agent version, the protocol version and
  the oldest version it works with. The client never downgrades a newer agent. This ends a loop in
  which a rebuilt agent was installed again and again.
- The commit hook and CI run the file-length ratchet and the fuzz build; tag pushes are not gated.

## v0.43.0 — upgrades run over the agent's binary protocol _(2026-08-29)_

- The upgrade was the one channel sent as raw text, and `ssh` gave that text three different shapes.
  It now runs on a pty the agent owns and arrives as framed packets; the old transport is deleted.
- The protocol fuzzer covers the new frames.

## v0.42.1 — upgrade stderr and repaints _(2026-08-28)_

- The upgrade view handles stderr and repainted chunks correctly.

## v0.42.0 — every panel keeps its own generation _(2026-08-27)_

- The first monitor start reads the panels instead of the server list, with a regression test that
  switches views.

## v0.41.0 — stats update again after a view switch _(2026-08-27)_

- The monitor task is started with the panel's generation, which was hard-coded to 0, so remote stats
  update after the upgrade, Docker or Fastfetch view.

## v0.40.0 — credential reads leave the event loop _(2026-08-27)_

- Keychain reads run on a blocking thread, so a slow one no longer freezes the interface. An upgrade's
  confirmation waits until they finish.
- Quitting gives detached workers two seconds to end.

## v0.39.1 — the upgrade panel is an ordinary panel _(2026-08-27)_

- The upgrade panel no longer takes over the view for a moment.

## v0.39.0 — upgrade view fixes _(2026-08-26)_

- Fixed doubled output, repeated password prompts and leaving the upgrade view.

## v0.38.0 — the build finds its own agents _(2026-08-26)_

- `build.rs` finds the embedded agent binaries, and builds missing ones when
  `cargo-zigbuild` is installed.
- The target directory is read from `cargo metadata` instead of assumed.

## v0.37.0 — shared gates for coverage and file length _(2026-08-25)_

- The coverage and file-length checks run through gates_of_heck. Nothing in the program changed.

## v0.36.0 — stable Rust, and the house gates _(2026-08-25)_

- `rust-toolchain.toml` pins stable Rust. The fuzz check runs on nightly, with its sanitizer on.
- gates_of_heck runs in the commit hook and in CI, which is enabled again.
- The agent's Docker transport is its own module, and the test files over 500 lines were split.

## v0.35.0 — dependency majors _(2026-08-21)_

- aes-gcm 0.11, ed25519-dalek 3, rand 0.10, thiserror 2, zbus 5 and keyring 4. The vault's format is
  unchanged, so an existing vault opens as before.

## v0.34.3 — no change to multitop _(2026-08-10)_

- Adds one maintenance script, `scripts/clean_slskd_history.py`.

## v0.34.2 — the agent cleanup cannot delete every agent _(2026-08-09)_

- The command that removes old agents from a host's cache would have removed all of them, the one in
  use included, if run from a build with no embedded agent. It now does nothing in that case.
