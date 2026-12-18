# open-work.md — what is outstanding in rsxtk

Open items only. Last verified 2026-11-20. Numbers are stable (other files cite them) and never
reused; closed items are in [archive/open-work-closed.md](archive/open-work-closed.md).

- **3. The wasmrt switch** — **IN PROGRESS (owner, 2026-11-30: "wasmrt is ready"; "We need to
  perform a performance comparison between the old wasmtime and the new wasmrt components").** Port
  on branch `wasmrt-switch`, now wasmrt-core **5.0.3**: the two gaps found on 4.0.0 (stdin, C56;
  the grow cap, C57) are fixed by wasmrt, verified here and closed 2026-12-04; Windows suite 90/90.
  Measured on win-x64 and linux-x64 (owner: "run under linux also"), with peak memory
  (`design-decisions.md` § The wasmrt switch): wasmrt wins start-up, short programs and memory;
  wasmtime wins real computation 6–60×. Both platforms' timings sent to wasmrt to investigate
  (letter C65, 2026-12-04; owner's request); re-measure on the version it names. `opt-level` 3 / 2 / s / z
  measured 2026-12-04 (the choice is the owner's). **2026-12-17:** on wasmrt-core 5.1.2; the review
  (branch `review/wasmrt-switch`) found S1 / H1–H4 in wasmrt (letter C66, fixed, verified, closed) and B1–B4,
  A1–A8 in rsxtk (fixed); H5 and C1–C3 sent to wasmrt (C71). Ships as **1.1.0** after wasmrt's final fixes are
  in and verified (owner). Left: re-review 4, C71's answer, `Review complete`, the release.
  History: 2026-11-20 "not yet". The plan was: measure first (rlib size; end-to-end time wasmtime vs wasmrt,
  interleaved), then swap `wasmtime` + `wasmtime-wasi` for `wasmrt-core`; keep `wat` /
  `wasmprinter` / `walrus`. Owner decision that rsxtk goes first with wasmtk (2026-09-20). The
  referee is `cargo test` (engine-agnostic assertions); it must pass unchanged after the swap.
