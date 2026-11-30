# Reactive lifecycle conformance

The lifecycle fixture in
[`crates/blockstitch-core/tests/reactive_lifecycle.rs`](../crates/blockstitch-core/tests/reactive_lifecycle.rs)
uses the existing `execution::Deadline` for the overlapping authorization
rules of one active goal with one interrupt. It takes ordered events from
the point where a host admits evidence, authorizes effects, cancels a goal,
or requests or acknowledges neutral output. The replay points are ordinal.
A host supplies the effective
freshness and response limits in its own clock, then projects their order
into the fixture. A limit marks the first ineligible point, so the host
can preserve its own clock resolution and freshness comparison.

A response needs eligible evidence when authorized. A pending response
cannot authorize output once either limit expires. Terminal cancellation
closes new authorization independently of cleanup. A neutral request leaves
cleanup unconfirmed. The fixture reports an acknowledgment
if it sees one, including after cancellation. The ordinary end cases still
require acknowledged neutral output. Resuming a live goal requires
acknowledged neutral output and evidence sampled later in the host's event
order. A replay with no eligible evidence ends without resuming.

## Mapping to the host runs

Both hosts were pinned to Blockstitch `efc9544`. Fresh resumption, late
admission, expiry during preparation and loss of the goal use modeled
orderings drawn from the reports. The two cancellation vectors project
independent host observations. Running the fixture checks those orderings
and rejects selected mutations.

| Fixture | Blockwork `eee406f`, `measurements/REPORT.md` | Blockloom `3340086`, `docs/reactive-lifecycle-parity.md` |
| --- | --- | --- |
| Fresh response and resume | The `response` traces in `cue-kernel-{1,2,3}.json` show steering, the button pulse, a neutral frame, and fresh steering. The runner records cleanup when the writer acknowledges neutral. | `PauseAndResume` applies lateral velocity at world tick 1 and zero at tick 3. The tick 4 goal sample resumes forward motion. |
| Rejected late cue | The `late` traces show a qualified cue that expires before admission, neutral on scope exit, and no button or resumed steering. | `LateCue` first exposes the tick 0 cue at tick 3, beyond the authored freshness window. The goal stops without lateral velocity. |
| Expiry after admission | The `controller_pulses.rs` integration test delays native preparation until command expiry and checks that the response never submits. | In `PauseAndResume` the lateral effect ends after two world ticks. The paired trace has no asynchronous preparation step. |
| Cancellation | All three `cancelled` traces show a stop request during the button response, followed by neutral output and no resumed steering. | The codegen test simulation applies the zero velocity effect before stopping. The headless player at `702033e` stops before applying the requested zero velocity. |
| Lost goal | The `controller_pulses.rs` integration test attempts to resume without another observation and verifies the controller stays neutral. | `LostGoal` keeps the tick 2 sample after zero velocity at tick 3. The strand stops at tick 6 without resuming. |

### Cancellation trace projections

- Blockwork's `measurements/cue-kernel-{1,2,3}.json` each record a button
  frame, the stop request, then a neutral evdev frame with no later steering.
  The runner log records acknowledgment at the writer. All three runs
  project to `BLOCKWORK_CANCELLED` with cleanup acknowledged after
  cancellation.
- Blockloom's `blockloom-runtime/src/simulation/tests/reactive_lifecycle.rs`
  checks the `Cancel` scenario in the headless VM and generated native
  library. In both, lateral velocity is applied at world 0.250 s. The
  scheduler emits zero velocity followed by `Stopped` at world 0.375 s.
  The final physics step moves the body from (1, 1) to (1, 2). It stays
  there with lateral velocity 8 through the rest of the replay, and there
  are no further effects. Both runs project to `BLOCKLOOM_CANCELLED`
  with a neutral request before cancellation and no cleanup acknowledgment.
  The headless test samples dispatch, running state and body state separately.

Both projections include a modeled cue and ordinal admission limits. An
applied response establishes that authorization preceded cancellation in
these runs. The projections leave the authorization time unspecified and
keep the host clocks independent. Post-cancellation response and resume
attempts are mutations of the fixture.

### Clock and effect boundaries

Blockwork rechecks source, generation, and sequence. Its resume guard
rejects captures earlier than writer acknowledgment and can admit an equal
timestamp with a greater sequence. The Blockloom graph compares sample
and neutral world ticks with a strict greater-than. A clock tie alone
therefore has no portable eligibility rule. The fixture's equal-order
negative case represents evidence with no established later sampling
event.

Blockwork uses monotonic time and clips cue expiry by the observation
budget, requested pulse length, and enclosing scope. A write authorized
before a stop can still finish, and a backend can delay neutral
acknowledgment. Blockloom uses an authored world-tick wait for the response
and a separate presentation clock during pauses. The fixture checks
authorization and acknowledgment ordering. Physical neutralization time,
the authored reacquisition timeout, and scheduling order remain host
decisions.

## Reuse decision

Keep these checks as a test fixture alongside the existing deadline helper.
Both hosts retain their clock, observation producer, effects, cleanup,
leases where applicable, and scheduler. A future adapter can project
events when it can identify the host's authorization, cleanup and sample
boundaries. The paired evidence does not establish VM/native dispatch
budget parity, multi-actor ordering, or a shared runtime need.

Run with `cargo test --locked -p blockstitch-core --test reactive_lifecycle`.
