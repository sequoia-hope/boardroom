//! A ball that can hold no hole, shut in by its neighbours' strands: a neighbour is given a
//! hole in its own ball and laid again after it, as a designer drills the ball beside (round
//! pendant e, 2026-12-09: its driver's ball B4 has an LED's pad under it, and ball C4's track
//! ran round it; the designer drills C4).

use board::{Board, ItemId};

/// Three by three balls 0.2 mm across at 0.5 mm on the front, each of its own net, with a pad
/// of each ball's net out past the cluster, too narrow for a via's hole; under the middle
/// ball, on the back, a pad of another net, so that no via can stand in it. Tracks 0.09 mm,
/// 0.09 mm apart, vias 0.25 mm across with a 0.15 mm hole, 0.2 mm kept from a hole; six copper
/// layers, so the board's vias are filled.
fn board() -> Board {
    let (mut nets, mut balls, mut outs) = (String::new(), String::new(), String::new());
    for r in 0..3 {
        for c in 0..3 {
            let n = 1 + r * 3 + c;
            let (x, y) = (5.0 + 0.5 * c as f64, 5.0 + 0.5 * r as f64);
            nets += &format!("(net {n} \"N{n}\") ");
            balls += &format!("(pad \"{n}\" smd circle (at {x} {y}) (size 0.2 0.2) (layers \"F.Cu\" \"F.Mask\") (net {n} \"N{n}\")) ");
            // The four side balls' pads 3 mm beyond the opposite side, so that their strands
            // pass between the balls round the middle one; the corners' out from the middle;
            // the middle ball's past the south-east corner.
            let (px, py) = match (r, c) {
                (0, 1) => (5.5, 8.5),
                (2, 1) => (5.5, 2.5),
                (1, 0) => (8.5, 5.5),
                (1, 2) => (2.5, 5.5),
                (1, 1) => (9.5, 7.0),
                _ => (5.5 + 1.8 * (c as f64 - 1.0), 5.5 + 1.8 * (r as f64 - 1.0)),
            };
            outs += &format!("(pad \"{n}\" smd rect (at {} {}) (size 0.12 0.4) (layers \"F.Cu\" \"F.Mask\") (net {n} \"N{n}\")) ", px, py);
        }
    }
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (1 \"In1.Cu\" signal) (2 \"In2.Cu\" signal) (3 \"In3.Cu\" signal) (4 \"In4.Cu\" signal) (31 \"B.Cu\" signal) (38 \"B.Mask\" user) (39 \"F.Mask\" user) (44 \"Edge.Cuts\" user))
         (setup (pad_to_mask_clearance 0))
         (net 0 \"\") {nets} (net 10 \"UNDER\")
         (gr_rect (start 0 0) (end 11 11) (layer \"Edge.Cuts\") (width 0.05))
         (footprint \"U\" (layer \"F.Cu\") (at 0 0) (property \"Reference\" \"U1\") {balls})
         (footprint \"P\" (layer \"F.Cu\") (at 0 0) (property \"Reference\" \"P1\") {outs})
         (footprint \"L\" (layer \"B.Cu\") (at 0 0) (property \"Reference\" \"D1\") (pad \"1\" smd rect (at 5.5 5.5) (size 0.3 0.3) (layers \"B.Cu\" \"B.Mask\") (net 10 \"UNDER\"))))"
    );
    let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.09,"min_copper_edge_clearance":0.2,"min_track_width":0.09,"min_hole_clearance":0.2,"min_hole_to_hole":0.2,"min_via_annular_width":0.05,"min_via_diameter":0.25,"min_through_hole_diameter":0.15}}},
        "net_settings":{"classes":[{"name":"Default","clearance":0.09,"track_width":0.09,"via_diameter":0.25,"via_drill":0.15}]}}"#;
    let (pcb, copper) = kicad::parse_board(&text).unwrap();
    Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap())
}

/// The pad of part `part` numbered `number`.
fn pad(board: &Board, part: &str, number: &str) -> ItemId {
    let found = board.items().find(|(_, item)| matches!(&item.kind, board::Kind::Pad { footprint, number: n, .. } if board.footprints[*footprint].reference == part && n == number));
    found.unwrap_or_else(|| panic!("no pad {part}-{number}")).0
}

/// The eight outer balls laid to their pads, the middle one left with no way: the middle ball
/// can hold no hole, so a neighbour whose strand its way goes across is given one in its ball,
/// and the middle ball is then laid.
#[test]
fn a_ball_that_can_hold_no_hole_has_a_neighbour_drilled_for_it() {
    let board = board();
    let want = |n: usize| {
        let (from, to) = (pad(&board, "U1", &n.to_string()), pad(&board, "P1", &n.to_string()));
        plan::Want { net: board.item(from).unwrap().net, from, to, apart: 2.0, into: Vec::new(), avoid: Vec::new(), stub: false, narrow: None }
    };
    let mut plan = plan::start(&board);
    plan::add(&board, &mut plan, (1..=9).filter(|&n| n != 5).map(want).collect());
    assert!(plan.left.is_empty(), "the outer balls each have a way: {:?}", plan.left.iter().map(|l| &l.why).collect::<Vec<_>>());
    // The middle ball, on its own layer, east between ball 6's strand and its neighbours'.
    let middle = want(5);
    let (from, to, net) = (middle.from, middle.to, middle.net);
    plan.wants.push(middle);
    let c = plan.wants.len() - 1;
    plan.left.push(plan::Left { connection: c, net, from, to, why: String::new() });
    let standing = plan.sheets[0].space.vias();
    assert!(plan::holes(&board, &plan::wanting_holes(&board, &plan), &standing).is_empty(), "no hole stands in the middle ball, nor in its far pad");

    assert!(plan::hole(&board, &mut plan), "a neighbour is given a hole");
    let holes = &plan.sheets[0].space.spots.holes;
    let neighbours: Vec<ItemId> = (1..=9).filter(|&n| n != 5).map(|n| pad(&board, "U1", &n.to_string())).collect();
    assert!(holes.iter().any(|h| neighbours.contains(&h.0)), "holes: {holes:?}");
    assert!(plan.left.iter().all(|l| l.connection != c), "the middle ball is laid: {:?}", plan.left.iter().map(|l| &l.why).collect::<Vec<_>>());
}
