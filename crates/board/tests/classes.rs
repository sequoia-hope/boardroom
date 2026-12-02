//! Each net's class, found once when the board is read, is the class the rules give its name.

use std::path::PathBuf;

use board::*;

#[test]
fn each_nets_class_is_found_once_and_is_what_the_rules_give() {
    // easy2350: eight classes, nineteen patterns with `*` and `?` among them.
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/easy2350/hw/easy2350/a/easy2350.kicad_pcb");
    let mut board = Board::load(&path).unwrap().0;
    let mut classes = std::collections::HashSet::new();
    for net in 0..board.nets.len() as u32 {
        let class = board.class_of_net(net).map(|c| c.into_owned());
        assert_eq!(class, board.rules.class_of(board.net_name(net)), "{}", board.net_name(net));
        classes.extend(class.map(|c| c.name));
    }
    assert!(classes.len() >= 4, "{classes:?}");
    // A net added after the board was read is found as it is asked for.
    board.nets.push("/GPIO99".to_string());
    let added = board.nets.len() as u32 - 1;
    assert_eq!(board.class_of_net(added).map(|c| c.name.clone()).as_deref(), Some("SIGNAL"));
}
