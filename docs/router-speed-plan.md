# Making the new router faster: local redraws, then negotiated planning

Written 2026-12-02 at the owner's request, after p2-132-usb6 runs showed how far the new
router is behind the old one in time. The owner's thought: the new router's strength may be
how it draws, and the old router's how it orders and repairs its work; take each one's best.

## 1. Where things stand (measured)

p2-132-usb6, four layers, `--filled-vias yes`, KiCad judging (lab
`patches/p2-closure-2026-11-30`):

| | old router (re-run 2026-11-24) | new router |
|---|---|---|
| one run, wall time | 20 min (three stages, each time-limited) | 27 min (2b6b56c); 22 min with each net's class found once (65683d3) |
| cores | 6 threads | 20 booked, 3.4 busy on average (4,490 CPU-seconds, the profiler's count) |
| result | 0 unconnected, 2 track-width errors | that run whole; over five orders whole in 1 or 2, else 2 to 10 open |
| look | any angle (the owner's objection) | 0/45/90, drawn as a designer would |

**Corrected 2026-12-02.** This page first said the new router took 55 to 75 min on p2 and
spent 10 to 15 times the old one's compute. That was wrong: those times are of five orders
routed at once on the same 20 cores (`p2.sh`), each run slowed by the others. One run with
the machine to itself is 22 to 27 min, about the old router's time, on less compute.

**Where one run's wall time goes** (p2, order 0, 65683d3, the machine to itself): the tips
attempt, squeezed, came out whole at 779 s; every attempt that sets fine-pitch vias first
was done by 995 s; the run then waited for the plain first attempt to come to its first
round of the pours (1,273 s), where it was dropped, as on p2 it always is, and ended at
1,336 s. A third of the time is the plain attempt, which never wins on p2. The race ends
the others early only when that plain attempt is the one that comes out whole (a tie goes
to the earlier attempt, so a later one whole cannot end the earlier ones and stay
repeatable). This belongs with the race rule in section 4.

## 2. The two pipelines

**The old router** (`crates/grid`, `ultraroute`; `docs/old-router-study.md`), stages in a fixed
order, each with a time limit:

1. Ways out of fine-pitch pads first (stubs, dogbones).
2. **Negotiation**: every connection routed at once on a 50 µm grid, copper wanted by two nets
   priced, the price rising 1.6 times a round for up to 30 rounds, until the nets settle who
   has what; then laid, each piece checked.
3. **Rip-up**: for a stuck connection, only the copper in its way is lifted and routed again;
   kept if fewer are open, else the board is put back from a snapshot.
4. **Plough**: the same over a widening neighbourhood (0.5 mm doubling to 4 mm), up to 60
   passes.
5. Clean-up: tracks pulled taut, vias not needed removed.

**The new router** (`crates/plan`, `wire`):

1. Plan each connection as a strand through the gaps between obstacles, **one at a time, in
   an order** (shortest first; `PLAN_JITTER` shakes it for measuring).
2. Draw every strand as 0/45/90 track, each wire put to the checker.
3. Anything stuck: change the plan and **draw the whole board again**; repeat. Then fill the
   pours, count what is open, plan and draw the whole board again, up to six rounds.
4. Five attempts of all that side by side (`wire::WAYS`), the best kept.

**Where the new router's time goes.** On p2 in order 0 the attempt that won drew the whole
board 34 times, about 55 s each (median gap between drawings 55 s, longest 336 s), to mend a
handful of connections; each round of the pours is a whole plan and drawing of about 1,200
wires, around 900 s. The old router mends locally.

**Measured since (2026-12-02): most of it is planning again, not drawing.** With the
sampling profiler (`--features profile`, `BOARDROOM_PROFILE=FILE`): one whole drawing of p2
takes about 7 s (its first plan 77 s). Split by the trace of p2 in order 0, time from a
drawing to the next laying again (the planner reworking the plan: `plan::again`) against time
from laying again to the drawing after it:

| attempt | planning again | drawing (and holes in pads) |
|---|---|---|
| tips, squeezed | 1,052 s over 32 rounds | 430 s over 26 |
| spread | 962 s over 30 | 442 s over 26 |
| plain first | 3,700 s over 68 | 517 s over 44 |

On easy2350, whole run: planning (`plan::place`) 42% of the time, laying again 30%,
drawing 25%. So local redraws alone would save a quarter to a third of p2's time; the larger
part is to make **planning again local too** (step 1 below now covers both, planning first).

**Order.** The new router's result on p2 swings from 0 to 10 open by the order of planning
alone. Negotiation exists to take order out: all nets are routed together and contested room
goes to whoever needs it most, not to whoever came first.

## 3. The plan, smallest step first

### Step 1: local mending, planning first, then drawing

After a round, plan again only round what is stuck, and draw again only the wires that
changed or lie near what changed, keeping the rest as they were. The old router's habit of
mending locally, with our drawing kept. The measurement above puts planning first: a full
p2 run is being profiled to see what in laying again costs (2026-12-02).

1. **Measure a drawing first.** Where its ~55 s go: the chain search (cached per course in
   `chain::Memo`, keyed on the course's full text), the course built for each strand (it looks
   at every wire on its layer: quadratic), the checker, cloning the board. `boardroom route`
   gets the old router's sampling profiler (pprof behind a `profile` feature, stacks written
   where `BOARDROOM_PROFILE` names), since `perf` is not permitted on this machine.
2. **Keep what has not changed.** A wire is kept if its strand is the same as last round (net,
   layer, ends and vias, the gaps it crosses and its place in each) and it still passes the
   checker on the board as now drawn; everything else is drawn as now, in the same order.
3. **Judge it.** The boards it makes are not byte for byte those of a whole drawing (a wire
   drawn fresh runs along its neighbours; a kept one may not have the same neighbours now), so
   it is judged like any change: p2 in five orders (time and open), our boards in five orders,
   the clean set as the guard, and the changed boards looked at beside the designer's.

Expected: most of p2's time back, nothing laid differently in kind.

### Step 2: negotiated planning

Plan every connection at once instead of one after another: each gap has a price that rises
each round for the strands that crowd it, and strands re-plan round the dear gaps until each
gap holds what it can. Then draw as now. This is the old router's negotiation applied to our
strands, not to a grid, and it goes at the order problem. Larger; begun only once step 1 is
measured.

### Step 3: timing beside timing

Time each stage of both routers on p2 and easy2350 (the old router's profiler exists; the new
one gets it in step 1), so the comparison rests on numbers, not on reading code.

## 4. Open alongside

- **Stopping attempts early** (`wire::Race`): on p2 it threw away the attempt that would
  have won in 2 runs of 10 measured. Never stopping one gives the best board in every order
  but up to 2.7 h; stopping only the slow plain attempt should give the same boards at
  today's time. The owner's choice, not yet made. Local redraws change the time each attempt
  takes, so this is better decided after step 1.
