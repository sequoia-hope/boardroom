//! Pads inside a grid: a ball of a chip that is not on the rim of its balls leaves on its own
//! layer between the balls round it, and those have other ways. Round pendant e, 2026-12-08:
//! its LED drivers are grids of six by six balls 0.2 mm across at 0.5 mm, with LEDs on the
//! other side of the board. One track passes between two balls and none between a ball with
//! a via in it and the next (a track keeps 0.2 mm from a hole). A ball over an LED's pad of
//! another net can hold no via; the plan gave the balls round such balls their holes, laid the
//! short connections first, and left three balls of the first driver with no way.

use board::{Board, ItemId};

/// A chip of four by four balls 0.2 mm across at 0.5 mm on the front, rows A to D from the
/// top and columns 1 to 4, each of its own net; on the back, a pad of another net under ball
/// B2, one just outside the chip's top row and one well clear of it; a part with twelve
/// pads in two rows too close for a track, round a pad of its own; and a part with twelve
/// pads in two rows a track passes between, 2 mm apart, round a pad of its own.
/// Tracks 0.09 mm, 0.09 mm apart, vias 0.25 mm across with a 0.15 mm hole, 0.2 mm kept from a
/// hole; six copper layers, so the board's vias are filled.
fn board() -> Board {
    let mut nets = String::new();
    let mut balls = String::new();
    for (r, row) in ["A", "B", "C", "D"].iter().enumerate() {
        for c in 0..4 {
            let n = 1 + r * 4 + c;
            nets += &format!("(net {n} \"{row}{}\") ", c + 1);
            balls += &format!("(pad \"{row}{}\" smd circle (at {} {}) (size 0.2 0.2) (layers \"F.Cu\" \"F.Mask\") (net {n} \"{row}{}\")) ", c + 1, 3.0 + 0.5 * c as f64, 3.0 + 0.5 * r as f64, c + 1);
        }
    }
    let mut pins = String::new();
    for k in 0..6 {
        for (row, y) in [8.0, 9.6].iter().enumerate() {
            pins += &format!("(pad \"{}\" smd rect (at {} {y}) (size 0.2 0.6) (layers \"F.Cu\" \"F.Mask\") (net {} \"Q{}\")) ", 1 + k + 6 * row, 3.0 + 0.4 * k as f64, 18 + k + 6 * row, 1 + k + 6 * row);
        }
    }
    for k in 0..12 {
        nets += &format!("(net {} \"Q{}\") ", 18 + k, 1 + k);
    }
    let mut wide = String::new();
    for k in 0..6 {
        for (row, y) in [8.0, 10.0].iter().enumerate() {
            let n = 1 + k + 6 * row;
            wide += &format!("(pad \"{n}\" smd rect (at {} {y}) (size 0.2 0.6) (layers \"F.Cu\" \"F.Mask\") (net {} \"W{n}\")) ", 7.0 + 0.5 * k as f64, 39 + n);
            nets += &format!("(net {} \"W{n}\") ", 39 + n);
        }
    }
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (1 \"In1.Cu\" signal) (2 \"In2.Cu\" signal) (3 \"In3.Cu\" signal) (4 \"In4.Cu\" signal) (31 \"B.Cu\" signal) (38 \"B.Mask\" user) (39 \"F.Mask\" user) (44 \"Edge.Cuts\" user))
         (setup (pad_to_mask_clearance 0))
         (net 0 \"\") {nets} (net 17 \"UNDER\") (net 30 \"QP\") (net 31 \"NEAR\") (net 32 \"FAR\") (net 33 \"WP\")
         (gr_rect (start 0 0) (end 12 12) (layer \"Edge.Cuts\") (width 0.05))
         (footprint \"U\" (layer \"F.Cu\") (at 0 0) (property \"Reference\" \"U1\") {balls})
         (footprint \"L\" (layer \"B.Cu\") (at 0 0) (property \"Reference\" \"D1\") (pad \"1\" smd rect (at 3.5 3.5) (size 0.3 0.3) (layers \"B.Cu\" \"B.Mask\") (net 17 \"UNDER\"))
            (pad \"2\" smd rect (at 3.25 2.55) (size 0.3 0.3) (layers \"B.Cu\" \"B.Mask\") (net 31 \"NEAR\")) (pad \"3\" smd rect (at 3.25 1.8) (size 0.3 0.3) (layers \"B.Cu\" \"B.Mask\") (net 32 \"FAR\")))
         (footprint \"Q\" (layer \"F.Cu\") (at 0 0) (property \"Reference\" \"U2\") {pins} (pad \"13\" smd rect (at 4 8.8) (size 1.6 0.6) (layers \"F.Cu\" \"F.Mask\") (net 30 \"QP\")))
         (footprint \"W\" (layer \"F.Cu\") (at 0 0) (property \"Reference\" \"U3\") {wide} (pad \"13\" smd rect (at 8.25 9) (size 1.6 0.6) (layers \"F.Cu\" \"F.Mask\") (net 33 \"WP\"))))"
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

/// The four balls in the middle of the chip are inside its grid, each with gaps a track can
/// leave by; the balls on its rim are not; neither is the pad between the two rows of pins
/// that no track can leave between; and neither is the pad between two rows of pins a track
/// does pass between, which stands four times as far from them as they do from each other: a
/// chip with pins round a pad under it is no grid, its pins have the whole board before them,
/// and a hole in one shuts no other in (the LED drivers of the parallelogram board, which the
/// first form of this took for grids and kept holes from: 5 open over eight orders against 3
/// over ten).
#[test]
fn the_balls_not_on_the_rim_are_inside_the_grid() {
    let board = board();
    let inside = plan::inside(&board);
    let mut pads: Vec<ItemId> = inside.iter().map(|z| z.pad).collect();
    pads.sort();
    let mut middle: Vec<ItemId> = ["B2", "B3", "C2", "C3"].iter().map(|n| pad(&board, "U1", n)).collect();
    middle.sort();
    assert_eq!(pads, middle, "the pads inside a grid");
    for z in &inside {
        assert_eq!(z.ring, 1);
        assert_eq!(z.gaps.len(), 8, "a track leaves a ball between each two of the eight round it that stand side by side");
    }
}

/// A connection of a ball inside the grid is laid before the others, however long it is.
#[test]
fn a_ball_inside_the_grid_is_laid_first() {
    let board = board();
    let want = |from: ItemId, to: ItemId, apart: f64| plan::Want { net: board.item(from).unwrap().net, from, to, apart, into: Vec::new(), avoid: Vec::new(), stub: false, narrow: None };
    let far = pad(&board, "U2", "1");
    let wants = vec![want(pad(&board, "U1", "A1"), far, 1.0), want(pad(&board, "U1", "D4"), far, 2.0), want(pad(&board, "U1", "C3"), far, 9.0)];
    assert_eq!(plan::order(&board, &wants, 0), vec![2, 0, 1]);
}

/// Before the board is planned no hole is given in the field of the grid: not to a ball, and
/// not to a pad on the other side whose via would come through among the balls or just
/// outside them, where the tracks that leave the balls run. A pad clear of the grid is given
/// its hole.
#[test]
fn no_hole_is_given_in_the_field_of_a_grid() {
    let board = board();
    assert!(board.filled_vias);
    let name = |id: ItemId| match &board.item(id).unwrap().kind {
        board::Kind::Pad { footprint, number, .. } => format!("{}-{number}", board.footprints[*footprint].reference),
        _ => unreachable!(),
    };
    let asked: Vec<ItemId> = board.items().filter(|(_, item)| matches!(&item.kind, board::Kind::Pad { footprint, .. } if !["U2", "U3"].contains(&board.footprints[*footprint].reference.as_str()))).map(|(id, _)| id).collect();
    let mut could: Vec<String> = plan::holes(&board, &asked, &[]).iter().map(|h| name(h.0)).collect();
    could.sort();
    assert_eq!(could.len(), 17, "every ball but B2, and the two pads on the back clear of the balls, can hold a hole: {could:?}");
    let mut plan = plan::start(&board);
    plan::holes_before(&board, &mut plan, asked);
    let given: Vec<String> = plan.sheets[0].space.spots.holes.iter().map(|h| name(h.0)).collect();
    assert_eq!(given, ["D1-3"]);
}

/// A ball passed over before the board is planned is not marked as tried: if its connection
/// then finds no way it is one of the pads a hole is wanted for. (As first written the rule
/// marked every pad it was asked about, so the hole its own words promised a ball with no
/// way never came: round pendant e, 2026-12-09.)
#[test]
fn a_ball_given_no_hole_ahead_is_still_wanted_one_when_it_has_no_way() {
    let board = board();
    let (ball, clear) = (pad(&board, "U1", "C3"), pad(&board, "D1", "3"));
    let mut plan = plan::start(&board);
    assert_eq!(plan::holes_before(&board, &mut plan, vec![ball, clear]), 1);
    plan.left.push(plan::Left { connection: 0, net: board.item(ball).unwrap().net, from: ball, to: clear, why: String::new() });
    assert_eq!(plan::wanting_holes(&board, &plan), vec![ball]);
}

/// Two balls with no way, one that can hold a hole and one that cannot for the pad under it
/// on the other side: the first is given its hole, and the second is not marked as tried
/// along with it, so it is asked about again the next time it has no way.
#[test]
fn a_pad_no_place_was_found_for_is_asked_about_again() {
    let board = board();
    let (holds, cannot, far) = (pad(&board, "U1", "C3"), pad(&board, "U1", "B2"), pad(&board, "U2", "1"));
    let want = |from: ItemId| plan::Want { net: board.item(from).unwrap().net, from, to: far, apart: 5.0, into: Vec::new(), avoid: Vec::new(), stub: false, narrow: None };
    let mut plan = plan::start(&board);
    plan.wants = vec![want(holds), want(cannot)];
    for (c, from) in [holds, cannot].into_iter().enumerate() {
        plan.left.push(plan::Left { connection: c, net: board.item(from).unwrap().net, from, to: far, why: String::new() });
    }
    assert!(plan::hole(&board, &mut plan));
    assert!(plan.sheets[0].space.spots.holes.iter().any(|h| h.0 == holds));
    let spots = &plan.sheets[0].space.spots;
    assert!(spots.wanted.contains(&holds));
    assert!(!spots.wanted.contains(&cannot) && !plan.refused.contains(&cannot), "marked as tried: {:?} {:?}", spots.wanted, plan.refused);
}
