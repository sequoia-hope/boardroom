//! A two-layer board's ground side is kept (owner, 2026-12-10): a connection crosses it where
//! it must, in a short hop, and runs on the other side, so the pour stays in one piece.

use board::Board;

/// A 30 by 20 mm board of two layers, `pour` (a zone, or nothing) and two through-hole pins of
/// net A at (5, 10) and (25, 10), with a pad of net B on the front right across the board
/// between them at x = 15: on the front there is no way from pin to pin.
fn board(pour: &str) -> Board {
    let pin = |x: f64| format!("(footprint \"P\" (layer \"F.Cu\") (at {x} 10) (pad \"1\" thru_hole circle (at 0 0) (size 1.6 1.6) (drill 0.8) (layers \"*.Cu\" \"*.Mask\") (net 2 \"A\")))");
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user))
         (net 0 \"\") (net 1 \"GND\") (net 2 \"A\") (net 3 \"B\")
         (gr_rect (start 0 0) (end 30 20) (layer \"Edge.Cuts\") (width 0.1))
         {} {}
         (footprint \"W\" (layer \"F.Cu\") (at 15 10) (pad \"1\" smd rect (at 0 0) (size 0.5 19.6) (layers \"F.Cu\") (net 3 \"B\")))
         {pour})",
        pin(5.0),
        pin(25.0)
    );
    let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.2,"min_copper_edge_clearance":0.3,"min_track_width":0.25}}},
        "net_settings":{"classes":[{"name":"Default","clearance":0.2,"track_width":0.25,"via_diameter":0.8,"via_drill":0.4}]}}"#;
    let (pcb, copper) = kicad::parse_board(&text).unwrap();
    Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap())
}

fn ground(layer: &str) -> String {
    format!(
        "(zone (net 1) (net_name \"GND\") (layer \"{layer}\") (hatch edge 0.5) (connect_pads (clearance 0.2)) (min_thickness 0.25)
           (fill yes (thermal_gap 0.5) (thermal_bridge_width 0.5))
           (polygon (pts (xy 0.5 0.5) (xy 29.5 0.5) (xy 29.5 19.5) (xy 0.5 19.5)))
           (filled_polygon (layer \"{layer}\") (pts (xy 0.5 0.5) (xy 29.5 0.5) (xy 29.5 19.5) (xy 0.5 19.5))))"
    )
}

/// How much track the drawing has on `layer`, mm.
fn on(drawing: &wire::Drawing, layer: usize) -> f64 {
    drawing.wires.iter().filter(|w| w.layer == layer).map(|w| w.pts.windows(2).map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1])).sum::<f64>()).sum()
}

#[test]
fn the_one_poured_side_of_two_is_the_ground_side() {
    assert_eq!(plan::ground_side(&board(&ground("B.Cu"))), Some(1));
    assert_eq!(plan::ground_side(&board("")), None);
    // A pour on the side the surface-mount pads are on is no plane: its tracks run through it.
    assert_eq!(plan::ground_side(&board(&ground("F.Cu"))), None);
    // Both sides poured: neither, the designer of such a board using both.
    assert_eq!(plan::ground_side(&board(&[ground("F.Cu"), ground("B.Cu")].concat())), None);
}

/// With no pour the pins are joined on the back, straight across: 20 mm of track there.
#[test]
fn with_no_pour_the_back_is_a_side_like_the_other() {
    let board = board("");
    let (plan, drawing) = wire::route(&board);
    assert_eq!(wire::open(&board, &plan, &drawing), 0);
    assert!(plan.vias.is_empty(), "vias: {:?}", plan.vias);
    assert!(on(&drawing, 1) > 19.0, "{} mm on the back", on(&drawing, 1));
}

/// With the back poured the connection runs on the front and hops under the pad in its way:
/// two vias, and a few millimetres of track on the back where there were twenty.
#[test]
fn a_connection_crosses_the_ground_side_in_a_short_hop() {
    let board = board(&ground("B.Cu"));
    let (plan, drawing) = wire::route(&board);
    assert_eq!(wire::open(&board, &plan, &drawing), 0);
    assert_eq!(plan.vias.len(), 2, "vias: {:?}", plan.vias);
    assert!(on(&drawing, 1) < 6.0, "{} mm on the back", on(&drawing, 1));
    assert!(on(&drawing, 0) > 12.0, "{} mm on the front", on(&drawing, 0));
}

/// A board of two layers, the back poured, with a comb of eleven slanted tracks of net B
/// across its front from x = 12 to x = 18, each 0.7 mm from the next, shut to the top edge and
/// going on below as a wall to the bottom edge: the plan takes a wire through the channel
/// between two of them, and none can be drawn there in 0/45/90. A through-hole pin of net A
/// either side of the comb, and one of net C either side of the wall.
fn comb() -> Board {
    let (width, channels) = (0.3, 10);
    let step = (0.7 + width) / 2.5f64.atan2(6.0).cos();
    let last = 1.0 + channels as f64 * step;
    let low = last + 15.5;
    let track = |a: [f64; 2], b: [f64; 2]| format!("(segment (start {:.4} {:.4}) (end {:.4} {:.4}) (width {width}) (layer \"F.Cu\") (net 3) (locked yes))", a[0], a[1], b[0], b[1]);
    let teeth: String = (0..=channels).map(|i| track([12.0, 1.0 + i as f64 * step], [18.0, 3.5 + i as f64 * step])).collect();
    let pin = |x: f64, y: f64, net: &str| format!("(footprint \"P\" (layer \"F.Cu\") (at {x} {y:.3}) (pad \"1\" thru_hole circle (at 0 0) (size 1.6 1.6) (drill 0.8) (layers \"*.Cu\" \"*.Mask\") (net {net})))");
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user))
         (net 0 \"\") (net 1 \"GND\") (net 2 \"A\") (net 3 \"B\") (net 4 \"C\")
         (gr_rect (start 0 0) (end 30 {low:.3}) (layer \"Edge.Cuts\") (width 0.1))
         {teeth} {} {}
         {} {} {} {}
         (zone (net 1) (net_name \"GND\") (layer \"B.Cu\") (hatch edge 0.5) (connect_pads (clearance 0.2)) (min_thickness 0.25)
           (fill yes (thermal_gap 0.5) (thermal_bridge_width 0.5))
           (polygon (pts (xy 0.5 0.5) (xy 29.5 0.5) (xy 29.5 {edge:.3}) (xy 0.5 {edge:.3})))
           (filled_polygon (layer \"B.Cu\") (pts (xy 0.5 0.5) (xy 29.5 0.5) (xy 29.5 {edge:.3}) (xy 0.5 {edge:.3})))))",
        track([18.0, 0.5], [18.0, 3.5]),
        track([12.0, last], [12.0, low - 0.5]),
        pin(5.0, (last + 3.5) / 2.0, "2 \"A\""),
        pin(25.0, (last + 3.5) / 2.0, "2 \"A\""),
        pin(5.0, last + 9.5, "4 \"C\""),
        pin(25.0, last + 9.5, "4 \"C\""),
        edge = low - 0.5
    );
    let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.2,"min_copper_edge_clearance":0.3,"min_track_width":0.25}}},
        "net_settings":{"classes":[{"name":"Default","clearance":0.2,"track_width":0.25,"via_diameter":0.8,"via_drill":0.4}]}}"#;
    let (pcb, copper) = kicad::parse_board(&text).unwrap();
    Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap())
}

/// With the back kept, the wire of net A is planned through one channel of the comb after
/// another and drawn through none, until it is left open; the board was then the one routed
/// with the back as a side like the other, both connections straight across it. The back is
/// let to what is left open: A runs there, and C still crosses in a short hop.
#[test]
fn what_the_kept_ground_side_leaves_open_is_let_onto_it() {
    let board = comb();
    let (plan, drawing) = wire::route(&board);
    assert_eq!(wire::open(&board, &plan, &drawing), 0);
    let net = |name: &str| (0..8u32).find(|&n| board.net_name(n) == name).unwrap();
    assert_eq!(plan.vias.iter().map(|v| v.net).collect::<Vec<_>>(), [net("C"), net("C")], "the vias: {:?}", plan.vias);
    let back = |net: u32| drawing.wires.iter().filter(|w| w.layer == 1 && w.net == net).map(|w| w.pts.windows(2).map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1])).sum::<f64>()).sum::<f64>();
    assert!(back(net("C")) < 6.0, "{} mm of C on the back", back(net("C")));
    assert!(back(net("A")) > 19.0, "{} mm of A on the back", back(net("A")));
}

/// Three pads of the ground net on the front, far apart, and nothing of it through the board:
/// each goes down to the ground side by a via of its own beside it. The two on one side of
/// the wall were joined pad to pad along the front, 17 mm of track (2026-12-11).
#[test]
fn each_pad_of_the_ground_net_goes_down_to_the_kept_side_beside_itself() {
    let pad = |x: f64, y: f64| format!("(footprint \"G\" (layer \"F.Cu\") (at {x} {y}) (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net 1 \"GND\")))");
    let at = [[3.0, 3.0], [12.0, 17.0], [27.0, 3.0]];
    let board = board(&[pad(3.0, 3.0), pad(12.0, 17.0), pad(27.0, 3.0), ground("B.Cu")].concat());
    assert_eq!(plan::ground_side(&board), Some(1));
    let (plan, drawing) = wire::route(&board);
    assert_eq!(wire::open(&board, &plan, &drawing), 0);
    let ground: Vec<_> = plan.vias.iter().filter(|v| board.net_name(v.net) == "GND").collect();
    assert_eq!(ground.len(), 3, "vias: {:?}", plan.vias);
    for at in at {
        assert!(ground.iter().any(|v| (v.at[0] - at[0]).hypot(v.at[1] - at[1]) < 3.0), "none beside {at:?}: {:?}", plan.vias);
    }
    let track: f64 = drawing.wires.iter().filter(|w| board.net_name(w.net) == "GND").map(|w| w.pts.windows(2).map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1])).sum::<f64>()).sum();
    assert!(track < 9.0, "{track} mm of ground track");
}

/// The ground side reached by a pin through the board, and two pads of the net on the front
/// that the next connection joins to each other: the farther of them goes down beside itself
/// too. It was joined to the nearer by 14 mm of track (2026-12-11).
#[test]
fn a_pad_the_ground_does_not_reach_goes_down_though_its_connection_is_to_another_such() {
    let pad = |x: f64, y: f64| format!("(footprint \"G\" (layer \"F.Cu\") (at {x} {y}) (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net 1 \"GND\")))");
    let pin = "(footprint \"Q\" (layer \"F.Cu\") (at 2 2) (pad \"1\" thru_hole circle (at 0 0) (size 1.6 1.6) (drill 0.8) (layers \"*.Cu\" \"*.Mask\") (net 1 \"GND\")))";
    let board = board(&[pin.to_string(), pad(12.0, 6.0), pad(4.0, 18.0), ground("B.Cu")].concat());
    assert_eq!(plan::ground_side(&board), Some(1));
    let (plan, drawing) = wire::route(&board);
    assert_eq!(wire::open(&board, &plan, &drawing), 0);
    let ground: Vec<_> = plan.vias.iter().filter(|v| board.net_name(v.net) == "GND").collect();
    for at in [[12.0, 6.0], [4.0, 18.0]] {
        assert!(ground.iter().any(|v| (v.at[0] - at[0]).hypot(v.at[1] - at[1]) < 3.0), "none beside {at:?}: {:?}", plan.vias);
    }
    let track: f64 = drawing.wires.iter().filter(|w| board.net_name(w.net) == "GND").map(|w| w.pts.windows(2).map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1])).sum::<f64>()).sum();
    assert!(track < 6.0, "{track} mm of ground track");
}
