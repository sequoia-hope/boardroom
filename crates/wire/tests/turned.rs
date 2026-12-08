//! Parts set at an odd angle: the pads of an LED turned twenty degrees from the board's axes
//! leave a channel between them that is turned as they are, a little wider than a track with
//! its clearances, and longer than a track in any of the eight directions can stay in. A track
//! through it runs as the pads do, as a person draws it. Round pendant e (the owner's board
//! of 235 LEDs set in a sunflower's spirals, each at its own angle), 2026-12-08: at its first
//! drawing 150 wires of 1,254 found no path, most of them at such channels.

use board::Board;
use wire::chain::{chain, Corner, Course, Gap, Stage, Turned, Wall};

type P = [f64; 2];

/// The four pads of an LED at `at` turned `turn` degrees, as KiCad turns a part, each a net of
/// its own, and a pad of net N above it and below: on a board so narrow that the only way from
/// the one to the other on the front is between the LED's pads.
fn board(turn: f64) -> Board {
    let (cx, cy) = (1.5, 2.0);
    let (s, c) = turn.to_radians().sin_cos();
    let mut pads = String::new();
    for (k, (x, y)) in [(-0.4, -0.4), (0.4, -0.4), (-0.4, 0.4), (0.4, 0.4)].into_iter().enumerate() {
        let (px, py) = (cx + x * c + y * s, cy - x * s + y * c);
        pads += &format!("(pad \"{}\" smd rect (at {px:.6} {py:.6} {turn}) (size 0.45 0.45) (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") (net {} \"L{k}\")) ", k + 1, k + 2);
    }
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (36 \"B.Paste\" user) (37 \"F.Paste\" user) (38 \"B.Mask\" user) (39 \"F.Mask\" user) (44 \"Edge.Cuts\" user))
         (setup (pad_to_mask_clearance 0))
         (net 0 \"\") (net 1 \"N\") (net 2 \"L0\") (net 3 \"L1\") (net 4 \"L2\") (net 5 \"L3\")
         (gr_rect (start 0.45 0) (end 2.55 4) (layer \"Edge.Cuts\") (width 0.05))
         (footprint \"D1\" (layer \"F.Cu\") (at 0 0) (property \"Reference\" \"D1\") {pads})
         (footprint \"A\" (layer \"F.Cu\") (at 0 0) (property \"Reference\" \"A\") (pad \"1\" smd rect (at 1.5 0.6) (size 0.45 0.45) (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") (net 1 \"N\")))
         (footprint \"B\" (layer \"F.Cu\") (at 0 0) (property \"Reference\" \"B\") (pad \"1\" smd rect (at 1.5 3.4) (size 0.45 0.45) (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") (net 1 \"N\"))))"
    );
    let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.1,"min_copper_edge_clearance":0.2,"min_track_width":0.1,"min_hole_clearance":0.2,"min_hole_to_hole":0.254,"min_via_annular_width":0.05,"min_via_diameter":0.2,"min_through_hole_diameter":0.15}}},
        "net_settings":{"classes":[{"name":"Default","clearance":0.1,"track_width":0.1,"via_diameter":0.3,"via_drill":0.15}]}}"#;
    let (pcb, copper) = kicad::parse_board(&text).unwrap();
    Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap())
}

/// The board's one connection planned and drawn.
fn drawn(board: &Board) -> (plan::Plan, wire::Drawing) {
    let mut plan = plan::start(board);
    plan::add(board, &mut plan, plan::wants(&board::connectivity_without_pours(board).airlines));
    plan::tidy(board, &mut plan);
    let drawing = wire::draw(board, &plan);
    (plan, drawing)
}

/// How far a piece is from the nearest of the eight directions turned `turn` degrees, degrees.
fn off(a: P, b: P, turn: f64) -> f64 {
    let at = (b[1] - a[1]).atan2(b[0] - a[0]).to_degrees() - turn;
    (at / 45.0 - (at / 45.0).round()).abs() * 45.0
}

/// Between the pads of an LED turned twenty degrees the track runs as the pads do, and in the
/// eight directions before and after: it is not left to the plan's line, at whatever angles
/// that lies, nor undrawn.
#[test]
fn a_track_between_the_pads_of_a_turned_part_runs_as_they_do() {
    let board = board(20.0);
    let (plan, drawing) = drawn(&board);
    assert!(plan.vias.is_empty() && plan.left.is_empty(), "{} vias, {} with no way", plan.vias.len(), plan.left.len());
    assert!(drawing.undrawn.is_empty(), "{:?}", drawing.undrawn.iter().map(|u| &u.why).collect::<Vec<_>>());
    let [wire] = &drawing.wires[..] else { panic!("{} wires", drawing.wires.len()) };
    assert!(!wire.as_planned, "{:?}", wire.pts);
    // Each piece in one of the eight directions or as the LED is turned (KiCad turns a part
    // the other way about from the way angles run here), and one at least as the LED is.
    let pieces: Vec<(f64, f64)> = wire.pts.windows(2).map(|w| (off(w[0], w[1], 0.0), off(w[0], w[1], -20.0))).collect();
    assert!(pieces.iter().all(|p| p.0 < 1e-3 || p.1 < 1e-3), "{:?}", wire.pts);
    assert!(pieces.iter().any(|p| p.1 < 1e-3 && p.0 > 1.0), "{:?}", wire.pts);
    let (with, ids) = wire::onto(&board, &plan, &drawing);
    assert!(ids.iter().all(|&id| board::check_item(&with, id).is_empty()));
}

/// The same LED set straight is passed as it always was, in the eight directions alone.
#[test]
fn a_part_set_straight_is_passed_in_the_eight_directions() {
    let board = board(0.0);
    let (_, drawing) = drawn(&board);
    assert!(drawing.undrawn.is_empty(), "{:?}", drawing.undrawn.iter().map(|u| &u.why).collect::<Vec<_>>());
    assert!(drawing.wires.iter().all(|w| !w.as_planned && w.pts.windows(2).all(|p| off(p[0], p[1], 0.0) < 1e-3)));
}

/// A channel a millimetre long and 0.35 mm wide, turned twenty degrees, by its four corners
/// and two sides, each kept 0.14 mm from: the course of a wire from below it to above.
fn channel() -> (Course, Vec<P>) {
    let turn = 70.0f64.to_radians();
    let (u, n) = ([turn.cos(), turn.sin()], [-turn.sin(), turn.cos()]);
    let at = |along: f64, across: f64| [along * u[0] + across * n[0], along * u[1] + across * n[1]];
    // On the wire's left as it runs up the channel, and on its right, at each end.
    let (left, right) = ([at(0.0, 0.175), at(1.0, 0.175)], [at(0.0, -0.175), at(1.0, -0.175)]);
    let corners = |k: usize| vec![Corner { at: left[k], r: 0.14, left: true }, Corner { at: right[k], r: 0.14, left: false }];
    let gap = |k: usize| Gap { ends: [right[k], left[k]], lo: 0.4, hi: 0.6, forward: u, mid: at(k as f64, 0.0) };
    let walls = vec![Wall { a: left[0], b: left[1], r: 0.14 }, Wall { a: right[0], b: right[1], r: 0.14 }];
    let stages = vec![Stage { corners: corners(0), walls: Vec::new() }, Stage { corners: [corners(0), corners(1)].concat(), walls }, Stage { corners: corners(1), walls: Vec::new() }];
    let course = Course { a: [-0.2, -1.0], b: [0.6, 2.0], gaps: vec![gap(0), gap(1)], stages, least: 0.05, ..Default::default() };
    (course, [left, right].concat())
}

/// The eight directions find no chain through a turned channel; with the directions of the
/// pads that make it they find one, a piece of it along the channel.
#[test]
fn a_turned_channel_is_passed_along_its_sides() {
    let (course, corners) = channel();
    assert!(chain(&course, 14).is_err());
    let along = vec![Turned { turn: 25.0f64.to_radians(), corners }];
    let path = chain(&Course { along, ..course }, 14).unwrap();
    assert!(path.pts.windows(2).all(|w| off(w[0], w[1], 0.0) < 1e-3 || off(w[0], w[1], 25.0) < 1e-3), "{:?}", path.pts);
    assert!(path.pts.windows(2).any(|w| off(w[0], w[1], 70.0) < 1e-3 && (w[1][1] - w[0][1]) > 0.5), "{:?}", path.pts);
}
