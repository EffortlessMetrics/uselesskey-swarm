# Quality Runway and Maintenance Queue Implementation Plan

ID: RAILS-PLAN-0001
Kind: implementation-plan
Title: Quality runway and maintenance queue
Status: active
Owner: EffortlessMetrics
Created: 2026-08-12
Linked proposal: RAILS-PROP-0001
Linked specs: USELESSKEY-SPEC-0005, USELESSKEY-SPEC-0023
Linked ADRs: USELESSKEY-ADR-0003
Linked lane: RAILS-LANE-0002
Support-tier impact: none
Policy impact: deferred pending the lifecycle decision in #633 and #680

## Objective

Turn the current reviewed and queued quality work into a serial, evidence-led
campaign without treating PR checks as main proof or widening any bounded seam.

## Non-goals

- Do not merge while `cargo xtask check-merge-queue` reports `hold`,
  `investigate`, or `unknown` for ordinary work.
- Do not mix workflow activation with Rust checker implementation.
- Do not reset no-panic baselines or restore retired mutation tooling.
- Do not adopt major dependencies without a maintainer migration issue and
  public-type, encoding, determinism, and negative-path review where relevant.
- Do not publish, tag, sign, release, deploy, or move source-sync authority.

## Artifact map

- Rails lane state: `.rails/lanes/RAILS-LANE-0002-quality-runway/lane.toml`
- Main-proof incident: issue #585
- Security repair: issue #636 and PR #637
- CI roles: #633 and #680–#685. The older #639 proposal is historical.
- AWS-LC cfg repair: issue #638 and PR #640
- Mutation-doc reconciliation: PR #631
- Retired mutation source: merged PR #618
- Dependency execution and migration links: recorded on the lane work items

## Disposition at `af698d3` on 2026-12-12

This plan is still a proposal in #641. The changes below landed independently.
Their PR checks do not establish that the proposed sequence ran or that the
shared runner recovered. Keep #585 open pending a successful current main
run. Recheck the live queue and issue owners before selecting more work.

1. #585 remains blocked. The latest observed private jobs had no runner.
2. #637 landed in `b23f81d`. The lockfile selects `quinn-proto` 0.11.19
   and `quinn-udp` 0.5.16. Its proof covers those two dependencies.
3. #633 now points to #680 and #682–#685. Reassess checker design against
   the actual reduced lifecycle before reusing anything from #639.
4. Keep activation blocked. Do not activate the old routed check list.
5. #640 landed in `aa0de6c`. #638 tracks remaining native Windows proof.
6. #631 landed in `31d8380` and reconciled the retired mutation guidance.
7. #698 landed in `dd8fc76` and includes #643's five selector corrections.
   On `219fad7`, ordinary `cargo xtask no-panic baseline` reproduced
   `8cf2060` from #653 apart from the generation date. Four removed rows
   had counts 2, 1, 1 and 1. The shared row dropped from 11 to 8. Both
   historical checks counted 3,414 findings, 14 allowlisted and 3,400
   baselined. Stale entries fell from five to zero. Both checks failed
   because three old allowances had expired by the replay date. The
   combined changes on `af698d3` have 3,389 baselined findings and zero
   allowlisted, expired, new or stale findings. No reset was needed.
8. #703 landed in `02ef564` for #642. It allowed only two coherent pairs
   while the Rust and workflow changes passed through separate reviews.
9. #705 at `7aa6406739e262aa73791a754aff1366ad967f2c` landed in
   `f543f8efe02a05857a007cad6ae7cb6dcd3d1f73`. Coverage and the routed
   typos installer both use `3a3daafd3b7f23b8f65d9f5ba2db203fb59b79e2`
   (v2.90.2). This supersedes #647, #654 and the mutable tag in #692.
   The [workflow job](https://github.com/EffortlessMetrics/uselesskey-swarm/actions/runs/48952953533/job/150564288554)
   ran the focused coverage contract and 11 routed tests. The focused
   command is also in the route's local reproduction instructions.
10. #706 at `6051ca54e7481d6f9b6f271bf19fa1989a0ba5ce` landed in
    `af698d3435468fc1e7d68d27ab948aa2bef7d50e` for #651. It retired the
    legacy pair. The focused coverage, four installer, 11 routed and two
    hygiene tests passed locally. All 624 xtask tests passed. The
    [hosted Rust job](https://github.com/EffortlessMetrics/uselesskey-swarm/actions/runs/48953899606/job/150567329773)
    ran the workspace check. The [normalized result](https://github.com/EffortlessMetrics/uselesskey-swarm/actions/runs/48953899606/job/150567838305)
    and [Source of Truth](https://github.com/EffortlessMetrics/uselesskey-swarm/actions/runs/48953899441/job/150567284757)
    passed. The two executed jobs checked out `6b455b0`. The installer
    transition is complete. No coverage upload or private runner is implied.

## Remaining sequence

11. Check the dependency versions on current main before considering
    #623, #625, #627 and #630 individually. Retire superseded proposals
    only after verifying the landed resolution and matching behavior.
12. Qualify major migrations through maintainer issues: #632 for closed PR
    #621, #645 for PR #622, #646 for PR #624, #634 for closed PR #629, #635
    for closed PR #626, and #644 for PR #628.
13. Close the lane atomically: write the Rails closeout; give every work item a
    final disposition and evidence; set the lane manifest to `status =
    "closed"` with its closed date and closeout path; set the RAILS-LANE-0002
    index row to `status = "closed"`; clear `project.active_lane`; set
    `project.last_closed_lane = "RAILS-LANE-0002"`; preserve real follow-ups;
    and clean lane-created branches and worktrees.

After every merge, synchronize main, verify the newest main proof, update the
lane status when appropriate, and remove only artifacts created by that lane.
Remote branches are repository-configured to delete after merge; local
worktrees and branches still require validated cleanup.

## Proof commands

Control-plane establishment:

- `cargo xtask docs-sync --check`
- `cargo xtask typos`
- `cargo xtask spec-check --strict`
- `cargo xtask check-goals`
- TOML parse of `.rails/index.toml` and the lane manifest
- `git diff --check`

Queue promotion and merge:

- `cargo xtask check-merge-queue`
- Work-item commands recorded in `lane.toml`
- Current `Uselesskey Rust Small Result`
- Inspected `Source of Truth Advisory`

## Claim boundary

The plan proves that the selected queue has a durable order and that each slice
has a proportional proof path. It does not prove a queued change before that
proof runs, convert hosted PR success into main or release proof, or expand any
linked issue's behavior claim.

## Rollback

Revert or close the control-plane artifacts together if the campaign is
abandoned. Revert individual implementation PRs through their own rollback
paths; do not rewrite unrelated history, reopen superseded bot PRs, or weaken
checks to preserve the sequence.
