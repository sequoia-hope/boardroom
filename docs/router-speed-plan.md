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

## 5. 2026-12-03: what a small change cost, and what was taken out without changing a board

The owner, after a review of the strategy: "start on making a small change cheap". Profiles of
whole routes (`--features profile`), the unchanged build `2fd462b` beside each change, every
change held to giving the same `routed.kicad_pcb` byte for byte (`bench/tier.py` now says so
for two builds). Lab: `patches/speed-2026-12-03/` (profiles, tools, the runs' commands).

**Where the time was** (easy2350, one whole route, 596 CPU-seconds):

- 26% in one question asked of the checker over and over: is this via inside a rule area?
  Each of the board's ten area rules measured each via against the area's whole outline.
- 24% making each layer's map again, 25,052 times in the run: every via put in or taken out
  has every layer triangulated from nothing and every strand read into the new triangles.
- 11% in the kernel, handing out and taking back memory: a copy of a plan copied every
  layer's map, and a plan is copied for every way tried.
- 27% in the drawing's search (`wire::chain::chain`); 35% in the plan's (`plan::ways::find`),
  most of that the question above. (The parts overlap: each is all that went on under it.)

**What was done** (3d4595b, fe4e1dd, 57f01cd; each described in its commit): boxes compared
before outlines; copies of a sheet share the map; a map starts from a kept copy of the
triangulation as it stands before the first via, and adds the vias; the board's obstacles are
read once for a planning call, not once for a map; each gap's leaning sides worked out when
first asked for; a strand pulled tight is remembered by all it turns on; spots near vias found
by a grid; the drawing's search asks only the lines a piece can meet.

**Measured, the same boards byte for byte:**

| | before (2fd462b) | after (57f01cd) |
|---|---|---|
| easy2350, whole route, the two at the same moment on one machine | 569 CPU-seconds | 305 |
| p2-132-usb6, whole route, order 0, vias filled, the two side by side on sequoia-server | 10,314 CPU-seconds, 2,152 s, 3.3 GB | 7,379 CPU-seconds, 1,727 s, 3.4 GB |
| p2-132-usb6, first plan and drawing alone on a quiet machine | 137 CPU-seconds | 91 |
| the wide set, 120 s a board, the 1,127 boards both finish | 18,053 s | 15,073 s; 1,127 of 1,127 the same bytes; 15 more boards finished inside 120 s |

The old mode gives the same boards as before on its twelve check boards.

**Where p2's time is now** (profile of the build after, a whole route): 53% in the drawing's
search, 27% in the plan's search (11% of it asking whether a via may stand at a spot,
`Sheet::via_clear`), 16% making maps again (it was the largest part). So on p2 the planner's
small change is no longer the first cost: the drawing is.

**Tried and taken back out:** setting aside the walls, corners and fronts a trial piece's line
never comes near before measuring it against the rest (`Course::reach`): the same bytes and
no gain on easy2350 or on p2's first drawing. The time is not there.

**What the drawing's search does** (counted, easy2350, one whole route): 24,381 searches asked
for, 5,377 made (the rest known by their course), 79.8 million pieces tried. Of those pieces:
15% before a search's first chain, 10% between its first and its last better one, **46% after
it has the chain it gives back**, to find that none is cheaper, and 28% in the 622 searches
that find none. 862 searches run into the limit of 60,000 pieces.

**Tried and held back** (`chain-bound.diff` in the lab, with its runs): once a chain is found,
the search goes by a better figure for the least that is still to pay: by way of each gap
still to be crossed, and a bend more unless the line runs through the far end. Pieces tried:
easy2350 79.8 to 38.4 million, p2's first drawing 7.7 to 3.7 million; searches at the limit
862 to 346. Checked search by search on easy2350 (both run on every course): wherever both
end inside the limit they give the same chain to the bit (4,196 of 5,377), and where the old
one ran into the limit the new one gives the same chain (298), a cheaper one (261) or both
none (303). So a board changes only through searches the limit cut short, and those are on
nearly half the boards. Judged 2026-12-04:

| | 57f01cd | with the trial |
|---|---|---|
| wide set, the 1,130 boards both finish: KiCad unconnected | 1,479 | 1,474 (fewer on 14 boards, more on 12) |
| wide set: new KiCad errors | 951 | 952 |
| wide set: finished by one build alone | 12 | 6 |
| wide set: the same board byte for byte | | 622 of 1,130 |
| easy2350, open in orders 0 to 4 | 2, 3, 3, 3, 2 | the same |
| earring | 0, 0, 1, 0, 0 | the same |
| pendant p1-66 | 0, 2, 1, 1, 3 | 0, 2, 2, 1, 3 |
| p2-132-usb6, vias filled, orders 0 to 4 | 0, 6, 4, 10, 2 | 1, 10, 12, 5, 7 |
| p2-132-usb6, orders 5 to 9 (run after the judgement) | 10, 8, 7, 7, 3 | 9, 5, 6, 1, 12 |
| p2-132-usb6, open over the ten orders | 57 | 68 |
| p2-132-usb6, CPU-seconds over the ten | 86,823 | 81,670 |

Half the search's work saved is 3% of a whole p2 route, between nothing and 14% on easy2350
and the earring and either way on the pendant; the wide set is level, and p2 has more open in four orders of five (which its swing from the
order alone could give, so this does not show the trial is worse; it does not show it is
safe either). Not landed. What it leaves known: the time after a chain is found is not where
a whole route's time goes, and a cheaper chain where the limit had cut the search short does
not make a board more whole.

Five more orders of p2 settled the doubt the first five left. Over the ten the trial leaves
fewer open in five orders and more in five; order by order it is 1.1 more on average, with a
standard error of 1.7, so p2 is level too: no harm shown, no gain. Its time over the ten is
6% less. It stays held back: 6% of a p2 route is not worth a new copper on half the boards
by itself. The diff is kept to go in with the next change that alters every board anyway,
judged with it.

**What a round changes, and what then fails** (2026-12-04; lab `broke-count.diff`, a count
only). `settle` and `pour` keep the best of their rounds already, and each run of rounds
starts from it, so going back to the best is not what is missing. Within a run a round fixes
62% of its stuck wires and leaves about as many undrawn that were drawn before. Sorting every
strand of every later round of a p2 route by how its line compares with the round before
(about 1,220 strands a round, 16 undrawn):

| the strand's line, against the round before | strands a round | of them undrawn | share of the undrawn |
|---|---|---|---|
| crosses the same gaps | 896 | 0.9 (0.1%) | 6% |
| other gaps, bends round the same corners | 106 | 1.0 (0.9%) | 6% |
| its connection was stuck and is laid again | 45 | 6.2 (14%) | 39% |
| it was not stuck, and its line changed | 172 | 7.9 (4.6%) | 49% |

For 125 of the 172 the corners that are not a via's are the same: only the vias the strand
bends round or ends on differ. Two things follow. What a round leaves alone fails once in a
thousand, so the harm of a change is beside the change and can be checked there; and half of
what a round breaks is strands it had no call to touch. The count does not tell the planner's
own moves (`place` lifting what is in a stuck connection's way) from a via coming or going
beside a strand, and a strand can count as changed because a neighbour pushed its tight line.
One round looked at on the board (In2.Cu's right-hand column, lab `broke-col.png`): eight
wires down the column before, four after, three of the others undrawn against a via.

**Mending tried, and where the open ones are** (2026-12-04; lab `patches/repair-2026-12-04/`
and `patches/long-2026-12-04/`, page `planned/repair-2026-12-04/`; nothing of it on main).
The step this section pointed to, a change kept only where the wires beside it still draw,
was tried first in its slow form: one stuck connection laid again, the whole board drawn,
the change kept only if fewer are open. On p2's orders 1, 3 and 5 it ends at 7, 9 and 10
open against 6, 10 and 10, at 1.8 times the time; of 3,984 single changes 13% left fewer
open and 53% more. It is not built. Tried and dropped beside it: slack at the corners of a
drawn wire, a stuck strand laid again alone with its vias kept, a margin at vias in the
plan, the pours' connections planned before the signals (52 open over five orders against
22), connections over 10 or 20 mm apart planned first (a first drawing leaves 178 and 210
undrawn over four orders against 140), the longest strand drawn first (135). The old router
as a closer takes main's nine open routes from 57 open to 40 and finishes none.

What main leaves open on p2 over ten orders (57 connections) is long wire: the undrawn
strands are 29 mm long at the median where the drawn ones are 2.9 mm, 42 of the 57 are the
second LED driver's lines, and a strand over 30 mm on one layer is undrawn in 60% of first
drawings (under 5 mm: 0.8%), so before anything is laid again. The limit of the drawing's
search (`chain`, 60,000 pieces) cuts short one failing search in six that had a chain;
nothing more is found from three times the limit to thirty. Three times the limit only
while no chain is held (lab `tried-none.diff`, with its test) costs no more time and over
ten orders leaves p2 34 open against 57, KiCad agreeing, and the wide set level (1,478
unconnected against 1,481). It is held back all the same: p2 is whole in one order of ten
either way, pendant-p1-66 has 19 unconnected against 13 and is whole in no order where main
is whole in two, and in the unshaken order p2 and the pendant both lose their whole board.

**What the old router's board does that ours did not, and the part of it now built**
(2026-12-05; lab `patches/learn-2026-12-05/`, pages `planned/learn-2026-12-05/` and
`planned/links-2026-12-05/`). The old router's finished p2 set beside main's whole board:
its connections over 5 mm apart run 1.67 times the straight distance and ours 2.34 times,
with no more vias on them. Two things tried from that and dropped: connections over 10 or 20
mm apart planned first (above), and a via priced at 6 mm instead of 8 (38 open over ten
orders against 57, no board whole, 1.58 times the time). What was not seen at first is where
the vias of the LEDs' row lines stand. Each of the 132 LEDs has three column lines and one
row line, and the row line must cross the column lines at every LED: the old board has a
via in or within 1 mm of 98 of the 132 row pads (55 in the pad), main's a via beside 66 and
none in a pad, and 607 mm of row line on the front against 323 mm. Vias beside the pads and
row lines on the front stand in the column lines' lanes.

So, where a board's vias are filled and capped (`Board::filled_vias`), `wire::route` now
plans the board once, marks the pads of each connection no more than 5 mm apart that came
out with a via or with no way (`plan::served_by_holes`), puts a hole in each of those pads
that can hold one (`plan::holes_before`: none where it would shut in another net's pin,
`Spots::shuts`, none where a strand already laid is in its way), and plans again from the
start with a hole priced at 2 mm (`ways::HOLE_FILLED`) where a via beside the pad is 8. A
board whose vias are not filled is routed exactly as before. Measured on p2 over ten orders,
`--filled-vias yes`, KiCad agreeing on every board and finding no errors:

| order | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | all | whole | CPU |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| main, open | 0 | 6 | 4 | 10 | 2 | 10 | 8 | 7 | 7 | 3 | 57 | 1 | 86,824 s |
| with the change | 0 | 2 | 0 | 0 | 0 | 0 | 0 | 3 | 1 | 0 | 6 | 7 | 43,799 s |

One route alone (order 0, sequoia-server) takes 11 min 49 s against 21 min 2 s, both whole;
a route draws the whole board about 100 times where main draws it 143 to 179 times. The
whole board has 4,802 mm of track and 468 vias against main's 5,223 mm and 522, and 97 to
116 vias in pads that parts are soldered to (main 5, the old board 152). Its long
connections are no straighter than main's (2.2 times the straight distance, 37 one-layer
runs over 30 mm against 34), and the six wires still undrawn over the ten orders are 6 to 55
mm on one layer, three of them the second driver's: the long wires above, not touched by
this. The same without the 5 mm limit is level (6 open, 6 whole, forty more vias in pads),
and so is the same without the keep-clear rule (5 open, 6 whole); the rule is kept because
the first form, the row pads listed by hand, left one driver pin shut in behind an LED's
hole in eight orders of ten. Beside it: easy2350, pendant-p1-66 and the earring the same bytes; the clean set
the same bytes on 236 of 236 boards; the wide set the same bytes on 1,134 of 1,135, the
other one its only board of six layers that ends inside the cap, whole in both.

The eight-layer pendant (pendant-e, vias filled by its layer count, never yet routed inside
a cap) to its first drawing, `WIRE_FIRST=1`: main plans it in 1,588 s with 86 connections
with no way, gives those holes one round at a time until 3,216 s (35 with no way), and its
first drawing leaves 216 wires undrawn, 251 not done in all, at 3,237 s. With the change the
second plan takes 379 s (28 with no way; 1,240 strands and 605 vias where the first had
1,625 and 673), the holes after it 230 s (18), and the first drawing leaves 150 undrawn, 168
not done, at 2,193 s. It has 377 vias in soldered pads against 100. (Main's run was sent an
interrupt at 3,000 s by my cap; it may have cut its rounds of holes short.)

**Step 1.2 counted before building it (2026-12-04).** Would keeping a wire whose strand is
as it was the round before give "most of p2's time back", as section 3 expected? No. Every
strand drawn was put in a class by what the same attempt had drawn before on its layer, and
the search's pieces summed (lab `keep-count.diff`, the same boards as main):

| share of the search's pieces | easy2350 | p2-132-usb6 |
|---|---|---|
| the first drawing of each attempt | 9% | 3% |
| later drawings: a line not seen before (pulled tight, bends to 0.05 mm) | 41% | 51% |
| later drawings: the same line, its gaps other ones (a via went in near it) | 13% | 12% |
| later drawings: the same gaps as a strand drawn before | 18% | 15% |
| a wire drawn again inside one drawing, to give way | 18% | 19% |

Keeping wires can save at most the third and fourth rows: a quarter of the search, a seventh
of a p2 route, and less than that where the wire would have come out the same from the memo.
A p2 route draws the whole board 142 times, 20 to 34 for each of its five attempts (I first
wrote 176: that count took in other lines of the log), and in each drawing some 200 of 1,050
to 1,270 strands lie on a line the attempt has not drawn before. Those and
the give-ways are the cost: 20,000 to 30,000 pieces a search against 6,500 in a first
drawing, and on easy2350 two thirds of all pieces are tried in the 862 searches that run into
the limit of 60,000. Whatever makes those searches shorter changes what they answer, and so
the board. Step 1.2 is not built.

**What the rounds fight over** (p2, order 0, `WIRE_TIMES=1 WIRE_LEFT=1`, lab `rounds-p2.err`).
After the pours the attempt that is kept leaves 35, 16, 16, 10, 16, 13, 6, 10, 9, 8, 11, 18,
23, 19, 11, 17, 11, 13, 13, 7, 7, 4, 5, 6, 2, 1, 0 wires undrawn over 27 drawings; the four
others wander the same way and end at 2 to 31. In each attempt 67 to 82 nets are ever
undrawn, 27 to 41 of them in five rounds or more, and they are the same nets in every
attempt; of a round's undrawn nets 41 to 47% were undrawn the round before. The places do
not repeat: 2,413 undrawn wires stick in 1,808 different gaps, 14 of them in five rounds or
more, half of them spread over 235 different square millimetres, 54% on the inner signal
layer. 2,390 of them are "no path in 0/45/90, and as planned it breaks a rule": against a via
1,475, another wire 590, a pad 308. So the plan has a way for every connection and the
drawing cannot draw some 1 to 3% of them, and laying those again moves the trouble to a
neighbour. On easy2350, of the searches that find no chain, half end having tried everything;
of the half that run into the limit, 81% end so given up to a hundred times the limit, and
14% find a chain (lab `chain-more.diff`). Looked at in one place (the inner layer's right
column, one round beside the finished board): the wires stick between the fan-out vias that
stand in the column, where the finished board has those vias elsewhere and six wires side by
side. A price kept on each gap, as section 3's step 2 has it, would see few of these again
under the same name.

**The trial's time measured properly.** Each request searched with the old figure and with
the trial's inside one easy2350 route (the old answer used): 55.6 s against 32.8 s, 41% off
the search. The whole-route times above do not show it because the trial's boards differ,
and so do the rounds their routes take. I had counted the trial's pieces and not measured
its time before sending it to be judged.

**Not done, and what they would take:**

- A map changed in place when a via goes in or out, instead of made again from the kept
  base: 16% of p2 at most now.
- The plan's vias checked together after every via (`plan::stand`, a copy of the board and
  every via asked of the checker) and before a search (`ways::together`): only the new via
  and those near it need asking, if the checker is shown to judge a via by what is near it.
- The searches that find no chain (28% of the drawing's pieces): each runs to the limit or
  to the end of what it can reach.
