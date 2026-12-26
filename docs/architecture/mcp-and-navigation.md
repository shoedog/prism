# MCP Server (`prism-mcp`), Shared Daemon & Navigation Queries

> Subsystem specifications referenced from `AGENTS.md` (loaded on demand).

## Whole-Repo Navigation Cache & Queries (`src/navigation/`)

Whole-repo `prism nav` indexes use a prism-owned per-repo cache at
`dirs::cache_dir()/prism/nav/<hash(canonical repo root)>/`, with `--no-cache`
and `--cache-dir` gating that navigation store specifically.
Navigation queries include `nodes-at`, `symbol-spans`, `callers`, `callees`, `ego`,
`module-deps`, `repo-map`, `dfg-stats`, `routes`, and the `onboard` report, also available as `nav_onboard` over MCP.
`module-deps`/`repo-map` live in `src/navigation/module_graph.rs`; onboarding report
construction and rendering live in `src/navigation/onboarding.rs`. `onboard --out` is explicit create-new-only
output and must never overwrite an existing file.

For JS/TS `new C()` sites, `onboard` adds `calls.js_new` with `sites` and `linked`. Its
other counts, `calls.exact_edges` too, leave constructor sites and links out in JSON and Markdown.
`call-stats` reports `js_new` with refusal counts, and `--dump-sites` emits `js_constructor_site`
rows for individual sites.

## MCP Adapter, Startup/Idle Modes, Transport, Shared Daemon & Shim (`crates/prism-mcp/`)

### MCP Adapter

> **User-facing install/usage guide:** [`docs/MCP.md`](../MCP.md) — `claude mcp add` / Codex / Kiro
> wiring, cache warming, the gotchas, and the bundled agent **skills** in [`skills/`](../../skills/)
> (`prism-code-navigation`, `prism-code-slicing`). This section is the architecture notes.

`prism-mcp` is a local stdio MCP server, the `crates/prism-mcp` workspace member (library `prism_mcp`,
binary `prism-mcp`, integration tests `crates/prism-mcp/tests/mcp`). It depends on `prism` as a library,
and the `mcp` cargo feature no longer exists (#731). Run it with:

```bash
cargo run -p prism-mcp --bin prism-mcp -- --repo /path/to/repo
```

On macOS it re-execs before dispatch with `MallocSpaceEfficient=1` unless the caller already set it or `PRISM_MCP_MALLOC_SPACE_EFFICIENT=0` opts out; see the environment table in `docs/MCP.md`.

The `macos-footprint` CI job runs allocator tests and an ignored idle-unloaded footprint guard; see `docs/MCP.md` for the local command.

Startup modes: by default the repository index is built on the first valid `tools/call`
(`initialize`, `ping`, and `tools/list` never start it, so a client that only handshakes costs
a few MB); `--warm-at-startup` starts the background build at process start; `--eager` builds
before answering `initialize`. See `docs/MCP.md`. `--shared` (opt-in, Unix) serves through the
shared per-repository daemon instead of an index of the process's own (the shim, below).

The server exposes ten tools. The six graph and evidence queries, `nav_onboard`, and `taint_reaches`
return Markdown in `content[0].text` by default. Programs can request `format: "canonical_json"` for
JSON text and must do so if they parse the text of `taint_reaches` as JSON. `nav_symbol_spans`
and `refresh_index` always return JSON text.

Programs that read `structuredContent` from default answers need `PRISM_MCP_STRUCTURED_CONTENT=always`.
Only that setting sends the copy, and it applies per connection, including through the shared daemon.
The server measures the result in that connection's mode, so only the copies sent use the wire budget.
Claude Code 2.1.357 gave the model the structured copy when one was present (#1165).

The text limit for Markdown views defaults to 32,000 bytes. A cut answer gives the shown and total
counts and one next step. It can suggest raising `max_view_bytes` or `max_results` when that would
show more, or narrowing the query when the server cap cuts it. A very small limit can leave only a
short notice. The view and wire budgets reserve room for a stale notice on stale answers.
Callers and callees count matches, since one call site can match multiple targets. Compact rows
without a note indicate exact static resolution.
The graph and evidence fitter checks candidate size in `crates/prism-mcp/src/evidence_view_fit.rs`.
`freshness.rs` adds the stale notice as the final section of a Markdown answer.

`agent_json` is still accepted by the six graph and evidence navigation tools.

- `nav_nodes_at` — evidence for a repository file and 1-indexed line.
- `nav_symbol_spans` — exact read-only callable coordinates without source text.
- `nav_callers` — incoming callers for a symbol or location seed.
- `nav_callees` — outgoing callees for a symbol or location seed.
- `nav_ego_graph` — local graph around a symbol or location seed.
- `nav_module_deps` — outbound module dependencies for one file.
- `nav_repo_map` — whole-repository module dependency graph.
- `nav_onboard` — repository overview and suggested next queries.
- `taint_reaches` — forward taint reachability from a seed.
- `refresh_index` — re-indexes the repo snapshot for this server session.

Build, test, or lint MCP code with `-p prism-mcp` (or `--workspace`); a bare root
command covers the default members only, `prism` and `prism-review`.

`Evidence` also has an additive optional `reasoning` field. It is omitted when
absent so existing navigation and diff-review output remains byte-compatible.

Transport layout: `crates/prism-mcp/src/framing.rs` holds the newline-delimited JSON framing as one generic
`LineTransport<R, W>`; stdio and the Unix-socket `UnixStreamTransport` are instantiations of it.
`crates/prism-mcp/src/transport.rs` splits a message into `handle_control` (lifecycle, `tools/list`, call
validation; needs no index) and `dispatch_tool_read` / `dispatch_tool_refresh` /
`dispatch_tool_auto_refresh` (shared versus exclusive access to the provider). Output settings are
an explicit `ConnectionSettings` (`crates/prism-mcp/src/settings.rs`), resolved from the environment once per
server, so an invalid `PRISM_MCP_*` output value warns once, at server start, not once per call.
`tests/fixtures/mcp/golden/` pins the in-process server's stdout; re-record with
`PRISM_MCP_BLESS_GOLDEN=1 cargo test -p prism-mcp --test mcp golden_transcript_test` only for a
change that is meant to alter tool output, and say why in the commit.

Shared-mode building blocks (`crates/prism-mcp/src/shared/`, Unix only; the daemon and the shim that use them
are later slices): `identity.rs` computes the daemon identity key, a SHA-256 over the canonical
repo root, its device and inode, the build identity, the shim–daemon protocol version, the
canonical cache base and the refresh policy; `cache_base.rs` gives `CacheMode::Default` and an
explicit `--cache-dir` one canonical spelling before the directory exists; `runtime_dir.rs`
resolves `$PRISM_MCP_RUNTIME_DIR`, else the user runtime directory, else the temp directory,
joined with `prism-mcpd`, and validates it on every use (a real directory, owned by the current
user, mode 0700, no access control list on macOS, and nothing on its resolution that another user
could replace by owner, mode bits or list, which `dir_chain.rs` walks; this is hardening, and the
guarantee between users is the peer-uid check the daemon and the shim make); `paths.rs` names a daemon's files by the key's first 16 hex digits and enforces
the 103-byte socket path limit; `preamble.rs` and `preamble_reader.rs` encode, decode and read the
one-line `HELLO` / `READY` / `RETIRING` / `BUSY` / `MISMATCH` exchange (4 KiB bound, one accepted
spelling per message). Settings a client sends in the preamble are a `ClientSettings`
(`crates/prism-mcp/src/settings.rs`), whose constructor refuses a result cap below the floor and a first-call
wait above 600 s. A change to what goes into the key or to the preamble's wire text bumps
`SHARED_PROTOCOL_VERSION`.

Shared daemon (`crates/prism-mcp/src/daemon/`, Unix only; `prism-mcp daemon --repo X [--cache-dir D]
[--refresh-policy P] [--warm-at-startup] [--idle-ttl S] [--max-clients N] [--key HEX]
[--index-idle-secs S] [--index-idle-pressure-relief]`, internal,
started by `prism-mcp --shared`): READY/STATUS expose effective `index_idle_timeout_secs`, `index_idle_pressure_relief` and the distinct `unloaded` build state under protocol/control version 2.
`coordinator.rs` holds `DaemonState`, which is a control plane
(`Mutex<ControlState>` and one `Condvar`: the build phase `Idle | Building | Ready | Failed`, the
attempt count, the parked calls, the generation of the provider in the slot) and a provider slot
(`RwLock<Option<SessionProvider>>`). `ensure_serving` (production; `ensure_ready` is test-only) picks its build attempt once and waits for
that attempt only, up to the connection's `ConnectionBudget` (`budget.rs`: one deadline per
connection per attempt, and the outcome of the attempt it last joined); it is answered from that
attempt's own `AttemptOutcome`, written once, whatever the phase has become since. A connection
that stopped waiting before its attempt failed hears that failure on its next call before
anything is started (the in-process server's `warming`, `build_failed`, retry). A failed attempt
is retried by the next call from a connection with no unheard failure, once however many calls
arrive, and the build thread puts the provider in the slot and records its generation
before it announces `Ready`. The generation is recorded under the slot's write guard at
publication and after every exclusive access, so it is the slot's whatever the phase. Lock order: code holding the control lock
does not touch the slot; code holding the slot may take the control lock. A panic in a query or
a refresh (`read`, `write`), on the build thread, or in the control plane (`ensure_ready`,
`status`, the `--warm-at-startup` start), and a lock found poisoned, end the daemon through
`Parts::on_fatal` (`fatal.rs`: a `FatalOnUnwind` guard made right after each entry takes its
lock; production `abort_daemon` writes one line to stderr and
aborts, so every attached client sees its connection end); nothing is read through a poisoned
lock, and a test installs a `FatalLog` instead of the abort. Time is the injected
`Clock` (`clock.rs`), so tests move a manual clock and never sleep to order events.
`control.rs` holds the types the control lock guards (`BuildPhase`, `ControlState`,
`AttemptOutcome`, `BuildStatus`) and `Answer`, what `ensure_ready` tells a call: `Ready`,
`Warming`, `Failed` with the call's own attempt's error, or `Superseded` when that attempt
failed and a later attempt is already building; when a later attempt has already published the
index, a call whose attempt failed is answered `Ready` and served (the pure rule `answer_for`).
`connection.rs` serves one admitted connection (`serve_admitted`, which first sets the stream
blocking with no read timeout): `transport::serve_loop`, the
frame loop the in-process server also runs, then `handle_control` with no lock, then for a tool
call `ensure_ready` followed by `dispatch_tool_read` under the slot's read lock, or
`dispatch_tool_refresh` / `dispatch_tool_auto_refresh` under its write lock. Nothing is served
from the slot before `ensure_ready` has answered `Ready`. A query sees the whole provider, so
stale evidence a refresh recorded outranks a clean stamp probe for every client. Before the
index is ready a call gets the in-process server's `warming` or `build_failed` result; a
`Superseded` call gets the daemon's own retryable `indexing` status (retry in
`INDEXING_RETRY_AFTER_SECS`; ignore it if a retry already succeeded), which the in-process
server never sends. Under an automatic refresh policy a query that found the index stale asks
the read's question again once it holds the write lock: one that now finds the index current
(another client refreshed in between) is answered as a read, so clients that race on one stale
index refresh it once, and one that still finds it stale (sticky evidence included) refreshes.
The query after a refresh runs under the same write lock, so a response and the refresh
generation it reports are one snapshot's. No lock is held while a response is written: a client
that stops reading stalls only its own connection. A panic anywhere else on a connection's
thread (framing, the readiness answers, writing a response) ends that connection only:
`serve_bounded` turns it into an error and the daemon goes on.
Admission and retirement (`admission.rs`) are entries of the control plane: each takes the lock
through `DaemonState::control_plane`, whose `ControlPlane` makes the panic guard right after the
lock. Pending and admitted connections are counted together against `--max-clients`; the idle
time counts from the moment both reach zero (or from the first decision, for a daemon nobody
reaches); the drain decision is taken once (idle TTL passed with no build running, or forced)
and the socket's unlink runs inside it, so nothing is admitted after it. A warm daemon's
connection starts holding the startup attempt (`budget_for`), so a startup build that failed
before its first call is reported as the in-process server reports it. `files.rs` owns a key's
files: the owner lock (`flock`, held for the daemon's life; a second claimant is told `Taken` and
touches none of the owner's files), the socket (a stale one is replaced by the owner, and the
owner removes it only while it is still the one it bound), and the pid file; every file but the
socket is opened through the validated runtime directory's descriptor with `O_NOFOLLOW`, and lock
files are created with `O_EXCL` and never removed.
`server.rs` is the accept loop, one thread polling the listener and every pending connection:
a peer of another uid (`peer.rs`) is dropped before any reply and never counted; a pending
connection's `HELLO` is read from a non-blocking socket against its own deadline (10 s) and
answered `READY` (then a worker thread runs `serve_admitted` and releases the admission when it
returns), `MISMATCH` (another identity or protocol version), `BUSY` (over `--max-clients`), or
nothing (a refused line). The root's device and inode and the daemon's own files are checked on
every admission and every 5 s; a change, SIGTERM/SIGINT, or the idle retirement drains the
daemon: socket unlinked under the control lock, `RETIRING` to everything still pending or queued,
pid file removed, owner lock released, exit 0. `run.rs` is `run_daemon`: resolve the identity
(refusing a `--key` that differs), own the key or exit 0 silently, bind, write the pid file,
serve. `log.rs` caps the daemon's own lines (log truncated at start over 1 MiB, capped at 8 MiB).
While its builder runs the daemon leaves `<key16>.build` (`files.rs::BuildMarker`, set and cleared
around the builder by `run.rs::marked`, removed at release); a daemon that dies during its build
leaves it. The marker shares a fence with `DaemonFiles`: release (or drop) sets it under its lock
before the owner lock is released, so a released daemon's late `set` or `clear` does nothing.
An operator's control line (`shared/control.rs`; spec §4.7) is answered in place of a `HELLO`:
`STATUS {"control":1}`, or `SHUTDOWN` naming one instance by identity, pid and start time (the
exchange has a version of its own, not in the identity key, so an operator tool can ask a daemon
of another build). The daemon answers one `STATUS` line (instance, root, build identity, clients,
build state, idle time, whether a shutdown is requested), or `RETIRING`/`BUSY`, and closes; the
connection is never admitted, and `admission.rs::control_exchange` takes it out of the pending
count without restarting the idle time (`quiet_since`), so a probe does not keep an idle daemon
up; a control line whose read completes across its handshake deadline is dropped the same way, unanswered
and with nothing recorded. A connection that ends before its line is whole, or whose line is
neither a control line nor a `HELLO` (which is what a daemon built before this exchange makes of a
`STATUS`), is treated as a client's and restarts the idle time. A `SHUTDOWN` for this very
instance makes the daemon drain once nothing is admitted or pending, whatever the idle TTL or a
running build (`StopReason::Shutdown`); until then it goes on admitting new clients, and it never
disconnects one.

Shim (`crates/prism-mcp/src/shim/`, Unix only; `prism-mcp --repo X --shared [--daemon-start-timeout S]
[--idle-ttl S] [--max-clients N]`; `--shared` with `--no-cache`, `--eager` or `--owner-*` is a CLI
error, and `--standalone`, the default, changes nothing): `connect.rs` makes one attempt to
reach a daemon: connect without blocking (`socket.rs`; a full listen backlog fails at once), check
the peer's uid (`daemon::peer`; a peer of another uid is refused before anything is sent), send
`HELLO`, and read the one reply line with every byte's read bounded by the time left to the shim's
one deadline and no line accepted after it. `READY` for this key reaches it (the socket's timeouts
are cleared); `RETIRING`, an end of stream or a reset before a reply, a failed connect, or no reply
by the deadline are transient; `BUSY`, `MISMATCH`, `READY` for another identity and an unreadable
line are refused (fail closed). `arbitrate.rs` is the start protocol: the socket first; then the
start lock (`<key16>.start`); under it the socket again, then the owner lock: held means a live
daemon (poll every 10 ms; never touch its files), free means none (holding it, remove the stale
socket, pid file and build marker, release it, start a daemon through the `Starter` seam). While a
started daemon neither answers nor ends the owner lock is not looked at again; one that ends 0
before `READY` lost the key (look again), one that ends otherwise fails the start. A free key with
a build marker is a daemon that died during its build: the first shim to see it records the
sighting in the marker, and the key is not restarted for 60 s from that sighting (the restart bound
for a build that keeps dying, however long it runs). `key_files.rs` opens the key's files through
the runtime directory's descriptor with `daemon::files`' functions. `spawn.rs` starts `prism-mcp daemon` from the
same executable with the shim's canonical root, cache base, refresh policy, full key and resolved
`--index-idle-secs S` (including zero), plus `--index-idle-pressure-relief` when requested (and
`--warm-at-startup`, `--idle-ttl`, `--max-clients` when the shim has them), in a session of its own
(`setsid`), from `/`, standard input null, output appended (`O_APPEND`) to `<key16>.log`, without
`PRISM_NAV_EDGE_CACHE_LOAD_DIRTY`. `diagnostic.rs` writes the one fail-closed line (reason, key,
runtime dir, socket, pid file contents, log, and the `--standalone` invocation carrying the selected
idle seconds and relief intent, named for failures
before the key is known too; control characters escaped); exit 1. `pump.rs` carries the session
byte for byte: the client's end of input half-closes the socket and the daemon's last responses are
still delivered (exit 0); a daemon that closes first ends the session (exit 1) and the shim never
reconnects. `run.rs` is `run_shim`; on `READY` it writes `prism-mcp: shared daemon pid N (started
T, generation G) at <socket>; index STATE; index_idle_timeout_secs=S; index_idle_pressure_relief=B`
to stderr. A differing applicable request adds one mismatch line naming effective/requested
seconds (and relief when it differs), keeping first-spawner policy; inapplicable relief gets the unused note.

The operator's commands (`crates/prism-mcp/src/shim/`, clients of the same sockets and files; spec §4.7):
`prism-mcp daemon-status [--repo X [--cache-dir D] [--refresh-policy P]] [--runtime-dir BASE]
[--timeout S]` (`status.rs`) lists every key in the runtime directory: a daemon that answers the
control exchange (`control.rs`) with its status; one that does not (its connect error or why it
gave no reply), through its locks (the owner lock only under the start lock, each for a moment,
`under_locks`); what a dead daemon left, with its build marker's restart time (the marker is read
without waiting, a regular file only, 256 bytes at most: `KeyDir::read_build_marker`, which the
shim uses too); keys with nothing but lock files and logs in one count line; a key that cannot be
looked at on a line of its own, with exit 1 (only a missing file is absent: `present`). It never removes anything. `prism-mcp daemon-shutdown --repo X [--cache-dir D] [--refresh-policy P]
[--runtime-dir BASE] [--pid N --start-time T] [--timeout S]` (`shutdown.rs`) asks the instance a
status exchange has just shown (or the one named) to drain, and when it had no client waits for
its pid file to go; a socket that refuses connections is no daemon only when nobody holds the
owner lock; exit 0 when that instance no longer serves the key, or has accepted and drains after
its clients; exit 1 when it could not ask, the reply to its request was lost (the request may
have been recorded), or it did not see the drain. `--runtime-dir` is the
base, as `PRISM_MCP_RUNTIME_DIR` gives it.

Opting in and the soak: user documentation of shared mode is `docs/MCP.md` ("Shared daemon"). The
plugin's launcher (`scripts/prism-mcp-launch.sh`) adds `--shared` when `PRISM_MCP_SHARED=1` (unset,
empty or `0`: nothing; any other value: exit 2; an explicit `--shared`/`--standalone` wins); its tests
are `crates/prism-mcp/tests/mcp/launcher_test.rs`. The soak instrumentation is `scripts/soak/` (Python 3.9, standard
library; CI runs its hermetic tests in the build-checks job): `fanout.py` (N clients of one corpus
in shared or standalone mode, per-call latency, a pressure observer that stops the run at a
critical level, one required `refresh_index` and its overlap with other clients' calls, `compare`
under the pinned rule; also the spec §6.2 fan-out gate), `soak.py` (`sample` appends the prism-mcp
processes, whether each footprint was measured, and the host's swap, pressure and compressor;
`probe` checks that a launcher's command line starts a server; `--window-file` keeps a window's
start across resumes), `soak_judge.py` (`soak.py report --phase round|week`: each rule PASS, FAIL
or UNKNOWN when its evidence was not collected, a phase INADMISSIBLE without observed use: a usage
day is a day daemons spent CPU, and a round names its checkouts with `--round-repo` and needs a
reached daemon in every client log) and `prism-mcp-logged.sh` (logs a client's prism-mcp standard
error with time and pid). Run their tests with `python3 -m unittest discover -s scripts/soak -p
'test_*.py'`; `PRISM_SOAK_BIN=<prism-mcp>` adds a live run against the binary.
