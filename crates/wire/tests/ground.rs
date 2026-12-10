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
