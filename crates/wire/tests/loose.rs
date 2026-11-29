//! Copper taken out for joining nothing ([`wire::loose`]) is only ever copper KiCad would not
//! count as joined.

use board::Board;

/// A 24 by 20 mm board of one layer with net A's pads at (3, 10) and (21, 10).
fn board() -> Board {
    let pad = |x: f64| format!("(footprint \"P\" (layer \"F.Cu\") (at {x} 10) (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net 1 \"A\")))");
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (44 \"Edge.Cuts\" user))
         (net 0 \"\") (net 1 \"A\")
         (gr_rect (start 0 0) (end 24 20) (layer \"Edge.Cuts\") (width 0.1))
         {} {})",
        pad(3.0),
        pad(21.0)
    );
    let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.2,"min_copper_edge_clearance":0.3,"min_track_width":0.25}}},
        "net_settings":{"classes":[{"name":"Default","clearance":0.2,"track_width":1.0,"via_diameter":0.8,"via_drill":0.4}]}}"#;
    let (pcb, copper) = kicad::parse_board(&text).unwrap();
    Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap())
}

fn wire(pts: Vec<[f64; 2]>) -> wire::Wire {
    wire::Wire { layer: 0, strand: 0, net: 1, width: 1.0, pts, as_planned: false }
}

#[test]
fn two_wide_wires_that_overlap_are_joined_though_neither_end_lies_in_the_other() {
    // The second wire ends 0.9 mm from the first's middle line: outside its 0.5 mm half width,
    // but the two 1 mm tracks overlap, and KiCad joins them (KiwiSDR's antenna board lost a
    // connection when this was taken for a free end).
    let board = board();
    let plan = plan::start(&board);
    let drawing = wire::Drawing { wires: vec![wire(vec![[3.0, 10.0], [12.0, 10.0]]), wire(vec![[21.0, 10.0], [10.0, 10.9]])], ..Default::default() };
    let (_, kept) = wire::loose::loose(&board, &plan, &drawing);
    assert_eq!(kept.wires.len(), 2);
}

#[test]
fn a_wire_with_an_end_on_nothing_is_taken_out() {
    let board = board();
    let plan = plan::start(&board);
    let drawing = wire::Drawing { wires: vec![wire(vec![[3.0, 10.0], [12.0, 10.0]]), wire(vec![[21.0, 10.0], [14.0, 10.0]])], ..Default::default() };
    let (_, kept) = wire::loose::loose(&board, &plan, &drawing);
    assert!(kept.wires.is_empty(), "{:?}", kept.wires.iter().map(|w| &w.pts).collect::<Vec<_>>());
}

/// A third pad of net A at (12, 4), and a wire from it that ends on the middle of the first
/// wire, which runs on from there to an end on nothing. The first wire is cut back to where
/// the other meets it, not taken out whole: it is what joins the two pads. (Minisumo of the
/// gate tier, 2026-11-21: a chip pad's short way to its via was taken out whole once the via
/// had gone, with the two wires that met it left ending in the air.)
#[test]
fn a_wire_with_an_end_on_nothing_is_cut_back_to_where_another_joins_it() {
    let pad = |x: f64, y: f64| format!("(footprint \"P\" (layer \"F.Cu\") (at {x} {y}) (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net 1 \"A\")))");
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (44 \"Edge.Cuts\" user))
         (net 0 \"\") (net 1 \"A\")
         (gr_rect (start 0 0) (end 24 20) (layer \"Edge.Cuts\") (width 0.1))
         {} {})",
        pad(3.0, 10.0),
        pad(12.0, 4.0)
    );
    let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.2,"min_copper_edge_clearance":0.3,"min_track_width":0.25}}},
        "net_settings":{"classes":[{"name":"Default","clearance":0.2,"track_width":1.0,"via_diameter":0.8,"via_drill":0.4}]}}"#;
    let (pcb, copper) = kicad::parse_board(&text).unwrap();
    let board = Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap());
    let plan = plan::start(&board);
    let drawing = wire::Drawing { wires: vec![wire(vec![[3.0, 10.0], [15.0, 10.0], [18.0, 13.0]]), wire(vec![[12.0, 4.0], [12.0, 10.0]])], ..Default::default() };
    assert_eq!(wire::open(&board, &plan, &drawing), 0);
    let (plan, kept) = wire::loose::loose(&board, &plan, &drawing);
    assert_eq!(wire::open(&board, &plan, &kept), 0, "the two pads are still joined");
    assert_eq!(kept.wires.len(), 2);
    assert_eq!(kept.wires[0].pts, vec![[3.0, 10.0], [12.0, 10.0]], "cut back to where the other wire meets it");
    assert_eq!(kept.wires[1].pts, vec![[12.0, 4.0], [12.0, 10.0]]);
}

/// A pad on the front with a wire to a via, and on the back a wire from the via whose first
/// corner is still inside the via's copper and whose far end is on nothing. The via's own
/// copper is not something the back wire meets along its way: the wire goes whole, the via
/// with it, and then the front wire that led to it. (Five boards of the gate tier,
/// 2026-11-21, kept a via with a stump inside its ring and the track to it, joining nothing.)
#[test]
fn a_wire_from_a_via_to_nothing_leaves_no_stump_inside_the_via() {
    let text = "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user))
         (net 0 \"\") (net 1 \"A\")
         (gr_rect (start 0 0) (end 24 20) (layer \"Edge.Cuts\") (width 0.1))
         (footprint \"P\" (layer \"F.Cu\") (at 3 10) (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net 1 \"A\"))))";
    let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.2,"min_copper_edge_clearance":0.3,"min_track_width":0.25}}},
        "net_settings":{"classes":[{"name":"Default","clearance":0.2,"track_width":0.3,"via_diameter":0.8,"via_drill":0.4}]}}"#;
    let (pcb, copper) = kicad::parse_board(text).unwrap();
    let board = Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap());
    let mut plan = plan::start(&board);
    plan.vias = vec![plan::Via { net: 1, site: 0, at: [12.0, 10.0] }];
    let thin = |layer: usize, pts: Vec<[f64; 2]>| wire::Wire { layer, strand: 0, net: 1, width: 0.3, pts, as_planned: false };
    let drawing = wire::Drawing { wires: vec![thin(0, vec![[3.0, 10.0], [12.0, 10.0]]), thin(1, vec![[12.0, 10.0], [12.2, 10.0], [18.0, 15.8]])], ..Default::default() };
    let (plan, kept) = wire::loose::loose(&board, &plan, &drawing);
    assert!(kept.wires.is_empty(), "{:?}", kept.wires.iter().map(|w| &w.pts).collect::<Vec<_>>());
    assert!(plan.vias.is_empty(), "{:?}", plan.vias);
}

/// Two thin wires leave one pad side by side, 0.09 mm apart at their first corners, so that
/// their copper overlaps there though neither's corner lies inside the other. One goes on to
/// the second pad; the other runs 0.8 mm down beside it to an end on nothing. That graze
/// near the pad is no join at the wire's far end, which would keep the whole of it, and
/// nothing the stub is needed for either: the other wire is joined to the pad both start
/// from. The stub goes. (Pendant p1-66
/// in its third shaken order, 2026-11-28: SW1_5's stub from D38-2, a `track_dangling` to
/// KiCad on the new router's own board.)
#[test]
fn a_stub_that_only_grazes_a_wire_leaving_the_same_pad_goes() {
    let board = board();
    let plan = plan::start(&board);
    let thin = |pts: Vec<[f64; 2]>| wire::Wire { layer: 0, strand: 0, net: 1, width: 0.1, pts, as_planned: false };
    let through = thin(vec![[3.0, 10.0], [3.0, 10.109], [3.7805, 10.8895], [20.1105, 10.8895], [21.0, 10.0]]);
    let stub = thin(vec![[3.0, 10.0], [2.9145, 10.0855], [2.9145, 10.8897]]);
    let drawing = wire::Drawing { wires: vec![through.clone(), stub], ..Default::default() };
    assert_eq!(wire::loose::ends(&board, &plan, &drawing).0.len(), 1, "the stub's far end is on nothing");
    let (plan, kept) = wire::loose::loose(&board, &plan, &drawing);
    assert_eq!(wire::open(&board, &plan, &kept), 0, "the two pads are still joined");
    assert_eq!(kept.wires.iter().map(|w| w.pts.clone()).collect::<Vec<_>>(), vec![through.pts.clone()]);
    assert!(wire::loose::ends(&board, &plan, &kept).0.is_empty());
}

/// A stub that branches from the middle of one piece of a wire, 0.08 mm before that wire's
/// corner, and runs to an end on nothing: its round start grazes the piece after the corner
/// too, which is no join to keep any of it for. (Pendant p1-66 in its fourth shaken order,
/// 2026-11-28: the hop pass took CS1_7's via out and left the track that had led to it.)
#[test]
fn a_stub_from_the_middle_of_a_wire_that_grazes_its_next_piece_goes_whole() {
    let board = board();
    let plan = plan::start(&board);
    let thin = |pts: Vec<[f64; 2]>| wire::Wire { layer: 0, strand: 0, net: 1, width: 0.1, pts, as_planned: false };
    // From the first pad up and left to a corner at (2, 9), straight up, and on to the second.
    let through = thin(vec![[3.0, 10.0], [2.0, 9.0], [2.0, 3.0], [14.0, 3.0], [21.0, 10.0]]);
    // Off the diagonal 0.083 mm before that corner, level and to the left past the corner
    // (0.059 mm under the end of the piece that goes up), to nothing.
    let stub = thin(vec![[2.059, 9.059], [0.8, 9.059]]);
    let drawing = wire::Drawing { wires: vec![through.clone(), stub], ..Default::default() };
    assert_eq!(wire::open(&board, &plan, &drawing), 0);
    assert_eq!(wire::loose::ends(&board, &plan, &drawing).0.len(), 1);
    let (plan, kept) = wire::loose::loose(&board, &plan, &drawing);
    assert_eq!(kept.wires.iter().map(|w| w.pts.clone()).collect::<Vec<_>>(), vec![through.pts.clone()]);
    assert_eq!(wire::open(&board, &plan, &kept), 0);
}

/// A board of two layers with GND poured on the back over its left half (x to 15 mm), a GND
/// pin in the pour at (5, 12) and one clear of it at (25, 12).
fn half_poured() -> Board {
    let pin = |x: f64| format!("(footprint \"P\" (layer \"F.Cu\") (at {x} 12) (pad \"1\" thru_hole circle (at 0 0) (size 1.6 1.6) (drill 0.8) (layers \"*.Cu\" \"*.Mask\") (net 1 \"GND\")))");
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user))
         (net 0 \"\") (net 1 \"GND\")
         (gr_rect (start 0 0) (end 30 20) (layer \"Edge.Cuts\") (width 0.1))
         {} {}
         (zone (net 1) (net_name \"GND\") (layer \"B.Cu\") (hatch edge 0.5) (connect_pads yes (clearance 0.2)) (min_thickness 0.25)
           (fill yes (thermal_gap 0.5) (thermal_bridge_width 0.5))
           (polygon (pts (xy 0.5 0.5) (xy 15 0.5) (xy 15 19.5) (xy 0.5 19.5)))))",
        pin(5.0),
        pin(25.0)
    );
    let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.2,"min_copper_edge_clearance":0.3}}}}"#;
    let (pcb, copper) = kicad::parse_board(&text).unwrap();
    Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap())
}

/// A wire with one end in its net's pour and the other on nothing still ends on nothing: it
/// goes. (p2-132-usb6 in its third shaken order, 2026-11-28: a +1V1 wire from the edge of a
/// capacitor's pad, where the pour lies over the pad, to where a via had stood, kept because
/// the piece was joined to the pour.)
#[test]
fn a_wire_with_one_end_in_its_pour_and_the_other_on_nothing_is_taken_out() {
    let board = half_poured();
    let plan = plan::start(&board);
    let back = |pts: Vec<[f64; 2]>| wire::Wire { layer: 1, strand: 0, net: 1, width: 0.25, pts, as_planned: false };
    let drawing = wire::Drawing { wires: vec![back(vec![[10.0, 12.0], [18.0, 12.0]])], ..Default::default() };
    let (_, kept) = wire::loose::loose(&board, &plan, &drawing);
    assert!(kept.wires.is_empty(), "{:?}", kept.wires.iter().map(|w| &w.pts).collect::<Vec<_>>());
}

/// A wire from the pin clear of the pour, in to a corner inside the pour and out again to an
/// end on nothing, is cut back to that corner: there it is joined to the pour, as a piece of
/// track is by its end, and it is what joins the pin.
#[test]
fn a_wire_through_its_pour_to_nothing_is_cut_back_to_its_last_corner_in_the_pour() {
    let board = half_poured();
    let plan = plan::start(&board);
    let back = |pts: Vec<[f64; 2]>| wire::Wire { layer: 1, strand: 0, net: 1, width: 0.25, pts, as_planned: false };
    let drawing = wire::Drawing { wires: vec![back(vec![[25.0, 12.0], [10.0, 12.0], [20.0, 2.0]])], ..Default::default() };
    assert_eq!(wire::open(&board, &plan, &drawing), 0);
    let (plan, kept) = wire::loose::loose(&board, &plan, &drawing);
    assert_eq!(kept.wires.iter().map(|w| w.pts.clone()).collect::<Vec<_>>(), vec![vec![[25.0, 12.0], [10.0, 12.0]]]);
    assert_eq!(wire::open(&board, &plan, &kept), 0, "the pin is still joined to the pour");
}

/// Copper already on a board, not wires of ours, that ends on nothing ([`wire::loose::trim`]):
/// a stub with a via that joins one layer goes, via and track; a track another ends on is cut
/// back to there; locked copper and copper that joins something at both ends stay. (easy2350
/// closed by the old router, 2026-11-28: GPIO19 laid another way and 4.6 mm of the new
/// router's track for it left running to nothing.)
#[test]
fn copper_on_the_board_that_ends_on_nothing_is_trimmed() {
    let pad = |x: f64, y: f64| format!("(footprint \"P\" (layer \"F.Cu\") (at {x} {y}) (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net 1 \"A\")))");
    let seg = |a: [f64; 2], b: [f64; 2], more: &str| format!("(segment (start {} {}) (end {} {}) (width 0.25) (layer \"F.Cu\") {more} (net 1))", a[0], a[1], b[0], b[1]);
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user))
         (net 0 \"\") (net 1 \"A\")
         (gr_rect (start 0 0) (end 24 20) (layer \"Edge.Cuts\") (width 0.1))
         {} {} {}
         {} {}
         {} (via (at 12 14) (size 0.8) (drill 0.4) (layers \"F.Cu\" \"B.Cu\") (net 1))
         {} {}
         {})",
        pad(3.0, 10.0),
        pad(21.0, 10.0),
        pad(4.0, 13.0),
        // Pad to pad, in two pieces.
        seg([3.0, 10.0], [12.0, 10.0], ""),
        seg([12.0, 10.0], [21.0, 10.0], ""),
        // From where they meet to a via that joins nothing on the back.
        seg([12.0, 10.0], [12.0, 14.0], ""),
        // The third pad's track ends on the middle of one that runs on past it to nothing.
        seg([4.0, 13.0], [8.0, 13.0], ""),
        seg([8.0, 10.0], [8.0, 16.0], ""),
        // The board's own: locked.
        seg([6.0, 10.0], [6.0, 5.0], "(locked yes)"),
    );
    let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.2,"min_copper_edge_clearance":0.3,"min_track_width":0.25}}},
        "net_settings":{"classes":[{"name":"Default","clearance":0.2,"track_width":0.25,"via_diameter":0.8,"via_drill":0.4}]}}"#;
    let (pcb, copper) = kicad::parse_board(&text).unwrap();
    let board = Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap());
    assert_eq!(board::connectivity_without_pours(&board).airlines.len(), 0);
    let trimmed = wire::loose::trim(&board, &|_| true);
    let mm = |p: board::Point| [p.x as f64 / 1e6, p.y as f64 / 1e6];
    let ends = |b: &Board, id: board::ItemId| match b.item(id).map(|i| (&i.kind, &i.shape)) {
        Some((board::Kind::Track, board::Shape::Capsule { a, b, .. })) => Some([mm(*a), mm(*b)]),
        _ => None,
    };
    let mut gone: Vec<Option<[[f64; 2]; 2]>> = trimmed.gone.iter().map(|&id| ends(&board, id)).collect();
    gone.sort_by(|x, y| x.partial_cmp(y).unwrap());
    assert_eq!(gone, vec![None, Some([[8.0, 10.0], [8.0, 16.0]]), Some([[12.0, 10.0], [12.0, 14.0]])], "the via, the long track and the stub to the via");
    assert_eq!(trimmed.cut.iter().map(|&id| ends(&trimmed.board, id)).collect::<Vec<_>>(), vec![Some([[8.0, 10.0], [8.0, 13.0]])], "cut back to where the third pad's track meets it");
    assert_eq!(board::connectivity_without_pours(&trimmed.board).airlines.len(), 0, "the three pads are still joined");
    let tracks = trimmed.board.items().filter(|(_, i)| matches!(i.kind, board::Kind::Track)).count();
    assert_eq!(tracks, 5, "two pad to pad, the third pad's, what is left of the one it meets, and the locked one");
    assert!(!trimmed.board.items().any(|(_, i)| matches!(i.kind, board::Kind::Via)));
}

/// A track whose both ends lie in one other track, and that joins nothing else, goes with what
/// led to it. (rgb-earring closed by the old router, order 4, 2026-11-28: a via of +3V3 that
/// joined one layer was taken off, and the 9 um of track from the end of the track before it
/// to the via's middle stayed, its far end inside that track's round end: KiCad calls it
/// dangling, and the 0.84 mm before it once it is gone.)
#[test]
fn a_hairs_breadth_of_track_inside_the_end_of_the_one_before_it_goes_with_it() {
    let pad = |x: f64, y: f64| format!("(footprint \"P\" (layer \"F.Cu\") (at {x} {y}) (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net 1 \"A\")))");
    let seg = |a: [f64; 2], b: [f64; 2]| format!("(segment (start {} {}) (end {} {}) (width 0.25) (layer \"F.Cu\") (net 1))", a[0], a[1], b[0], b[1]);
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user))
         (net 0 \"\") (net 1 \"A\")
         (gr_rect (start 0 0) (end 24 20) (layer \"Edge.Cuts\") (width 0.1))
         {} {} {} {} {}
         (via (at 12.006673 14.006673) (size 0.8) (drill 0.4) (layers \"F.Cu\" \"B.Cu\") (net 1)))",
        pad(3.0, 10.0),
        pad(21.0, 10.0),
        seg([3.0, 10.0], [21.0, 10.0]),
        seg([12.0, 10.0], [12.0, 14.0]),
        seg([12.0, 14.0], [12.006673, 14.006673]),
    );
    let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.2,"min_copper_edge_clearance":0.3,"min_track_width":0.25}}},
        "net_settings":{"classes":[{"name":"Default","clearance":0.2,"track_width":0.25,"via_diameter":0.8,"via_drill":0.4}]}}"#;
    let (pcb, copper) = kicad::parse_board(&text).unwrap();
    let board = Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap());
    let trimmed = wire::loose::trim(&board, &|_| true);
    assert_eq!(trimmed.gone.len(), 3, "the via, the hair's breadth and the track to it");
    assert!(trimmed.cut.is_empty());
    let left: Vec<_> = trimmed.board.items().filter(|(_, i)| matches!(i.kind, board::Kind::Track | board::Kind::Via)).collect();
    assert_eq!(left.len(), 1, "the track from pad to pad stays");
    assert_eq!(board::connectivity_without_pours(&trimmed.board).airlines.len(), 0);
}

/// A wire that ends 0.094 mm past the middle of the wire it joins, inside that wire's width,
/// loses the hair past the middle. KiCad counts a track that holds both ends of another for
/// one of them only, the end nearer one of its own ends, and here that is the end the piece
/// before the hair is counted for too: nothing is counted for the hair's far end, and KiCad
/// calls it dangling. The piece before it is joined to the long wire without it. (earring-v2a's
/// VLED_F at (165.35, 64.98) in every order, 2026-11-28: 94 um of 0.3 mm track. The same hair
/// leaning toward the long wire's nearer end KiCad counts for both ends, and it is left.) A
/// hair alone on the middle of a wire, joined to that wire and nothing else, goes whole. A
/// wire's last piece to its pad's middle stays, short as it is and inside the pad from end to
/// end.
#[test]
fn the_hair_of_a_wire_past_the_middle_of_the_wire_it_joins_goes() {
    let pad = |x: f64, y: f64| format!("(footprint \"P\" (layer \"F.Cu\") (at {x} {y}) (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net 1 \"A\")))");
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (44 \"Edge.Cuts\" user))
         (net 0 \"\") (net 1 \"A\")
         (gr_rect (start 0 0) (end 24 20) (layer \"Edge.Cuts\") (width 0.1))
         {} {} {})",
        pad(3.0, 10.0),
        pad(21.0, 10.0),
        pad(12.0, 14.0)
    );
    let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.2,"min_copper_edge_clearance":0.3,"min_track_width":0.25}}},
        "net_settings":{"classes":[{"name":"Default","clearance":0.2,"track_width":0.3,"via_diameter":0.8,"via_drill":0.4}]}}"#;
    let (pcb, copper) = kicad::parse_board(&text).unwrap();
    let board = Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap());
    let plan = plan::start(&board);
    let wide = |pts: Vec<[f64; 2]>| wire::Wire { layer: 0, strand: 0, net: 1, width: 0.3, pts, as_planned: false };
    // Pad to pad, with a corner inside the first pad 0.2 mm from its middle.
    let through = wide(vec![[3.0, 10.0], [3.2, 10.0], [4.0, 10.8], [20.2, 10.8], [21.0, 10.0]]);
    // From the third pad up to the middle of the long piece and 0.094 mm on, up and right:
    // away from the long piece's nearer end, 8 mm to the left.
    let joins = wide(vec![[12.0, 14.0], [12.0, 10.8], [12.066542, 10.733458]]);
    // The same hair alone.
    let hair = wide(vec![[16.0, 10.8], [15.933458, 10.733458]]);
    let drawing = wire::Drawing { wires: vec![through.clone(), joins, hair], ..Default::default() };
    assert!(wire::loose::ends(&board, &plan, &drawing).0.is_empty(), "every end touches copper");
    let (plan, kept) = wire::loose::loose(&board, &plan, &drawing);
    assert_eq!(kept.wires.iter().map(|w| w.pts.clone()).collect::<Vec<_>>(), vec![through.pts.clone(), vec![[12.0, 14.0], [12.0, 10.8]]]);
    assert_eq!(wire::open(&board, &plan, &kept), 0, "the three pads are still joined");
}

/// The same on a board's own copper: a third pad's track ends on the middle of the track
/// between the other two and has a hair past it.
#[test]
fn a_hair_past_the_middle_of_the_track_it_joins_is_trimmed_from_the_board() {
    let pad = |x: f64, y: f64| format!("(footprint \"P\" (layer \"F.Cu\") (at {x} {y}) (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net 1 \"A\")))");
    let seg = |a: [f64; 2], b: [f64; 2]| format!("(segment (start {} {}) (end {} {}) (width 0.3) (layer \"F.Cu\") (net 1))", a[0], a[1], b[0], b[1]);
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user))
         (net 0 \"\") (net 1 \"A\")
         (gr_rect (start 0 0) (end 24 20) (layer \"Edge.Cuts\") (width 0.1))
         {} {} {} {} {} {} {} {})",
        pad(3.0, 10.0),
        pad(21.0, 10.0),
        pad(12.0, 14.0),
        // Pad to pad in two pieces that meet at (12, 10), the first with a corner in its pad.
        seg([3.0, 10.0], [3.2, 10.0]),
        seg([3.2, 10.0], [12.0, 10.0]),
        seg([12.0, 10.0], [21.0, 10.0]),
        // The third pad's track to where they meet, and its hair.
        seg([12.0, 14.0], [12.0, 10.0]),
        seg([12.0, 10.0], [11.933458, 9.933458]),
    );
    let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.2,"min_copper_edge_clearance":0.3,"min_track_width":0.25}}},
        "net_settings":{"classes":[{"name":"Default","clearance":0.2,"track_width":0.25,"via_diameter":0.8,"via_drill":0.4}]}}"#;
    let (pcb, copper) = kicad::parse_board(&text).unwrap();
    let board = Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap());
    assert_eq!(board::connectivity_without_pours(&board).airlines.len(), 0);
    let trimmed = wire::loose::trim(&board, &|_| true);
    let mm = |p: board::Point| [p.x as f64 / 1e6, p.y as f64 / 1e6];
    let gone: Vec<_> = trimmed.gone.iter().filter_map(|&id| match board.item(id).map(|i| &i.shape) {
        Some(board::Shape::Capsule { a, b, .. }) => Some([mm(*a), mm(*b)]),
        _ => None,
    }).collect();
    assert_eq!(gone, vec![[[12.0, 10.0], [11.933458, 9.933458]]], "the hair, and not the piece in the first pad");
    assert!(trimmed.cut.is_empty());
    assert_eq!(board::connectivity_without_pours(&trimmed.board).airlines.len(), 0);
}

/// A wire from a pad that lies along another wire from the same pad and ends inside it leads
/// nowhere: the other wire holds both its ends, and KiCad counts that wire for the end at the
/// pad, where the pad is counted too, and calls the stub dangling. It goes whole and the wire
/// it lay on stays. (earring-v2a's VLED_F at (154.85, 65.25), order 0, 2026-11-28: 0.61 mm of
/// track inside the 1.25 mm that leaves the same pad: the pad's short way to a via that stood
/// in that track, left when the hop pass took the via and its wire on the back out.)
#[test]
fn a_stub_lying_along_another_wire_from_its_pad_goes() {
    let pad = |x: f64, y: f64| format!("(footprint \"P\" (layer \"F.Cu\") (at {x} {y}) (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net 1 \"A\")))");
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (44 \"Edge.Cuts\" user))
         (net 0 \"\") (net 1 \"A\")
         (gr_rect (start 0 0) (end 24 20) (layer \"Edge.Cuts\") (width 0.1))
         {} {})",
        pad(12.0, 14.0),
        pad(12.0, 6.0)
    );
    let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.2,"min_copper_edge_clearance":0.3,"min_track_width":0.25}}},
        "net_settings":{"classes":[{"name":"Default","clearance":0.2,"track_width":0.3,"via_diameter":0.8,"via_drill":0.4}]}}"#;
    let (pcb, copper) = kicad::parse_board(&text).unwrap();
    let board = Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap());
    let plan = plan::start(&board);
    let wide = |pts: Vec<[f64; 2]>| wire::Wire { layer: 0, strand: 0, net: 1, width: 0.3, pts, as_planned: false };
    let through = wide(vec![[12.0, 14.0], [12.0, 6.0]]);
    // From the pad's middle 1 mm up the wire: half a millimetre past the pad's edge.
    let stub = wide(vec![[12.0, 13.0], [12.0, 14.0]]);
    // The same a hair to the side, its far end still inside the wire's copper.
    let beside = wide(vec![[12.0, 14.0], [12.05, 13.9], [12.05, 13.0]]);
    // Each alone with the wire: the two together hold each other's far ends, and KiCad calls
    // neither dangling.
    for (stub, left) in [(stub, None), (beside, Some(vec![[12.0, 14.0], [12.05, 13.9]]))] {
        let drawing = wire::Drawing { wires: vec![stub, through.clone()], ..Default::default() };
        assert!(wire::loose::ends(&board, &plan, &drawing).0.is_empty(), "every end touches copper");
        let (plan, kept) = wire::loose::loose(&board, &plan, &drawing);
        let want: Vec<Vec<[f64; 2]>> = left.into_iter().chain([through.pts.clone()]).collect();
        assert_eq!(kept.wires.iter().map(|w| w.pts.clone()).collect::<Vec<_>>(), want, "the wire, and of the second stub the piece inside the pad");
        assert_eq!(wire::open(&board, &plan, &kept), 0);
    }
}

/// Two pieces that each hold what the other holds, and a wire joined to the first wire by
/// them alone: KiCad calls both dangling (each is counted, with all else on it, for the end
/// they share), and either may go, the other then holding what it held. Both gone would part
/// the two wires, so one stays, dangling by KiCad's count as it is.
#[test]
fn of_two_pieces_that_hold_each_other_one_stays() {
    let pad = |x: f64, y: f64| format!("(footprint \"P\" (layer \"F.Cu\") (at {x} {y}) (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net 1 \"A\")))");
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (44 \"Edge.Cuts\" user))
         (net 0 \"\") (net 1 \"A\")
         (gr_rect (start 0 0) (end 24 20) (layer \"Edge.Cuts\") (width 0.1))
         {} {})",
        pad(3.0, 10.0),
        pad(21.0, 10.28)
    );
    let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.2,"min_copper_edge_clearance":0.3,"min_track_width":0.2}}},
        "net_settings":{"classes":[{"name":"Default","clearance":0.2,"track_width":0.3,"via_diameter":0.8,"via_drill":0.4}]}}"#;
    let (pcb, copper) = kicad::parse_board(&text).unwrap();
    let board = Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap());
    let plan = plan::start(&board);
    let wire = |width: f64, pts: Vec<[f64; 2]>| wire::Wire { layer: 0, strand: 0, net: 1, width, pts, as_planned: false };
    // From the first pad to (10, 10), 0.2 mm wide.
    let from = wire(0.2, vec![[3.0, 10.0], [10.0, 10.0]]);
    // To the second pad, 0.28 mm above: 0.03 mm clear of the first wire, beside its last 1 mm.
    let to = wire(0.3, vec![[9.0, 10.28], [21.0, 10.28]]);
    // Two pieces from the first wire's end up into the second, a micron apart at the top.
    let one = wire(0.3, vec![[10.0, 10.0], [10.15, 10.2]]);
    let two = wire(0.3, vec![[10.0, 10.0], [10.151, 10.2]]);
    let drawing = wire::Drawing { wires: vec![from.clone(), to, one, two.clone()], ..Default::default() };
    assert_eq!(wire::open(&board, &plan, &drawing), 0);
    let (plan, kept) = wire::loose::loose(&board, &plan, &drawing);
    // (The second wire's first end is on nothing and is cut back to where the pieces join it.)
    let kept_pts: Vec<_> = kept.wires.iter().map(|w| w.pts.clone()).collect();
    assert_eq!(kept_pts.len(), 3, "one of the two pieces is gone: {kept_pts:?}");
    assert!(kept_pts.contains(&from.pts) && kept_pts.contains(&two.pts), "{kept_pts:?}");
    assert_eq!(wire::open(&board, &plan, &kept), 0, "the pads are still joined");
}

/// A track drawn on a hair into the track it joins: its last 50 um lie along the edge of that
/// track, which KiCad counts for the hair's first end (the nearer to one of that track's own
/// ends), where the track before the hair is counted too. The hair goes, and the track
/// before it, which overlaps the track it joins without it, stays whole. (pendant-p1-66's
/// +3V3 at (102.55, 109.2), order 3, closed by the grid search, 2026-11-28: a dangling track,
/// an error by that board's rules.)
#[test]
fn a_track_drawn_on_into_the_track_it_joins_loses_the_hair() {
    let pad = |x: f64, y: f64| format!("(footprint \"P\" (layer \"F.Cu\") (at {x} {y}) (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net 1 \"A\")))");
    let seg = |a: [f64; 2], b: [f64; 2], w: f64| format!("(segment (start {} {}) (end {} {}) (width {w}) (layer \"F.Cu\") (net 1))", a[0], a[1], b[0], b[1]);
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user))
         (net 0 \"\") (net 1 \"A\")
         (gr_rect (start 0 0) (end 24 20) (layer \"Edge.Cuts\") (width 0.1))
         {} {} {} {} {} {})",
        pad(3.0, 10.0),
        pad(21.0, 10.0),
        pad(8.0, 14.0),
        seg([3.0, 10.0], [21.0, 10.0], 0.15),
        // The third pad's track to 0.11 mm short of the long track's middle line, and 50 um
        // on beside it, away from the long track's nearer end.
        seg([8.0, 14.0], [8.0, 10.11], 0.2),
        seg([8.0, 10.11], [8.05, 10.11], 0.2),
    );
    let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.2,"min_copper_edge_clearance":0.3,"min_track_width":0.15}}},
        "net_settings":{"classes":[{"name":"Default","clearance":0.2,"track_width":0.2,"via_diameter":0.8,"via_drill":0.4}]}}"#;
    let (pcb, copper) = kicad::parse_board(&text).unwrap();
    let board = Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap());
    assert_eq!(board::connectivity_without_pours(&board).airlines.len(), 0);
    let trimmed = wire::loose::trim(&board, &|_| true);
    let mm = |p: board::Point| [p.x as f64 / 1e6, p.y as f64 / 1e6];
    let gone: Vec<_> = trimmed.gone.iter().filter_map(|&id| match board.item(id).map(|i| &i.shape) {
        Some(board::Shape::Capsule { a, b, .. }) => Some([mm(*a), mm(*b)]),
        _ => None,
    }).collect();
    assert_eq!(gone, vec![[[8.0, 10.11], [8.05, 10.11]]]);
    assert!(trimmed.cut.is_empty());
    assert_eq!(board::connectivity_without_pours(&trimmed.board).airlines.len(), 0);

    // The same with the track ending 0.17 mm short of the middle line: its round end alone
    // overlaps the long track by 5 um, a neck 0.06 mm wide where the rules ask 0.15 mm, and
    // the hair down into the long track is what joins them. It stays, though KiCad calls it
    // dangling as it does the other.
    let text = text.replace("(end 8 10.11)", "(end 8 10.17)").replace("(start 8 10.11) (end 8.05 10.11)", "(start 8 10.17) (end 8.06 10.11)");
    let (pcb, copper) = kicad::parse_board(&text).unwrap();
    let board = Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap());
    assert_eq!(board::connectivity_without_pours(&board).airlines.len(), 0);
    let trimmed = wire::loose::trim(&board, &|_| true);
    assert!(trimmed.gone.is_empty() && trimmed.cut.is_empty(), "the hair that makes the joint stays");
}

/// A 50 um step at 45 degrees off the edge of a pad, leading nowhere, where the track it
/// starts runs on into the pad: its far end is just half its width from the pad, which KiCad
/// does not count as within reach (its `Collide` asks less than the reach), so the pad and
/// the track are both counted for the near end and the step is dangling. It goes.
/// (rgb-earring closed by the old router, order 1, 2026-11-29: /LED_SCK_2 at (164.165, 76.325)
/// and Net-(U19-CKL) at (164.175, 87.0), the grid's 50 um steps.)
#[test]
fn a_step_off_a_pads_edge_that_leads_nowhere_goes() {
    let pad = |x: f64, y: f64| format!("(footprint \"P\" (layer \"F.Cu\") (at {x} {y}) (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net 1 \"A\")))");
    let seg = |a: [f64; 2], b: [f64; 2], w: f64| format!("(segment (start {} {}) (end {} {}) (width {w}) (layer \"F.Cu\") (net 1))", a[0], a[1], b[0], b[1]);
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user))
         (net 0 \"\") (net 1 \"A\")
         (gr_rect (start 0 0) (end 24 20) (layer \"Edge.Cuts\") (width 0.1))
         {} {} {} {})",
        pad(10.0, 10.0),
        pad(10.0, 14.0),
        // From the first pad's top edge through it to the second pad.
        seg([10.0, 9.5], [10.0, 14.0], 0.1),
        // The step, up and away from that edge.
        seg([9.95, 9.45], [10.0, 9.5], 0.1),
    );
    let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.1,"min_copper_edge_clearance":0.3,"min_track_width":0.1}}},
        "net_settings":{"classes":[{"name":"Default","clearance":0.1,"track_width":0.1,"via_diameter":0.5,"via_drill":0.2}]}}"#;
    let (pcb, copper) = kicad::parse_board(&text).unwrap();
    let board = Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap());
    let trimmed = wire::loose::trim(&board, &|_| true);
    let mm = |p: board::Point| [p.x as f64 / 1e6, p.y as f64 / 1e6];
    let gone: Vec<_> = trimmed.gone.iter().filter_map(|&id| match board.item(id).map(|i| &i.shape) {
        Some(board::Shape::Capsule { a, b, .. }) => Some([mm(*a), mm(*b)]),
        _ => None,
    }).collect();
    assert_eq!(gone, vec![[[9.95, 9.45], [10.0, 9.5]]]);
    assert!(trimmed.cut.is_empty());
    assert_eq!(board::connectivity_without_pours(&trimmed.board).airlines.len(), 0);
}

/// A wide wire laid from a via along a thin track that runs through the via, ending on that
/// track's middle: all it touches (the via, the pad beside it, the thin track, the few um
/// from the via's middle to the track's line) KiCad counts for its first end. The thin track
/// holds all of that itself, the via by running through it with its whole width in the via's
/// land though neither of its ends is there, and the wide wire goes. (earring-v2a closed by
/// the old router and drawn again, order 0, 2026-11-29: VLED_D on the back at (152.32, 79.95),
/// 1.45 mm of 0.3 mm wire along a 0.15 mm track.)
#[test]
fn a_wide_wire_along_a_thin_track_through_its_via_goes() {
    let pad = |x: f64, y: f64, size: f64, layer: &str| format!("(footprint \"P\" (layer \"{layer}\") (at {x} {y}) (pad \"1\" smd rect (at 0 0) (size {size} {size}) (layers \"{layer}\") (net 1 \"A\")))");
    let seg = |a: [f64; 2], b: [f64; 2], w: f64, layer: &str| format!("(segment (start {} {}) (end {} {}) (width {w}) (layer \"{layer}\") (net 1))", a[0], a[1], b[0], b[1]);
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user))
         (net 0 \"\") (net 1 \"A\")
         (gr_rect (start 0 0) (end 24 20) (layer \"Edge.Cuts\") (width 0.1))
         {} {} {}
         (via (at 9.975 10.18) (size 0.5) (drill 0.2) (layers \"F.Cu\" \"B.Cu\") (net 1))
         {} {} {} {})",
        pad(10.0, 10.0, 0.24, "F.Cu"),
        pad(10.0, 16.0, 1.0, "F.Cu"),
        pad(5.0, 10.18, 1.0, "B.Cu"),
        // The thin track, pad to pad, through the via 25 um off its middle.
        seg([10.0, 10.0], [10.0, 16.0], 0.15, "F.Cu"),
        // The via's way on the back.
        seg([9.975, 10.18], [5.0, 10.18], 0.15, "B.Cu"),
        // From the via's middle to the thin track's line, and the wide wire along it.
        seg([9.975, 10.18], [10.0, 10.205], 0.3, "F.Cu"),
        seg([10.0, 10.205], [10.0, 11.6], 0.3, "F.Cu"),
    );
    let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.1,"min_copper_edge_clearance":0.3,"min_track_width":0.15}}},
        "net_settings":{"classes":[{"name":"Default","clearance":0.1,"track_width":0.15,"via_diameter":0.5,"via_drill":0.2}]}}"#;
    let (pcb, copper) = kicad::parse_board(&text).unwrap();
    let board = Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap());
    assert_eq!(board::connectivity_without_pours(&board).airlines.len(), 0);
    let trimmed = wire::loose::trim(&board, &|_| true);
    let mm = |p: board::Point| [p.x as f64 / 1e6, p.y as f64 / 1e6];
    let gone: Vec<_> = trimmed.gone.iter().filter_map(|&id| match board.item(id).map(|i| &i.shape) {
        Some(board::Shape::Capsule { a, b, .. }) => Some([mm(*a), mm(*b)]),
        _ => None,
    }).collect();
    assert_eq!(gone, vec![[[10.0, 10.205], [10.0, 11.6]]]);
    assert!(trimmed.cut.is_empty());
    assert_eq!(board::connectivity_without_pours(&trimmed.board).airlines.len(), 0);
}
