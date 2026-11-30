//! A round board whose parts are turned to face its middle is routed in rings and spokes: a
//! wire between two such parts runs round the middle as an arc, and is written as one.

use board::Board;
use wire::polar::{pieces, Piece};

const MIDDLE: [f64; 2] = [40.0, 40.0];

/// A board of one layer pair with `parts` on it, round (30 mm about [`MIDDLE`]) or square.
fn board(parts: &str, round: bool) -> (Board, String) {
    let edge = if round { "(gr_circle (center 40 40) (end 70 40) (layer \"Edge.Cuts\") (width 0.1))" } else { "(gr_rect (start 10 10) (end 70 70) (layer \"Edge.Cuts\") (width 0.1))" };
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user))
         (net 0 \"\") (net 1 \"A\") (net 2 \"B\")
         {edge}
         {parts})"
    );
    let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.2,"min_copper_edge_clearance":0.3,"min_track_width":0.2}}},
        "net_settings":{"classes":[{"name":"Default","clearance":0.2,"track_width":0.25,"via_diameter":0.8,"via_drill":0.4}]}}"#;
    let (pcb, copper) = kicad::parse_board(&text).unwrap();
    (Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap()), text)
}

/// A pad 2 by 0.6 mm of net `net`, `out` mm from the middle at `at` degrees round it, turned
/// `turned` degrees from lying along the ring there.
fn pad(out: f64, at: f64, turned: f64, net: usize) -> String {
    let (x, y) = (MIDDLE[0] + out * at.to_radians().cos(), MIDDLE[1] + out * at.to_radians().sin());
    let angle = -(at + 90.0 + turned);
    format!("(footprint \"P\" (layer \"F.Cu\") (at {x} {y} {angle}) (pad \"1\" smd rect (at 0 0 {angle}) (size 2 0.6) (layers \"F.Cu\") (net {net} \"{}\")))", ["", "A", "B"][net])
}

fn routed(board: &Board) -> wire::Drawing {
    let (plan, drawing) = wire::route(board);
    assert!(plan.left.is_empty() && drawing.undrawn.is_empty());
    assert_eq!(wire::open(board, &plan, &drawing), 0);
    let (with, new) = wire::onto(board, &plan, &drawing);
    assert!(new.iter().all(|&id| board::check_item(&with, id).is_empty()));
    drawing
}

fn out(p: [f64; 2]) -> f64 {
    (p[0] - MIDDLE[0]).hypot(p[1] - MIDDLE[1])
}

/// Two pads that lie along one ring, a fifth of the way round from each other: the wire
/// between them is that ring, one arc from pad to pad, where the plain way is a straight
/// line with a bend at each end.
#[test]
fn pads_along_a_ring_are_joined_by_one_arc_of_it() {
    let (b, text) = board(&[pad(20.0, 200.0, 0.0, 1), pad(20.0, 272.0, 0.0, 1)].concat(), true);
    let drawing = routed(&b);
    assert_eq!(drawing.wires.len(), 1);
    let w = &drawing.wires[0];
    assert!(w.pts.iter().all(|&p| (out(p) - 20.0).abs() < 1e-6), "every point 20 mm from the middle");
    assert!(matches!(pieces(&w.pts)[..], [Piece::Arc(..)]), "{:?}", pieces(&w.pts));
    // Written as an arc, which reads back as the same copper.
    let (plan, drawing) = wire::route(&b);
    let written = wire::write(&text, &b, &plan, &drawing);
    assert_eq!(written.matches("(arc").count(), 1, "{written}");
    assert_eq!(written.matches("(segment").count(), 0);
    let (pcb, copper) = kicad::parse_board(&written).unwrap();
    let back = Board::new(&pcb, &copper, b.rules.clone());
    assert!(board::connectivity(&back).airlines.is_empty());
}

/// With a pin of another net on that ring between them, the wire steps in or out to a ring
/// that clears the pin and back: every arc of it is about the middle.
#[test]
fn a_ring_steps_round_what_stands_on_it() {
    let (x, y) = (MIDDLE[0] + 20.0 * 236f64.to_radians().cos(), MIDDLE[1] + 20.0 * 236f64.to_radians().sin());
    let pin = format!("(footprint \"P\" (layer \"F.Cu\") (at {x} {y}) (pad \"1\" thru_hole circle (at 0 0) (size 1.6 1.6) (drill 0.8) (layers \"*.Cu\" \"*.Mask\") (net 2 \"B\")))");
    let (b, _) = board(&[pad(20.0, 200.0, 0.0, 1), pad(20.0, 272.0, 0.0, 1), pin].concat(), true);
    let drawing = routed(&b);
    let made = pieces(&drawing.wires[0].pts);
    let arcs: Vec<(f64, f64, f64)> = made.iter().filter_map(|p| if let Piece::Arc(a, m, b) = *p { Some((out(a), out(m), out(b))) } else { None }).collect();
    assert!(arcs.len() >= 2, "{made:?}");
    assert!(arcs.iter().all(|&(a, m, b)| (a - m).abs() < 1e-6 && (a - b).abs() < 1e-6), "arcs about the middle: {arcs:?}");
    assert!(arcs.iter().any(|a| (a.0 - 20.0).abs() > 0.5), "one of them clear of the pin: {arcs:?}");
}

/// On a board that is not round, and between pads square to a round board's axes, wires are
/// drawn as they always were.
#[test]
fn only_pads_turned_to_the_middle_of_a_round_board_are_joined_in_rings() {
    let no_arc = |b: &Board| routed(b).wires.iter().all(|w| pieces(&w.pts).iter().all(|p| matches!(p, Piece::Line(..))));
    assert!(no_arc(&board(&[pad(20.0, 200.0, 0.0, 1), pad(20.0, 272.0, 0.0, 1)].concat(), false).0), "a square board");
    let square = |x: f64, y: f64| format!("(footprint \"P\" (layer \"F.Cu\") (at {x} {y}) (pad \"1\" smd rect (at 0 0) (size 2 0.6) (layers \"F.Cu\") (net 1 \"A\")))");
    assert!(no_arc(&board(&[square(25.0, 30.0), square(50.0, 22.0)].concat(), true).0), "pads square to the board");
}

/// A corner cut at 45 degrees is three pieces whose ends lie on one circle, and is no arc; a
/// run of an arc's chords is one, through a point of the circle halfway round it.
#[test]
fn chords_are_written_as_an_arc_and_a_cut_corner_is_not() {
    let corner = [[0.0, 0.0], [1.0, 0.0], [1.0 + 0.5f64.sqrt(), 0.5f64.sqrt()], [1.0 + 0.5f64.sqrt(), 1.0 + 0.5f64.sqrt()]];
    assert!(pieces(&corner).iter().all(|p| matches!(p, Piece::Line(..))));
    let chords: Vec<[f64; 2]> = (0..=40).map(|k| (k as f64 * 0.01, 10.0)).map(|(a, r): (f64, f64)| [r * a.cos(), r * a.sin()]).collect();
    let with_ends: Vec<[f64; 2]> = std::iter::once([11.0, -1.0]).chain(chords.iter().copied()).chain([[8.0, 5.0]]).collect();
    let made = pieces(&with_ends);
    assert!(matches!(made[..], [Piece::Line(..), Piece::Arc(..), Piece::Line(..)]), "{made:?}");
    let Piece::Arc(from, mid, to) = made[1] else { unreachable!() };
    assert_eq!((from, to), (chords[0], chords[40]));
    assert!((mid[0] - 10.0 * 0.2f64.cos()).abs() < 1e-9 && (mid[1] - 10.0 * 0.2f64.sin()).abs() < 1e-9);
}
