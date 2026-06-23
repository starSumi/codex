# Fan-out subagents architecture for Codex

Status: local design note for a GitHub issue or invited PR.

## Verdict

Fan-out subagents can fit the official `openai/codex` architecture, but the integration should not introduce a second agent runtime.

The repo already has the important pieces:

- stable `multi_agent` / `Feature::Collab`
- under-development `multi_agent_v2`
- `spawn_agent`, `wait_agent`, `send_message`, `followup_task`, `interrupt_agent`, and `list_agents`
- task-path based subagent routing
- TUI support for subagent activity, `/agent`, agent picker, and thread switching

The best first step is to optimize MultiAgentV2 prompting and TUI summarization so the model uses existing V2 tools as a fan-out pattern. A first-class batch protocol should be deferred until the UI proves it needs explicit batch identity.

## Upstream constraint

`docs/contributing.md` says unsolicited code PRs are not accepted. The GitHub path should be:

1. Open an issue or discussion with this design.
2. Ask maintainers whether fan-out should be prompt-only, UI-only, or protocol-level.
3. Submit code only if invited.

## Existing surfaces

Core feature flags:

- `codex-rs/features/src/lib.rs`
  - `Feature::Collab`, key `multi_agent`, stable and default enabled.
  - `Feature::MultiAgentV2`, key `multi_agent_v2`, under development and default disabled.
  - `Feature::SpawnCsv`, key `enable_fanout`, under development. This is CSV-backed agent jobs, not general fan-out subagents.

Core config and model-visible guidance:

- `codex-rs/core/src/config/mod.rs`
  - `DEFAULT_MULTI_AGENT_V2_MAX_CONCURRENT_THREADS_PER_SESSION` is 4.
  - V2 usage hints already explain shared filesystem, task paths, and subagents.

Tool definitions and handlers:

- `codex-rs/core/src/tools/handlers/multi_agents_spec.rs`
  - V1 tool text already contains explicit parallel delegation guidance.
  - V2 tool text is stronger on task paths and mailbox semantics, but weaker on concrete fan-out heuristics.
- `codex-rs/core/src/tools/handlers/multi_agents_v2/spawn.rs`
  - Creates task-path agents with `task_name` and `fork_turns`.
- `codex-rs/core/src/tools/handlers/multi_agents_v2/wait.rs`
  - Waits on mailbox activity instead of returning full child content.
- `codex-rs/core/src/tools/handlers/multi_agents_v2/message_tool.rs`
  - Shared path for queue-only messages and follow-up tasks.
- `codex-rs/core/src/tools/handlers/multi_agents_v2/list_agents.rs`
  - Provides live agent status to the model.

TUI surfaces:

- `codex-rs/tui/src/multi_agents.rs`
  - Renders collab/subagent transcript rows.
- `codex-rs/tui/src/app/agent_status_feed.rs`
  - Renders bounded `/agent` status previews.
- `codex-rs/tui/src/app/agent_navigation.rs`
  - Maintains picker entries and fast switching.
- `codex-rs/tui/src/app/session_lifecycle.rs`
  - Opens `/agent` and inserts status cells.

## Design goals

1. Reuse MultiAgentV2. No new process model, scheduler, or agent store.
2. Keep fan-out model-driven. The root model decides when subtasks are independent enough to spawn.
3. Keep UI bounded. Show a compact summary first, with explicit drill-in to a child thread.
4. Respect the shared workspace. Worker prompts must define disjoint write ownership when code edits are delegated.
5. Avoid app-server protocol churn unless UI cannot infer enough from existing events.
6. Preserve cache stability. Do not inject unbounded fan-out status into model-visible context.

## Recommended staged plan

### Stage 1: Prompt and tool-spec optimization

Scope: core only, no protocol or TUI changes.

Change V2 guidance so the model treats fan-out as a repeatable pattern over existing tools:

- spawn multiple independent agents in the same model response when useful
- assign bounded, self-contained tasks
- name agents with stable task paths like `explore_ui`, `core_protocol`, `tests`
- give each coding worker explicit file/module ownership
- continue local work after spawning instead of immediately blocking
- use `wait_agent` only when the next main-thread step needs the result
- use `list_agents` before spawning more work when unsure about live agent pressure

Likely files:

- `codex-rs/core/src/config/mod.rs`
- `codex-rs/core/src/tools/handlers/multi_agents_spec.rs`

Tests:

- `codex-rs/core/src/tools/handlers/multi_agents_spec_tests.rs`
- `codex-rs/core/tests/suite/multi_agent_mode.rs`
- `codex-rs/core/src/tools/spec_plan_tests.rs`

This is the smallest upstream-friendly PR because it changes behavior through existing V2 contracts.

### Stage 2: TUI fan-out summary

Scope: TUI only, preferably no protocol change.

Do not add split panes or multiple live transcripts. The current TUI is built around one active thread, committed `HistoryCell`s, and explicit thread switching. A multi-pane fan-out dashboard would cut across too many ownership boundaries.

Instead, evolve `/agent` into a fan-out roll-up:

- one committed status cell with counts: running, completed, errored, interrupted
- stable ordering by agent path
- per-agent latest bounded activity preview
- keep drill-in through existing `/agent` picker or Alt-left/Alt-right navigation
- optionally add a tiny footer count only after the history cell works well

Likely files:

- `codex-rs/tui/src/app/agent_status_feed.rs`
- `codex-rs/tui/src/app/session_lifecycle.rs`
- `codex-rs/tui/src/app/agent_navigation.rs`
- `codex-rs/tui/src/bottom_pane/footer.rs` only for an optional footer count

Tests:

- `codex-rs/tui/src/app/agent_status_feed_tests.rs`
- `codex-rs/tui/src/app/tests.rs`
- `codex-rs/tui/src/snapshots/*multi_agents*` only if existing collab row text changes
- `codex-rs/tui/src/bottom_pane/*` snapshots only if footer text changes

Run:

```text
cd codex-rs
just fmt
just test -p codex-tui
```

### Stage 3: Batch identity only if needed

Scope: protocol plus core plus TUI. Defer this until Stage 2 shows clear need.

If UI grouping by current events is too weak, add explicit batch identity:

- optional `fanout_group_id` and `fanout_label` on `SubAgentActivityEvent`, or
- a new `SubAgentBatchActivity` event/item

Prefer optional fields over a new event if compatibility permits. Keep payloads bounded:

- group id
- label
- total count
- child task paths
- aggregate counts

Likely files:

- `codex-rs/protocol/src/protocol.rs`
- `codex-rs/app-server-protocol/src/protocol/v2/item.rs`
- `codex-rs/app-server-protocol/src/protocol/common.rs`
- `codex-rs/tui/src/multi_agents.rs`
- `codex-rs/tui/src/app/agent_status_feed.rs`

Required workflow:

```text
cd codex-rs
just write-app-server-schema
just test -p codex-app-server-protocol
just test -p codex-tui
```

### Stage 4: First-class batch tool only if maintainers want it

Defer a `spawn_agents` or `fan_out_agents` tool.

Reasons to avoid it initially:

- Existing Responses tool calls can already emit several `spawn_agent` calls.
- A plural tool duplicates `spawn_agent` validation, model override, role, service tier, fork, and task-path logic.
- The model loses flexibility to interleave local work and spawning decisions.

Reasons it may become useful later:

- one call id for a whole batch
- explicit all-or-partial failure semantics
- easier progress display
- easier concurrency throttling and telemetry

If added, implement it by extracting shared spawn logic from `multi_agents_v2/spawn.rs`, not by adding another runtime path.

## UI architecture details

Use history cells, not live panes.

Current TUI responsibilities:

- `App` owns thread routing, active thread id, transcript cells, and event channels.
- `ChatWidget` renders the active live thread and bottom pane.
- committed transcript rows implement `HistoryCell`.
- `/agent` status already uses bounded local thread event buffers.

The fan-out UI should therefore be:

```text
/agent
Sub-agents running

  4 active, 2 completed, 1 errored
  - /root/explore_ui [running]
    latest bounded activity...
  - /root/core_protocol [completed]
    final preview...
  - /root/tests [errored]
    error preview...
```

Do not:

- render child live transcripts beside the root transcript
- auto-switch the active thread when a child emits output
- poll every child aggressively from the TUI
- add unbounded child transcript content to the root history

## Model behavior contract

The root agent should fan out when all are true:

- at least three independent subtasks exist, or two large subtasks plus useful local work
- each subtask can be stated without relying on another subtask's future output
- code-writing agents have disjoint write ownership
- the root can continue useful work while agents run

The root should not fan out when:

- one task must finish before the next can begin
- all work touches the same central UI file
- the child would need vague exploration with no concrete output
- the task is small enough that delegation overhead dominates

For UI-heavy work, route fan-out like this:

- one explorer maps UI structure
- one explorer maps core/protocol events
- one explorer maps tests/snapshots
- the root integrates and edits central UI files after results return

That avoids parallel writes to `app.rs`, `chatwidget.rs`, or other high-touch UI modules.

## GitHub issue pitch

Title:

```text
Improve MultiAgentV2 fan-out behavior and TUI summarization
```

Proposal:

```text
Codex already has MultiAgentV2 task-path agents and a TUI `/agent` surface. The current behavior supports multiple subagents, but the model guidance and terminal presentation make broad fan-out hard to follow.

I propose a staged improvement:

1. Strengthen MultiAgentV2 guidance so root agents fan out only for independent subtasks, assign disjoint file ownership, and continue local work while children run.
2. Improve `/agent` to show a bounded roll-up of running/completed/errored child agents with stable task-path ordering and short activity previews.
3. Consider protocol-level batch identity only if the UI cannot reliably group existing subagent activity events.

This avoids a new runtime or multi-pane UI and reuses existing `spawn_agent`, `wait_agent`, `list_agents`, `send_message`, and `followup_task` semantics.
```

## Acceptance criteria

Stage 1:

- V2 model-visible guidance contains concrete fan-out rules.
- Existing tool schemas stay backward compatible.
- Core tests prove the guidance appears only when MultiAgentV2 is active.

Stage 2:

- `/agent` renders a bounded summary for multiple agents.
- Long task paths and activity text wrap without layout churn.
- Existing agent picker and Alt-left/Alt-right behavior remain unchanged.
- Snapshot coverage captures the multi-agent summary.

Stage 3, if needed:

- app-server schema fixtures include batch fields or event.
- old clients can ignore the new fields/event safely.
- TUI grouping uses explicit batch identity.

## Non-goals

- No independent fan-out scheduler.
- No persistent multi-pane TUI.
- No app-server API expansion in the first PR.
- No change to SDK packages.
- No use of `enable_fanout` CSV agent jobs for general subagent orchestration.

