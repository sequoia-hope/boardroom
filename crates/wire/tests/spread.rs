//! Wires moved apart once all are drawn (owner, 2026-12-10: a designer's runs are nicely
//! spaced): a piece that runs nearer another net's copper than twice the clearance is slid
//! away from it where there is room.

use board::Board;

/// A 30 by 20 mm board of one layer in use: pads of net A at (5, 10) and (25, 10), and
/// between them, on the line from one to the other, a track of net B that stays, from
/// x = 9 to x = 21: the wire goes round it, along its side. `more` is put in as well.
fn board(more: &str) -> Board {
    let pad = |x: f64| format!("(footprint \"P\" (layer \"F.Cu\") (at {x} 10) (pad \"1\" smd rect (at 0 0) (size 0.5 0.5) (layers \"F.Cu\") (net 2 \"A\")))");
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user))
         (net 0 \"\") (net 1 \"GND\") (net 2 \"A\") (net 3 \"B\") (net 4 \"C\") (net 5 \"D\")
         (gr_rect (start 0 0) (end 30 20) (layer \"Edge.Cuts\") (width 0.1))
         {} {}
         (segment (start 9 10) (end 21 10) (width 0.25) (layer \"F.Cu\") (net 3) (locked yes))
         {more})",
        pad(5.0),
        pad(25.0)
    );
    let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.2,"min_copper_edge_clearance":0.3,"min_track_width":0.25}}},
        "net_settings":{"classes":[{"name":"Default","clearance":0.2,"track_width":0.25,"via_diameter":0.8,"via_drill":0.4}]}}"#;
    let (pcb, copper) = kicad::parse_board(&text).unwrap();
    Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap())
}

/// How far the wire's long piece beside the track lies from the track's middle line, mm, and
/// how many pieces the wire has.
fn beside(drawing: &wire::Drawing) -> (f64, usize) {
    let pieces: Vec<[[f64; 2]; 2]> = drawing.wires.iter().flat_map(|w| w.pts.windows(2).map(|p| [p[0], p[1]])).collect();
    let long = pieces.iter().filter(|p| (p[0][1] - p[1][1]).abs() < 1e-9 && (p[0][0] - p[1][0]).abs() > 8.0).map(|p| (p[0][1] - 10.0).abs()).next().expect("a long piece beside the track");
    (long, pieces.len())
}

/// Drawn alone the wire runs along the track at the clearance: 0.2 mm of gap, their middles
/// 0.45 mm apart. With room on its other side it is slid to twice the clearance, its bends
/// the same.
#[test]
fn a_piece_at_the_clearance_is_slid_to_twice_that_where_there_is_room() {
    let board = board("");
    let plan = { let mut plan = plan::start(&board); plan::add(&board, &mut plan, plan::wants(&board::connectivity_without_pours(&board).airlines)); plan };
    let drawing = wire::draw(&board, &plan);
    assert!(drawing.undrawn.is_empty());
    let (was, pieces) = beside(&drawing);
    assert!((was - 0.45).abs() < 0.01, "{was} mm from the track's middle as drawn");
    let (spread, moved) = wire::spread::spread(&board, &plan, &drawing);
    let (now, still) = beside(&spread);
    assert!(moved > 0);
    assert!((now - 0.65).abs() < 0.01, "{now} mm from the track's middle once spread");
    assert_eq!(still, pieces, "no bend more or fewer");
    assert_eq!(wire::open(&board, &plan, &spread), 0);
}

/// Another track that stays either side, right across the board 1.1 mm from the first, so
/// 0.4 mm of gap beyond where the wire runs: the wire is slid to the middle of the two, 0.3 mm from each.
#[test]
fn between_two_it_is_slid_to_the_middle() {
    let other = |y: f64, net: u32| format!("(segment (start 1 {y}) (end 29 {y}) (width 0.25) (layer \"F.Cu\") (net {net}) (locked yes))");
    // Whichever side the wire goes round by: a track either side.
    let board = board(&[other(8.9, 4), other(11.1, 5)].concat());
    let plan = { let mut plan = plan::start(&board); plan::add(&board, &mut plan, plan::wants(&board::connectivity_without_pours(&board).airlines)); plan };
    let drawing = wire::draw(&board, &plan);
    assert!(drawing.undrawn.is_empty());
    let (spread, _) = wire::spread::spread(&board, &plan, &drawing);
    let (now, _) = beside(&spread);
    assert!((now - 0.55).abs() < 0.01, "{now} mm from the track's middle once spread");
}

/// The board poured, and the tracks either side 0.8 mm of gap beyond the wire: a pour of
/// 0.25 mm least width and 0.2 mm clearance passes between the wire and the track there, and
/// needs 0.65 mm to. The wire is slid 0.1 mm, not the 0.2 mm it lacks, and the pour still
/// passes; with no pour it is slid all the way.
#[test]
fn a_pour_that_passes_beside_it_still_does() {
    let other = |y: f64, net: u32| format!("(segment (start 1 {y}) (end 29 {y}) (width 0.25) (layer \"F.Cu\") (net {net}) (locked yes))");
    let pour = "(zone (net 1) (net_name \"GND\") (layer \"F.Cu\") (hatch edge 0.5) (connect_pads (clearance 0.2)) (min_thickness 0.25)
           (fill yes (thermal_gap 0.5) (thermal_bridge_width 0.5))
           (polygon (pts (xy 0.5 0.5) (xy 29.5 0.5) (xy 29.5 19.5) (xy 0.5 19.5))))";
    let slid = |more: &str| {
        let board = board(&[other(8.5, 4), other(11.5, 5), more.to_string()].concat());
        let plan = { let mut plan = plan::start(&board); plan::add(&board, &mut plan, plan::wants(&board::connectivity_without_pours(&board).airlines)); plan };
        let drawing = wire::draw(&board, &plan);
        assert!(drawing.undrawn.is_empty());
        beside(&wire::spread::spread(&board, &plan, &drawing).0).0
    };
    assert!((slid("") - 0.65).abs() < 0.01, "{} mm from the track's middle with no pour", slid(""));
    assert!((slid(pour) - 0.55).abs() < 0.01, "{} mm from the track's middle in the pour", slid(pour));
}
