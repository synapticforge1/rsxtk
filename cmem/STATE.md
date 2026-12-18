# STATE: rsxtk

Updated: 2026-12-17, the wasmrt switch's review: below-the-floor fixes in; 1.1.0 decided; H5 waits on wasmrt (C71)

## Version
- Released: 1.0.1 on 2026-11-20 (crates.io, by CI in the owner's order; run 44813275188)
- Next: **1.1.0** = the wasmrt switch (owner, 2026-12-17: "a 1.1.0 release once we incorporate and verify the
  final fixes from wasmrt"). 1.0.1's 89 tests pass on it, no CLI shape changed: the gate allows a minor.
- Working branch: `review/wasmrt-switch` (local; made from `wasmrt-switch` at e2909b1, which is on GitHub);
  `main` = `origin/main` 5ac419f. See `git status -sb`.

## Now
- The switch runs on wasmrt-core **5.1.2**. Letter C66 (S1 escape, H1–H4 host aborts / unbudgeted writes) fixed by
  wasmrt, verified here and closed 2026-12-17. Review fixes B1–B4 and the below-the-floor A1–A8 + B are in
  (`review-issues.md`); README "Breaking Changes" now states what is stable and has the 1.1.0 table.
- win-x64 cargo 100, linux-x64 108 (WSL 2), bun 79, every gate.

## Review
- Run for: the wasmrt switch (1.1.0) — basic, hardening, licensing, security, privacy run; re-reviews 1–3 done
- Position: fix-and-verify; next re-review 4 (scoped to 2438382 and the README promise)
- Open issues: H5 (upstream, letter C71); see the gitignored `review-issues.md`
- Platforms passed (at the last fix): win-x64, linux-x64 (Ubuntu 26.04.1 under WSL 2)

## Next
- Re-review 4; wasmrt's answer to C71 (H5, C1–C3) → move to its version, verify, re-review, full suite on both
  platforms, `Review complete`, then the 1.1.0 release on the owner's word.
- C65 (speed) was answered "released in 5.1.0, sum −26% to −28%": re-measure on 5.1.x and answer it.

## Waiting on owner
- "push" / "merge to main" for the switch branch; the release itself.
- The release `opt-level`: 3 (now), 2 (−3% size, same speed) or "s"; design-decisions.md § The wasmrt switch.
- Kept for later (owner: "no. not yet"): `wat` could be replaced by `wasmrt_core::wat::assemble`; `wasmprinter`
  and `walrus` cannot.
- The test machines for the platforms marked `pending` in `platforms.md`.

## Read next
- review-issues.md (gitignored): every finding of the switch's review, round by round
- design-decisions.md § The wasmrt switch: measurements and the owner's decisions
