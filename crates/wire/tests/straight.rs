//! Wires drawn straighter once all are drawn: a sideways step or a step out and back goes
//! where nothing stands in the way of the straight piece, and stays where something does.

use board::Board;
use wire::straight::{holding, shorter, straight};
use wire::{Drawing, Wire};

fn board(parts: &str) -> Board {
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user))
         (net 0 \"\") (net 1 \"A\") (net 2 \"B\")
         (gr_rect (start 0 0) (end 30 20) (layer \"Edge.Cuts\") (width 0.1))
         {parts})"
    );
    let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.2,"min_copper_edge_clearance":0.3,"min_track_width":0.2}}},
        "net_settings":{"classes":[{"name":"Default","clearance":0.2,"track_width":0.25,"via_diameter":0.8,"via_drill":0.4}]}}"#;
    let (pcb, copper) = kicad::parse_board(&text).unwrap();
    Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap())
}

fn pad(x: f64, y: f64, net: usize) -> String {
    format!("(footprint \"P\" (layer \"F.Cu\") (at {x} {y}) (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net {net} \"{}\")))", ["", "A", "B"][net])
}

fn wire(net: u32, pts: &[[f64; 2]]) -> Wire {
    Wire { layer: 0, strand: 0, net, width: 0.25, pts: pts.to_vec(), as_planned: false }
}

fn straightened(b: &Board, wires: Vec<Wire>) -> Vec<Vec<[f64; 2]>> {
    let plan = plan::start(b);
    let drawing = Drawing { wires, ..Default::default() };
    let (made, _) = straight(b, &plan, &drawing);
    let (with, new) = wire::onto(b, &plan, &made);
    assert!(new.iter().all(|&id| board::check_item(&with, id).is_empty()));
    assert_eq!(wire::open(b, &plan, &made), wire::open(b, &plan, &drawing));
    made.wires.into_iter().map(|w| w.pts).collect()
}

fn near(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(p, q)| (p[0] - q[0]).abs() < 1e-6 && (p[1] - q[1]).abs() < 1e-6)
}

/// A wire that leaves its pad at 45 degrees, runs across, steps down half a millimetre and
/// runs on across to its other pad.
const STEPPED: [[f64; 2]; 6] = [[3.0, 5.0], [5.0, 7.0], [10.0, 7.0], [10.5, 7.5], [20.0, 7.5], [22.5, 10.0]];

#[test]
fn a_sideways_step_goes_where_the_way_is_clear() {
    let b = board(&[pad(3.0, 5.0, 1), pad(22.5, 10.0, 1)].concat());
    let made = straightened(&b, vec![wire(1, &STEPPED)]);
    // The piece before the step is drawn on the line of the piece after it: the first
    // 45-degree piece runs on down to that line.
    assert!(near(&made[0], &[[3.0, 5.0], [5.5, 7.5], [20.0, 7.5], [22.5, 10.0]]), "{:?}", made[0]);
}

#[test]
fn a_step_stays_where_copper_of_another_net_lies_in_the_way() {
    // A pad of another net just under the first run, which cannot come down onto the second's
    // line across it; and one just over the second, too near for it to go up onto the first's.
    let b = board(&[pad(3.0, 5.0, 1), pad(22.5, 10.0, 1), pad(7.5, 8.0, 2), pad(15.0, 6.2, 2)].concat());
    let made = straightened(&b, vec![wire(1, &STEPPED)]);
    assert!(near(&made[0], &STEPPED), "{:?}", made[0]);
    // With only the first of them the second run goes up, and the step is gone that way.
    let b = board(&[pad(3.0, 5.0, 1), pad(22.5, 10.0, 1), pad(7.5, 8.0, 2)].concat());
    let made = straightened(&b, vec![wire(1, &STEPPED)]);
    assert!(near(&made[0], &[[3.0, 5.0], [5.0, 7.0], [19.5, 7.0], [22.5, 10.0]]), "{:?}", made[0]);
}

#[test]
fn a_step_stays_where_another_wire_of_the_net_joins_the_wire_at_it() {
    // A second wire of the net ends on the middle of the step: neither run can be drawn on
    // the other's line and leave it joined.
    let b = board(&[pad(3.0, 5.0, 1), pad(22.5, 10.0, 1), pad(10.25, 3.0, 1)].concat());
    let made = straightened(&b, vec![wire(1, &STEPPED), wire(1, &[[10.25, 3.0], [10.25, 7.25]])]);
    assert!(near(&made[0], &STEPPED), "{:?}", made[0]);
    // Ending on the corner the step starts at, it is still joined when the second run goes
    // up onto the first's line.
    let made = straightened(&b, vec![wire(1, &STEPPED), wire(1, &[[10.25, 3.0], [10.0, 3.25], [10.0, 7.0]])]);
    assert!(near(&made[0], &[[3.0, 5.0], [5.0, 7.0], [19.5, 7.0], [22.5, 10.0]]), "{:?}", made[0]);
}

#[test]
fn a_step_out_and_back_is_one_straight_piece() {
    let b = board(&[pad(3.0, 7.0, 1), pad(25.0, 7.0, 1)].concat());
    let bump = [[3.0, 7.0], [8.0, 7.0], [8.5, 6.5], [12.0, 6.5], [12.5, 7.0], [25.0, 7.0]];
    let made = straightened(&b, vec![wire(1, &bump)]);
    assert!(near(&made[0], &[[3.0, 7.0], [25.0, 7.0]]), "{:?}", made[0]);
    // Round a pad of another net it stays.
    let b = board(&[pad(3.0, 7.0, 1), pad(25.0, 7.0, 1), pad(10.25, 7.6, 2)].concat());
    let made = straightened(&b, vec![wire(1, &bump)]);
    assert!(near(&made[0], &bump), "{:?}", made[0]);
}

#[test]
fn a_wire_stays_on_the_side_it_is_of_what_it_goes_round() {
    // A wire out round a pad of another net and back, the pad well clear of the straight line
    // between: the checker would pass that line, and the pad would be on the wire's other
    // side, which is not the way the plan laid it.
    let round = [[3.0, 7.0], [7.0, 7.0], [10.0, 4.0], [13.0, 4.0], [16.0, 7.0], [25.0, 7.0]];
    let b = board(&[pad(3.0, 7.0, 1), pad(25.0, 7.0, 1), pad(11.5, 5.4, 2)].concat());
    let made = straightened(&b, vec![wire(1, &round)]);
    assert!(near(&made[0], &round), "{:?}", made[0]);
    // With no pad there it is one straight piece.
    let b = board(&[pad(3.0, 7.0, 1), pad(25.0, 7.0, 1)].concat());
    let made = straightened(&b, vec![wire(1, &round)]);
    assert!(near(&made[0], &[[3.0, 7.0], [25.0, 7.0]]), "{:?}", made[0]);
}

#[test]
fn a_wire_that_left_its_pad_before_it_turned_still_does() {
    // Out of the pad along its length, up, and away at 45 degrees: the lines of the first
    // piece and the last meet inside the pad, and the wire would turn there.
    let out = [[3.0, 7.0], [6.0, 7.0], [6.0, 4.3], [8.3, 2.0]];
    let b = board(&[pad(3.0, 7.0, 1), pad(8.3, 2.0, 1)].concat());
    let made = straightened(&b, vec![wire(1, &out)]);
    assert!(near(&made[0], &out), "{:?}", made[0]);
    // Started a millimetre further from the pad's middle, it turns clear of the pad.
    let out = [[2.6, 7.0], [6.0, 7.0], [6.0, 5.3], [8.3, 3.0]];
    let b = board(&[pad(3.0, 7.0, 1), pad(8.3, 3.0, 1)].concat());
    let made = straightened(&b, vec![wire(1, &out)]);
    assert!(near(&made[0], &[[2.6, 7.0], [4.3, 7.0], [8.3, 3.0]]), "{:?}", made[0]);
}

#[test]
fn a_run_that_the_straighter_one_would_cross_stays() {
    // Across, up through where the straighter wire would run, on and away at 45 degrees: what
    // lies between the old pieces and the new is two shapes, and a pad of another net in the
    // further one is on the other side of the wire after. (Two rules each hold this one: no
    // new piece may cross an old one, and nothing may lie between them. No board is known
    // where only the first does.)
    let over = [[3.0, 15.0], [13.0, 15.0], [13.0, 5.0], [17.0, 5.0], [19.0, 3.0]];
    let b = board(&[pad(3.0, 15.0, 1), pad(19.0, 3.0, 1), pad(14.1, 6.2, 2)].concat());
    let made = straightened(&b, vec![wire(1, &over)]);
    assert!(near(&made[0], &over), "{:?}", made[0]);
}

#[test]
fn a_run_is_taken_as_fewer_pieces_only_on_its_own_lines() {
    let one = |pts: &[[f64; 2]]| shorter(pts, 0.1, 0.25).into_iter().next();
    // Two steps down, one after the other: the first piece and the last but one meet at 45.
    let stairs = [[0.0, 0.0], [2.0, 0.0], [2.5, 0.5], [4.0, 0.5], [4.5, 1.0], [8.0, 1.0]];
    assert!(one(&stairs[..5]).is_some_and(|made| near(&made, &[[0.0, 0.0], [3.5, 0.0], [4.5, 1.0]])));
    // The pieces at its ends on one line: one piece.
    assert_eq!(one(&[[0.0, 0.0], [2.0, 0.0], [2.5, 0.5], [3.0, 0.0], [5.0, 0.0]]), Some(vec![[0.0, 0.0], [5.0, 0.0]]));
    // A corner cut at 45 degrees is not a step: its ends are square to each other, and it
    // has no more bends than a corner must.
    assert_eq!(one(&[[0.0, 0.0], [2.0, 0.0], [3.0, 1.0], [3.0, 3.0]]), None);
    // The place the first and last pieces meet lies before the first one's start: no.
    assert_eq!(one(&[[3.0, 0.0], [3.2, 0.0], [3.7, 0.5], [3.7, 1.0], [3.2, 1.5], [2.0, 1.5], [1.0, 0.5]]), None);
    // Square to each other past a step: the corner cut on the line the step's piece lies on.
    let made = one(&[[0.0, 0.0], [2.0, 0.0], [2.5, 0.5], [3.0, 0.5], [3.5, 1.0], [3.5, 3.0]]);
    assert!(made.as_ref().is_some_and(|m| near(m, &[[0.0, 0.0], [2.0, 0.0], [3.5, 1.5], [3.5, 3.0]])), "{made:?}");
}

/// Two wires of a net that meet at a point, one up to it and one down from it, where a via
/// between them went: the point is no longer anything, and the peak goes for a cut corner.
#[test]
fn where_two_wires_meet_at_nothing_the_corner_between_them_is_cut() {
    let b = board(&[pad(3.0, 7.0, 1), pad(12.0, 15.0, 1)].concat());
    let up = wire(1, &[[3.0, 7.0], [11.5, 7.0], [11.8, 6.7]]);
    let down = Wire { width: 0.2, ..wire(1, &[[11.8, 6.7], [12.0, 6.9], [12.0, 15.0]]) };
    let made = straightened(&b, vec![up, down]);
    assert_eq!(made.len(), 2, "one wire of each width still: {made:?}");
    let all: Vec<[f64; 2]> = made[0].iter().chain(&made[1][1..]).copied().collect();
    assert!(near(&all, &[[3.0, 7.0], [11.8, 7.0], [12.0, 7.2], [12.0, 15.0]]), "{all:?}");
}

#[test]
fn of_runs_that_together_do_harm_a_harmless_many_are_kept() {
    // Harmless up to six of ten: six are kept, and neither none nor all ten is asked about.
    let asked = std::cell::RefCell::new(Vec::new());
    let holds = |most: usize| {
        asked.borrow_mut().push(most);
        most <= 6
    };
    assert_eq!(holding(10, &holds), 6);
    assert!(asked.borrow().iter().all(|&m| m > 0 && m < 10), "{:?}", asked.borrow());
    // Harm in the first run alone: none.
    assert_eq!(holding(10, &|_| false), 0);
    assert_eq!(holding(1, &|_| unreachable!()), 0);
}
