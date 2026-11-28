//! The routing grid as a board's custom rules shape it: the sizes of a net's vias and tracks,
//! and the layers a rule keeps a net's tracks off.

use board::Board;
use grid::{ObstacleMap, Profile};

fn board(custom: &str) -> Board {
    let text = "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user))
         (net 0 \"\") (net 1 \"A\") (net 2 \"B\")
         (gr_rect (start 0 0) (end 30 30) (layer \"Edge.Cuts\") (width 0.1)))";
    let (pcb, copper) = kicad_pcb::parse_board(text).unwrap();
    let mut rules = kicad_pcb::Rules::parse(
        r#"{"board":{"design_settings":{"rules":{"min_clearance":0.2,"min_track_width":0.15,"min_via_annular_width":0.1}}},"net_settings":{"classes":[{"name":"Default","clearance":0.2,"track_width":0.2,"via_diameter":0.6,"via_drill":0.3}]}}"#,
    )
    .unwrap();
    rules.apply_custom(custom, "test.kicad_dru");
    Board::new(&pcb, &copper, rules)
}

#[test]
fn via_rules_grow_a_nets_vias_and_never_shrink_them() {
    let b = board("(version 1)\n(rule \"B drill\" (condition \"A.Type == 'Via' && A.NetName == 'B'\") (constraint hole_size (min 0.4mm)))\n(rule \"small\" (constraint via_diameter (min 0.3mm)))");
    let (a, bb) = (Profile::for_net(&b, 1), Profile::for_net(&b, 2));
    assert_eq!((a.drill_radius, a.via_radius), (150_000, 300_000), "net A as its class has it");
    // 0.4 mm drill, and the ring of 0.1 mm round it: 0.6 mm wide.
    assert_eq!((bb.drill_radius, bb.via_radius), (200_000, 300_000));
}

#[test]
fn a_rule_keeping_a_net_off_a_layer_closes_that_layer_to_it() {
    let b = board("(version 1)\n(rule \"B on the back\" (condition \"A.NetName == 'B' && A.Layer != 'B.Cu'\") (constraint disallow track))");
    let map = ObstacleMap::new(&b, Profile::for_net(&b, 2), 250_000, false);
    let cells = map.nx * map.ny;
    let centre = cells / 2 + map.nx / 2;
    assert!(map.blocked_at(2, centre), "F.Cu is closed to B");
    assert!(!map.blocked_at(2, cells + centre), "B.Cu is open");
    let other = ObstacleMap::new(&b, Profile::for_net(&b, 1), 250_000, false);
    assert!(!other.blocked_at(1, centre), "and F.Cu open to A");
}

/// Nets A and B of one class, each with a pad on the front and one on the back 6 mm off, so each
/// needs a via; `custom` as the board's rules.
fn two_vias(custom: &str) -> Board {
    let pad = |r: &str, x: f64, y: f64, layer: &str, net: u32, name: &str| {
        format!("(footprint \"t:P\" (layer \"{layer}\") (at {x} {y}) (property \"Reference\" \"{r}\" (at 0 -2 0) (layer \"F.SilkS\")) (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"{layer}\") (net {net} \"{name}\")))")
    };
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user))
         (net 0 \"\") (net 1 \"A\") (net 2 \"B\")
         {} {} {} {}
         (gr_rect (start 0 0) (end 30 30) (layer \"Edge.Cuts\") (width 0.1)))",
        pad("J1", 8.0, 8.0, "F.Cu", 1, "A"),
        pad("J2", 14.0, 8.0, "B.Cu", 1, "A"),
        pad("J3", 8.0, 20.0, "F.Cu", 2, "B"),
        pad("J4", 14.0, 20.0, "B.Cu", 2, "B"),
    );
    let (pcb, copper) = kicad_pcb::parse_board(&text).unwrap();
    let mut rules = kicad_pcb::Rules::parse(
        r#"{"board":{"design_settings":{"rules":{"min_clearance":0.2,"min_track_width":0.15,"min_via_annular_width":0.1,"min_copper_edge_clearance":0.5}}},"net_settings":{"classes":[{"name":"Default","clearance":0.2,"track_width":0.2,"via_diameter":0.6,"via_drill":0.3}]}}"#,
    )
    .unwrap();
    rules.apply_custom(custom, "test.kicad_dru");
    Board::new(&pcb, &copper, rules)
}

/// The (diameter, drill) of each via of `net` on the board.
fn vias(b: &Board, net: u32) -> Vec<(board::Nm, board::Nm)> {
    b.items()
        .filter(|(_, it)| it.kind == board::Kind::Via && it.net == net)
        .map(|(_, it)| match (&it.shape, it.hole) {
            (board::Shape::Capsule { r, .. }, Some((_, hole))) => (2 * r, 2 * hole),
            other => panic!("a via is a disc with a hole: {other:?}"),
        })
        .collect()
}

#[test]
fn a_net_whose_rule_asks_larger_vias_gets_them_beside_another_of_its_class() {
    // Studio-amp's compute board: VUSB and +3V3 are both of class POWER, a rule naming VUSB
    // asks 0.6 mm vias with 0.3 mm holes, and VUSB's were laid at the class's 0.45 / 0.2: one
    // map served the whole class, and every via from it was the size of the net it was made
    // for. The rule on one net and then on the other, so that whichever the router takes
    // first, both come out right.
    for (first, (plain, ruled)) in [("B", (1, 2)), ("A", (2, 1))] {
        let name = if ruled == 2 { "B" } else { "A" };
        let mut b = two_vias(&format!("(version 1)\n(rule \"vias\" (condition \"A.NetName == '{name}'\") (constraint via_diameter (min 0.9mm)) (constraint hole_size (min 0.5mm)))"));
        grid::route_open(&mut b, &mut grid::CpuSolver, &grid::Options { cell: 100_000, pours_block: true, ..Default::default() }, &mut |_| {});
        assert!(board::connectivity(&b).airlines.is_empty(), "both routed (rule on {first})");
        assert_eq!(vias(&b, plain), vec![(600_000, 300_000)], "the plain net's via as its class has it (rule on {first})");
        assert_eq!(vias(&b, ruled), vec![(900_000, 500_000)], "the other's as its rule asks (rule on {first})");
        assert!(board::check(&b).is_empty(), "{:?}", board::check(&b));
        assert_eq!(Profile::for_net(&b, plain).class, "Default", "the plain net is routed as its class");
    }
}

#[test]
fn a_via_joined_on_into_its_pad_is_joined_no_wider_than_the_nets_rule_allows() {
    // Studio-amp's compute board, PF_SDI: 0.155 mm tracks under a rule of 0.17 mm at most, and a
    // 0.45 mm via whose land only clipped its pad joined to it by a piece 0.45 mm wide, which
    // KiCad reports as a track too wide.
    use board::{Item, Kind, Point, Shape};
    let laid_with = |custom: &str| -> board::Nm {
        let mut b = board(custom);
        let o = Point::new(15_000_000, 15_000_000);
        let at = |x: board::Nm, y: board::Nm| Point::new(o.x + x, o.y + y);
        let pad = |b: &mut Board, pts: Vec<Point>| b.insert(Item { kind: Kind::Pad { footprint: 0, number: "1".into(), plated: false }, net: 1, layers: 1, shape: Shape::Polygon(pts), hole: None, locked: true, span: None });
        let track = |b: &mut Board, p: Point, q: Point| b.insert(Item { kind: Kind::Track, net: 1, layers: 1, shape: Shape::Capsule { a: p, b: q, r: 77_500 }, hole: None, locked: false, span: None });
        // A 0.8 x 0.95 mm pad, a 0.6 mm via clipping its corner, the via's track leaving the other way.
        pad(&mut b, vec![at(-400_000, -475_000), at(400_000, -475_000), at(400_000, 475_000), at(-400_000, 475_000)]);
        let c = at(-575_000, 585_000);
        let via = b.insert(Item { kind: Kind::Via, net: 1, layers: 1, shape: Shape::Capsule { a: c, b: c, r: 300_000 }, hole: Some((c, 150_000)), locked: false, span: None });
        pad(&mut b, vec![at(-3_100_000, 2_900_000), at(-2_900_000, 2_900_000), at(-2_900_000, 3_100_000), at(-3_100_000, 3_100_000)]);
        let away = track(&mut b, c, at(-3_000_000, 3_000_000));
        let mut laid = vec![via, away];
        assert_eq!(grid::mend_via_pad_grazes(&mut b, &mut laid).0, 1, "the via is joined on into its pad");
        let piece = *laid.last().unwrap();
        let Shape::Capsule { r, .. } = b.item(piece).unwrap().shape else { panic!("a track") };
        2 * r
    };
    assert_eq!(laid_with("(version 1)"), 600_000, "with no rule, as wide as the via's land");
    assert_eq!(laid_with("(version 1)\n(rule \"narrow\" (condition \"A.NetName == 'A'\") (constraint track_width (min 0.138mm) (opt 0.155mm) (max 0.17mm)))"), 170_000, "with one, as wide as it allows");
    assert_eq!(laid_with("(version 1)\n(rule \"narrow\" (layer outer) (condition \"A.NetName == 'A'\") (constraint track_width (max 0.17mm)))"), 170_000, "a rule for the outer layers holds on the front");
    assert_eq!(laid_with("(version 1)\n(rule \"other\" (condition \"A.NetName == 'B'\") (constraint track_width (max 0.17mm)))"), 600_000, "another net's rule does not");
}
