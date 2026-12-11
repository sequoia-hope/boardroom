# Boardroom

Boardroom is becoming one program with many crates: Projects, Compose and Route as modes of
one app, with the router rewritten here. **`governance/ENGINEERING_CONSTITUTION.md` is the law
for how work is done here and overrides this file: read it at the start of every session.** Its
core: look at the board (the designer's beside ours, every layer that matters) before settling
on a cause, before claiming a success, and before asking the owner anything. **Read `docs/one-system-spec.md` before any work on
the code**: it has the layout, the dependency rules, the order of work and where each crate
comes from. Nothing has to keep working during the migration, but `main` builds at every commit
and each step's commit message says what is broken.

This repository holds the Cargo workspace (`crates/`: `project`, a board project on disk;
`server`, the HTTP server; `boardroom`, the one binary, whose commands are functions in
`cli.rs`; `kicad`, the only reader and writer of KiCad files; `board`, the board model with the checker;
`intent`, `recognise`, `library`, `interfaces` and `examine` (the judge, from Composer's verifier);
`plan`, the new router's first stage, a prototype: each connection as a strand through the gaps between obstacles, before any copper, two of one net beside each other as one track, each strand in a gap kept from each of the gap's corners by what its own net must keep from it whatever lies between (a track that ends in a via does not shield the via from the next: `Sheet::out_from`), a net a custom rule holds to a length laid first and never longer than that, then the connections of pads inside a grid of pads (a ball not on its chip's rim, where a track passes between the balls round it), the deepest first, then the rest shortest first (`plan::order`, `plan::inside`), and a connection with no way given one by moving the strands that shut it in, or by moving the vias round its ends outward one at a time, the farthest first, until it has one;
`wire`, its second: each strand drawn alone as 0/45/90 pieces held by the corners it passes, kept only if the checker passes it (wires drawn earlier that are in its way drawn again round it where they can be), a connection that cannot be drawn laid again narrower and then another way, a connection the plan finds no way for, at first or after others are laid again, given a hole in its pad where the pad is bare (no solder paste on it), or the board is made with its vias filled and capped (six copper layers or more, as JLCPCB makes them unasked, or `--filled-vias yes`), and can hold one (a via inside the pad, its ring past the sides of a pin narrower than itself where vias are filled, its track on another layer) and laid again, and where the vias are filled a connection between pads no more than 5 mm apart that the plan first gave a via, or no way, given such holes in its pads before the board is planned again from the start, a hole there priced below a via beside the pad and none put where it would shut in another net's pin, nor among such a grid's pads or within a pitch of them, whatever pad it is in, since a ball with a via in it lets no track past and the balls that can hold none leave between the others (`plan::served_by_holes`, `plan::holes_before`, `plan::grids`), a poured net left to its pour (and a connection the pours leave open again laid again; one whose net has an inner plane nothing reaches yet goes down to that plane by a via of its own; two pours of a net still apart are joined by a via where one lies over the other), a pad the wires leave too few thermal spokes given one drawn by hand, or the pour its spokes end in a via to the net's pour on another layer, or those wires laid another way, a wire between pads turned to face the middle of a round board drawn in rings and spokes about that middle, its rings written as arcs (`wire::polar`), a wire that finds no chain in the eight directions and passes pads turned from them (an LED set at its own angle, whose pads leave a channel no track in 0/45/90 can follow) drawn with pieces along those pads' sides as well, each costing as much again (`chain::Turned`), each wire drawn straighter at the end where it steps sideways, or out and back, for nothing that is in its way (`wire::straight`), each piece of a wire that runs nearer other nets' copper than twice its clearance then slid away from it where there is room, to the middle where it is between two, where it meets its own pad and a pour's passage beside it left as they are (`wire::spread`), and a board routed four more ways beside the first, with each fine-pitch part's way out settled first, a row of vias for each row of its pads (spread along the row, or at the pads' tips staggered as a designer places them, a pad whose tip has a pad of the other side opposite it given the nearest place beside), and each of those two again squeezed (a wire that finds no path drawn before the wires beside it, and the vias at the gap a wire still stuck in moved a twentieth or a tenth of a millimetre away from its line, one at a time: `plan::shift`, `wire::nudge`), the one leaving least open kept, and a way well behind the others once its pours are joined dropped before its end, and a two-layer board poured on one side only, the side its surface-mount pads are not on, routed one way more with that side kept as its ground (a track there costs four times its length, so a connection crosses it in a short hop and the pour stays whole: `plan::ground_side`, `plan::keep_ground`; what that still leaves open is laid again with the side let to it at the price of the other, the rest staying: `wire::let_ground`; and a pad of a poured net that its pour does not reach goes down to a layer the plan keeps as a plane, the kept ground side among them, by a via of its own beside it wherever the track to the next such pad would cost more, so that the net's pads on the parts' side are not chained with tracks: `wire::own_way_down`), that way the board where it comes out whole or leaves no more open than the best of the others, and given up where it falls well behind the first way as the pours are joined (`wire::route`, on six threads and one more for each layer);
`grid`, `morph`, `topo` and `ultraroute`, the old router whole (a grid search, a mover of drawn copper, a triangulated search, and its driver: `boardroom route --mode old`);
`route`, the router's top level: a board file in, routed copper, pictures and a report out (`boardroom route`), the checker's verdict on a board (`boardroom check`), and each pour's pieces and necks (`boardroom pours`);
`packages`, `packages/` as the source of boards' blocks: a layout's copper and rule areas round its chip (`areas.json`) placed on a board as zones and `.kicad_dru` rules, compared with the board's copy and accepted or declined (`boardroom blocks`, pins in `<board>.blocks.json`), and a pour it keeps joined checked section by section;
`scene`, plain drawing data and its mesh; `render`, a board as a scene, with the WebGL renderer in
`crates/render/js`; `wasm`, the browser module, built by `web/scripts/wasm.sh`; `gtk`, the native
window; `gpl/kicad-text`, the GPL text program that is run and never linked; `crates/boardroom/tests/layers.rs` enforces the spec's
dependency rules, so a new crate must be added to a group there), the web app (`web/`, with the shared store in `web/store/`), the
viewer (`view/`, pcbview, run by `scripts/view.sh`), Composer's chip packages and research library (`packages/`, `library/`), the design specs (`docs/`), the upstream
`pcb-design` skill (`.claude/skills/pcb-design/`), the board scripts
(`scripts/{doctor,view,route}.sh`), the board-project skeleton (`template/`, instantiated by
`scripts/new-board.sh`), and the worked example (`examples/easy2350/`). The root itself is not
a board project (`template/CLAUDE.md` is the board-repo version).

- **Build and serve:** `./build.sh` (book cores with `reserve`) and `./serve.sh --port N` (never
  hardcode a port). The toolchain is pinned in `rust-toolchain.toml`. `cargo build` builds the
  server; the window is `cargo build -p boardroom-gtk`.
- **Checks:** `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`
  (booked with `reserve`), and in `web/` `npm run test:store`, `test:stale` and `test:board`
  (after `scripts/wasm.sh` and `npm run build:pages`). `BOARD_SHOT=out.png npm run test:board`
  saves a picture of the Board tab: look at it after changing what is drawn.
- **The new router is `boardroom route <board.kicad_pcb> [--out DIR]`** (default `route/<board>/`
  in the board's project; it keeps each pour the board's pinned blocks keep joined whole, from
  `packages/` or `--packages DIR`; `--filled-vias yes|no` says whether the board is ordered with
  its vias filled and capped, so that one may stand in a soldered pad, where its layer count
  does not: the report counts those vias and notes that the board must be ordered so; while it
  runs it keeps `partial/` in its output, a `trace.log` of its stages and the board so far under
  a new number at least every ten minutes or `--save-every SECONDS`, so a run stopped or killed
  has left what it had, and a run that ends leaves `trace.log`); `boardroom check <board.kicad_pcb>` gives our checker's faults and open
  connections. It is a prototype: judge a change to it on our own boards (`bench/tier.py ours`, each routed
  in several shaken orders, `PLAN_JITTER=1..4`, KiCad's DRC beside ours: owner, 2026-11-26;
  the two flex earrings, earring-v2a and rgb-earring, are not goals and their counts are not
  a measure, rings are not pursued on our dense round boards, and p2-132-usb6 is the board to
  drive to closure: owner, 2026-11-30),
  with `bench/tier.py clean` as the guard that nothing got worse (the boards whose designer's
  own finished board passes KiCad's DRC, errors no copper can cause aside: the owner's test set
  since 2026-11-22, and no design rule is relaxed to get a board through), a change that
  alters every board's copper also set beside the build before it on `bench/tier.py wide`
  (every corpus board its designer left nothing unconnected on, for build beside build only:
  owner, 2026-12-03), and after a run rebuild the gallery the owner
  reviews (`bench/gallery.py`, pages in the lab). A run gives the
  same board byte for byte every time it is asked the same thing: `bench/again.py SET` routes
  each board several times and names any that differ.
  **`boardroom route <board.kicad_pcb> --close old [--close-seconds S]`** routes with the new
  router and then hands what is left open to the old one, in the same process (`route::close`):
  the new router's copper kept and not the old router's to rewrite, what the pours join left to
  the pours, inner planes kept free of signals. `closed.kicad_pcb` is written beside
  `routed.kicad_pcb` where it has fewer open, no more copper faults and no more pads short of
  spokes; the report's `closed` says how many nets' copper the old router changed. Its copper
  is kept there as it lays it (any angle, its own widths). The new router then draws that
  copper again (`route::close::redraw`, `wire::redraw`, `plan::read`; owner, 2026-11-26): each
  track and via the old router added is taken off, read back as a strand of a plan of the
  board without it (tracks that meet in a T as strands side by side; a new track that ends on
  a track that stays ends there), and drawn in 0/45/90 at our widths with our vias, every wire
  put to the checker; what cannot be read or drawn is left as the old router laid it and the
  rest drawn round it. That is `redrawn.kicad_pcb`, written where it has no more open and no
  more faults than `closed.kicad_pcb`; the report's `closed.redrawn` says how many of the old
  router's tracks and vias were drawn again and why each of the rest was not.
  `boardroom redraw <before.kicad_pcb> <after.kicad_pcb> --out <out.kicad_pcb>` does the same
  for any two boards of one design. Copper the closing or the drawing again leaves ending on
  nothing (the rest of a track the old router laid another way, a via joining one layer, a
  short end piece all of whose copper KiCad counts for one end, where the joint without it
  is as wide as the rules ask: KiCad's dangling tracks and vias, which our checker does not
  count; the new router's own are taken off as it ends, `wire::loose`) is taken off both
  boards before they are judged (`wire::loose::trim`, the report's `closed.trimmed` and
  `closed.redrawn.trimmed`); `boardroom trim <board.kicad_pcb> --out <out.kicad_pcb>` does
  that for any board's unlocked copper, and `boardroom straighten <board.kicad_pcb> --out
  <out.kicad_pcb>` draws any board's unlocked tracks straighter as the router does its own at
  its end (`wire::straight`: a step goes only where nothing lies between the old pieces and
  the new, all the old ones joined is still joined, and the checker passes it; wires that
  step together, each in the next one's way, are left). A line or an arc drawn on copper with a net (KiCad 8 and
  later) is held as track that stays, not as a pour: it is owed a connection and a wire may
  end on it (`Board::new`; oasis_ledboard's ring). Copper written onto a board never takes a uuid the
  board has already, whatever seed its uuids are drawn from (`kicad::write`): KiCad names an
  item by its uuid, and its report names the wrong track where two share one. `--close grid` hands over to the old router's grid search
  only (nothing already on the board moved: seconds, a few nets changed, the new router's look
  kept, fewer closed; a net it changed without closing anything on it is put back as it was;
  the ladder in lab `patches/redraw-2026-11-27`). `boardroom close <board.kicad_pcb> [--out DIR]
  [--with old|grid]` is the closing alone, on the `routed.kicad_pcb` an earlier route left in
  DIR. The closing works to a time limit, so one that runs into
  it is not repeatable byte for byte.
  **The old router is here too, as `boardroom route --mode old <board.kicad_pcb> -o OUT.kicad_pcb [its own words]`**
  (`--help` after it lists them; crates `grid`, `morph`, `topo` and `ultraroute`, its code as it
  stood at ultraroute 9512c88, on the same `kicad` and `board`): the two are modes of one
  router and share their code (owner, 2026-11-26), parts of the old one are tried inside the
  new one, each judged on the test set and by the owner's eye, and the new router's look is
  kept. It gives the same board byte for byte as its frozen binary
  (`ultraroute-lab/bin/sqpad-9512c88/ultraroute`): check that after any change to `board` or
  `kicad` (lab `patches/old-import-2026-11-26/compare.py`). The GPL crates (`copperroute`,
  `freerouting`, `kicad-text`) are never linked.
  Board repos' `scripts/route.sh` still runs the old router as a built binary (`$ULTRAROUTE`).
- **Making a board repo:** run `scripts/new-board.sh <dir> [--name <title>] [--github <owner>/<repo> [--private]]`,
  which copies `template/`, the upstream skill and `scripts/{doctor,view,route}.sh`, and adds
  `vendor/pcbview` and `vendor/ultraroute` submodules at the last pins of the old repositories
  (board repos stay on those until `boardroom new` replaces the script).
- **Board work** happens in board repos or in `examples/easy2350/`. Load the
  `pcb-design` skill in `.claude/skills/pcb-design/` for any board work and follow its
  phases and gates. Start every board session by reading `.claude/skills/pcb-design/LESSONS.md`
  and the project's `design/status.json`, and resume from the last passed gate in
  `design/gates/`.
- In a board project (and `examples/easy2350/`), KiCad projects live in
  `hw/<board>/<variant>/`, and the static project page is `index.html` (status from
  `design/status.json` plus the embedded viewer; served in board repos with
  `./serve.sh --port N`).
- The viewer is pcbview, in `view/` here (in a board repo, pinned at `vendor/pcbview`). Build the
  example's viewer with `scripts/view.sh build examples/easy2350/pcbview.toml` (or
  `scripts/view.sh build pcbview.toml` in a board repo). Never edit generated files under
  `viewer/`, or `vendor/` in a board repo. `view/` is Boardroom's own code now and is edited here.
- `README.md` is the suite's map for agents (projects, repos, pages, board-repo layout).
  Keep it true when the suite changes.
- Update `design/status.json` and rebuild the viewer at every gate during board work.
- When the user corrects you, add the rule to `.claude/skills/pcb-design/LESSONS.md`.
