# STATE: rsxtk

Updated: 2026-12-04, opt-level measured; comparison re-run at opt-level 3; both added to C65

## Version
- Released: 1.0.1 on 2026-11-20 (crates.io, by CI in the owner's order; run 44813275188)
- Working branch: `wasmrt-switch`, not merged (on GitHub; the latest commits wait for "push" — see `git status -sb`); `main` = `origin/main` 5ac419f

## Now
- 1.0.1 is out: tag, page (Tested on win-x64 + linux-x64), crates.io with its checksum read back;
  user install works.
- Full review 2 (owner: "do a full review one more time before releasing", then "scope the open
  items and fix them before the release") is complete at cb2a6e7: five classes, re-reviews 10–19
  until empty. It fixed: library detection, script names and versions = Cargo's, build lock,
  rustfmt limit (tested), guest exit, outputs never through a link, the `.tk` checks and private
  cache, the per-user lock fallback, the checksum read-back, README Install with `--locked`.
- win-x64 cargo 89, linux-x64 96 (WSL 2), bun 79, every gate, at cb2a6e7.
- wasmtime / wasmtime-wasi 50.0.3; `cargo audit` 0 vulnerabilities; no C library in the build.

## Review
- Run for: 1.0.1 — complete, released (Review complete: cb2a6e7)
- Position: done
- Open issues: see the gitignored `review-issues.md` (recorded per round)
- Platforms passed (at cb2a6e7): win-x64, linux-x64 (Ubuntu 26.04.1 under WSL 2)

## Next
- The wasmrt switch (open-work 3), branch `wasmrt-switch` on wasmrt-core 5.0.3: C56 / C57 fixed,
  verified and closed 2026-12-04; suite 90/90 win-x64, 97/97 linux-x64; measured on both, with
  memory; the timings sent to wasmrt to investigate (C65), re-measure on its answer. Left: the
  owner's decision (start-up and memory vs 6–60× slower computation), a review.

## Waiting on owner
- The wasmrt switch: decide, then "merge to main" (after a review) or leave it on its branch.
- The release `opt-level`: 3 (now), 2 (recommended: −3% size, same speed) or "s" (−22%, compute +25–48%);
  design-decisions.md § The wasmrt switch.
- The test machines for the platforms marked `pending` in `platforms.md`.

## Read next
- release.md § 1.0.1: what this release changed and how it ran
- design-decisions.md § Full review 2: the owner's decisions and the rules the fixes set
- review-issues.md (gitignored): every finding, round by round
