//! What a strand keeps from a corner when another strand lies between the two. A track that
//! ends in a via lies between that via and the track beside it in the gaps round the via, and
//! is narrower than the via: the track beside it keeps its distance from the via's copper and
//! hole all the same. Round pendant e, 2026-12-08: a strand planned 0.24 mm from the middle of
//! another net's via, past that net's own strand, where no track may come nearer than 0.325;
//! the drawing found no path for it, and none was there to find.

use std::sync::Arc;

use board::Board;
use plan::{End, Sheet, Space};

/// A pad of net A, and nets B and C with nothing of their own: 0.1 mm tracks and clearance,
/// vias 0.3 mm across with a 0.15 mm hole, 0.2 mm kept from a hole.
fn board() -> Board {
    let text = "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (36 \"B.Paste\" user) (37 \"F.Paste\" user) (38 \"B.Mask\" user) (39 \"F.Mask\" user) (44 \"Edge.Cuts\" user))
         (setup (pad_to_mask_clearance 0))
         (net 0 \"\") (net 1 \"A\") (net 2 \"B\") (net 3 \"C\")
         (gr_rect (start 0 0) (end 3 3) (layer \"Edge.Cuts\") (width 0.05))
         (footprint \"P\" (layer \"F.Cu\") (at 0 0) (property \"Reference\" \"P\") (pad \"1\" smd rect (at 1 1) (size 0.5 0.5) (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") (net 1 \"A\"))))";
    let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.1,"min_copper_edge_clearance":0.2,"min_track_width":0.1,"min_hole_clearance":0.2,"min_hole_to_hole":0.254,"min_via_annular_width":0.05,"min_via_diameter":0.2,"min_through_hole_diameter":0.15}}},
        "net_settings":{"classes":[{"name":"Default","clearance":0.1,"track_width":0.1,"via_diameter":0.3,"via_drill":0.15}]}}"#;
    let (pcb, copper) = kicad::parse_board(text).unwrap();
    Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap())
}

/// A via of net B `apart` mm from the pad's corner, on the diagonal, and a strand of B and one of
/// C across the gap between the two, B's next the via: the sheet, the gap, its corner on the
/// via and its corner on the pad, and C's strand.
fn beside(board: &Board, apart: f64) -> (Sheet, usize, usize, usize, usize) {
    let spots = Arc::new(plan::via_spots(board, false));
    let corner = [1.25, 0.75];
    let d = apart * std::f64::consts::FRAC_1_SQRT_2;
    let space = Space::new(board, 0, &[([corner[0] + d, corner[1] - d], 2)], &spots);
    let via = space.sites[0].obstacle;
    let is_corner = |v: usize| (space.verts[v][0] - corner[0]).hypot(space.verts[v][1] - corner[1]) < 1e-6;
    let of_via = |v: usize| space.vert_of[v] == Some(via);
    let e = (0..space.edges.len()).find(|&e| {
        let [a, b] = space.edges[e].v;
        (is_corner(a) && of_via(b)) || (is_corner(b) && of_via(a))
    });
    let e = e.expect("a gap between the pad's corner and the via");
    let [a, b] = space.edges[e].v;
    let via_first = of_via(a);
    let (at_via, at_pad) = if via_first { (a, b) } else { (b, a) };
    let w = plan::width(board, 3);
    let pad = End::Item(board.items().next().unwrap().0);
    let mut sheet = Sheet::new(space);
    // The strands in the gap's order, from its first corner.
    for (slot, net) in if via_first { [2, 3] } else { [3, 2] }.into_iter().enumerate() {
        sheet.lay(net, slot, w, pad, pad, &[(e, slot)]);
    }
    (sheet, e, at_via, at_pad, if via_first { 1 } else { 0 })
}

/// With the via 0.45 mm from the corner: counted from B's strand, C's would be 0.2 mm from the
/// via's middle at its near edge, and the two would fit. But a track of C keeps 0.275 from that
/// middle (0.2 from a hole 0.075 in radius), so the gap needs 0.475 and has 0.45.
#[test]
fn a_strand_past_a_via_s_own_strand_keeps_its_own_distance_from_the_via() {
    let board = board();
    let (sheet, e, at_via, at_pad, _) = beside(&board, 0.45);
    let w = plan::width(&board, 3);
    let keep = sheet.space.keep(&board, at_via, 3);
    assert!((keep - 0.276).abs() < 1e-6, "{keep}");
    let own = keep + w + sheet.space.keep(&board, at_pad, 3);
    assert!(sheet.need(&board, e, None) >= own - 1e-9, "the gap is taken to need {:.3} mm, and C's strand alone needs {own:.3}", sheet.need(&board, e, None));
    assert!(!sheet.fits(&board, e, None), "the two are taken to fit in {:.3} mm", sheet.space.width(e));
}

/// With the via 0.6 mm from the corner the two fit, and where C's strand may lie it is no
/// nearer the via than a track of C may be.
#[test]
fn where_such_a_strand_may_lie_is_clear_of_the_via() {
    let board = board();
    let (sheet, e, at_via, _, c) = beside(&board, 0.6);
    assert!(sheet.fits(&board, e, None));
    let (lo, hi) = sheet.room(&board, c, 0).unwrap();
    let len = sheet.space.edges[e].len;
    let from_via = if sheet.space.edges[e].v[0] == at_via { lo * len } else { (1.0 - hi) * len };
    let least = sheet.space.keep(&board, at_via, 3) + plan::width(&board, 3) / 2.0;
    assert!(from_via >= least - 1e-9, "its middle may lie {from_via:.3} mm from the via, and a track's may not within {least:.3}");
}

/// With no strand of the via's net between, nothing is changed: one strand of C in the gap
/// needs what it always did, its width and its distance from each side.
#[test]
fn a_strand_alone_in_a_gap_needs_what_it_did() {
    let board = board();
    let spots = Arc::new(plan::via_spots(&board, false));
    let corner = [1.25, 0.75];
    let d = 0.6 * std::f64::consts::FRAC_1_SQRT_2;
    let space = Space::new(&board, 0, &[([corner[0] + d, corner[1] - d], 2)], &spots);
    let via = space.sites[0].obstacle;
    let is_corner = |v: usize| (space.verts[v][0] - corner[0]).hypot(space.verts[v][1] - corner[1]) < 1e-6;
    let of_via = |v: usize| space.vert_of[v] == Some(via);
    let e = (0..space.edges.len()).find(|&e| {
        let [a, b] = space.edges[e].v;
        (is_corner(a) && of_via(b)) || (is_corner(b) && of_via(a))
    });
    let e = e.expect("a gap between the pad's corner and the via");
    let [a, b] = space.edges[e].v;
    let w = plan::width(&board, 3);
    let alone = space.keep(&board, a, 3) + space.keep(&board, b, 3) + w;
    let pad = End::Item(board.items().next().unwrap().0);
    let mut sheet = Sheet::new(space);
    sheet.lay(3, 0, w, pad, pad, &[(e, 0)]);
    assert_eq!(sheet.need(&board, e, None).to_bits(), alone.to_bits());
    assert!(sheet.fits(&board, e, None));
}
