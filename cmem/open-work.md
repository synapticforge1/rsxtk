# open-work.md — what is outstanding in rsxtk

Open items only. Last verified 2026-11-20. Numbers are stable (other files cite them) and never
reused; closed items are in [archive/open-work-closed.md](archive/open-work-closed.md).

- **3. The wasmrt switch** — **IN PROGRESS (owner, 2026-11-30: "wasmrt is ready"; "We need to
  perform a performance comparison between the old wasmtime and the new wasmrt components").** Port
  on branch `wasmrt-switch` (wasmrt-core 4.0.0): Windows suite 88/89 — the failure is wasmrt's
  per-object grow cap (letter **C57**); stdin is not live (letter **C56**); both sent to wasmrt
  (owner: "pass both to wasmrt project through the workspace letter system"). Measured 2026-11-30
  (`design-decisions.md` § The wasmrt switch). Decision: the owner's, after C56 / C57. History: 2026-11-20
  "not yet". The plan was: measure first (rlib size; end-to-end time wasmtime vs wasmrt,
  interleaved), then swap `wasmtime` + `wasmtime-wasi` for `wasmrt-core`; keep `wat` /
  `wasmprinter` / `walrus`. Owner decision that rsxtk goes first with wasmtk (2026-09-20). The
  referee is `cargo test` (engine-agnostic assertions); it must pass unchanged after the swap.
