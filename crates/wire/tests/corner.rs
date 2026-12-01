//! A fine-pitch chip's corner with other parts hard against its pins: lines from one end of a
//! 0.4 mm row of pins to a flash chip beside it, a resistor half a millimetre under two of
//! the pins, and the pads of an LED on the other side of the board opposite the pins' tips, so
//! that a via has few places to stand. The corner of parallelogram p2-132-usb6 where its
//! processor meets its flash (the owner's board, 2026-11-24), in two cuts, each the least
//! of that corner that shows one thing the router did there.

use board::Board;

/// A pad: its part, its number, its side, where it is, its size, its turn, whether its corners
/// are rounded, its net ("X" for a net of its own).
type Pad = (&'static str, &'static str, char, f64, f64, f64, f64, f64, bool, &'static str);

/// The six flash lines, the resistor, a capacitor and a resistor below, and the LED opposite.
#[rustfmt::skip]
const FLASH: [Pad; 28] = [
    ("D93", "1", 'F', 4.525, 1.625, 0.45, 0.65, 0.0, false, "X"),
    ("D93", "2", 'F', 4.525, 2.575, 0.45, 0.65, 0.0, false, "X"),
    ("D93", "3", 'F', 5.775, 1.625, 0.45, 0.65, 0.0, false, "X"),
    ("D93", "4", 'F', 5.775, 2.575, 0.45, 0.65, 0.0, false, "X"),
    ("R15", "1", 'B', 5.9, 4.11, 0.54, 0.64, 90.0, true, "X"),
    ("R15", "2", 'B', 5.9, 3.09, 0.54, 0.64, 90.0, true, "X"),
    ("C13", "1", 'B', 4.9, 3.12, 0.56, 0.62, 270.0, true, "X"),
    ("C13", "2", 'B', 4.9, 4.08, 0.56, 0.62, 270.0, true, "GND"),
    ("R16", "1", 'B', 4.5407, 2.0963, 0.54, 0.64, 180.0, true, "SS"),
    ("R16", "2", 'B', 3.5207, 2.0963, 0.54, 0.64, 180.0, true, "X"),
    ("U4", "1", 'B', 5.255, 11.3, 0.75, 0.5, 90.0, true, "SS"),
    ("U4", "2", 'B', 3.985, 11.3, 0.75, 0.5, 90.0, true, "SD1"),
    ("U4", "3", 'B', 2.715, 11.3, 0.75, 0.5, 90.0, true, "SD2"),
    ("U4", "4", 'B', 1.445, 11.3, 0.75, 0.5, 90.0, true, "GND"),
    ("U4", "5", 'B', 1.445, 5.9, 0.75, 0.5, 90.0, true, "SD0"),
    ("U4", "6", 'B', 2.715, 5.9, 0.75, 0.5, 90.0, true, "SCLK"),
    ("U4", "7", 'B', 3.985, 5.9, 0.75, 0.5, 90.0, true, "SD3"),
    ("U4", "8", 'B', 5.255, 5.9, 0.75, 0.5, 90.0, true, "X"),
    ("U3", "1", 'B', 3.5625, 0.2, 0.875, 0.2, 0.0, false, "X"),
    ("U3", "52", 'B', 7.4, 0.8375, 0.2, 0.875, 0.0, true, "X"),
    ("U3", "53", 'B', 7.0, 0.8375, 0.2, 0.875, 0.0, true, "X"),
    ("U3", "54", 'B', 6.6, 0.8375, 0.2, 0.875, 0.0, true, "X"),
    ("U3", "55", 'B', 6.2, 0.8375, 0.2, 0.875, 0.0, true, "SD3"),
    ("U3", "56", 'B', 5.8, 0.8375, 0.2, 0.875, 0.0, true, "SCLK"),
    ("U3", "57", 'B', 5.4, 0.8375, 0.2, 0.875, 0.0, true, "SD0"),
    ("U3", "58", 'B', 5.0, 0.8375, 0.2, 0.875, 0.0, true, "SD2"),
    ("U3", "59", 'B', 4.6, 0.8375, 0.2, 0.875, 0.0, true, "SD1"),
    ("U3", "60", 'B', 4.2, 0.8375, 0.2, 0.875, 0.0, false, "SS"),
];

/// Two of the flash lines out of the way, and two other nets (N0, N3) among the parts below.
#[rustfmt::skip]
const FULL_GAP: [Pad; 41] = [
    ("D93", "1", 'F', 4.525, 1.625, 0.45, 0.65, 0.0, false, "X"),
    ("D93", "2", 'F', 4.525, 2.575, 0.45, 0.65, 0.0, false, "X"),
    ("D93", "3", 'F', 5.775, 1.625, 0.45, 0.65, 0.0, false, "X"),
    ("D93", "4", 'F', 5.775, 2.575, 0.45, 0.65, 0.0, false, "X"),
    ("D83", "1", 'F', 0.825, 3.025, 0.45, 0.65, 0.0, false, "X"),
    ("D83", "2", 'F', 0.825, 3.975, 0.45, 0.65, 0.0, false, "X"),
    ("D83", "3", 'F', 2.075, 3.025, 0.45, 0.65, 0.0, false, "X"),
    ("D83", "4", 'F', 2.075, 3.975, 0.45, 0.65, 0.0, false, "X"),
    ("R14", "1", 'B', 6.9, 4.11, 0.54, 0.64, 90.0, true, "X"),
    ("R14", "2", 'B', 6.9, 3.09, 0.54, 0.64, 90.0, true, "X"),
    ("C4", "1", 'B', 3.8, 3.57, 0.56, 0.62, 270.0, true, "X"),
    ("C4", "2", 'B', 3.8, 4.53, 0.56, 0.62, 270.0, true, "GND"),
    ("R15", "1", 'B', 5.9, 4.11, 0.54, 0.64, 90.0, true, "N3"),
    ("R15", "2", 'B', 5.9, 3.09, 0.54, 0.64, 90.0, true, "X"),
    ("C13", "1", 'B', 4.9, 3.12, 0.56, 0.62, 270.0, true, "X"),
    ("C13", "2", 'B', 4.9, 4.08, 0.56, 0.62, 270.0, true, "GND"),
    ("R16", "1", 'B', 4.5407, 2.0963, 0.54, 0.64, 180.0, true, "SS"),
    ("R16", "2", 'B', 3.5207, 2.0963, 0.54, 0.64, 180.0, true, "X"),
    ("U6", "1", 'B', 2.73, 4.075, 0.1485, 0.1485, 180.0, false, "N3"),
    ("U6", "2", 'B', 2.73, 4.725, 0.1485, 0.1485, 180.0, false, "GND"),
    ("U6", "3", 'B', 1.87, 4.725, 0.1485, 0.1485, 180.0, false, "X"),
    ("U6", "4", 'B', 1.87, 4.075, 0.1485, 0.1485, 180.0, false, "X"),
    ("U6", "5", 'B', 2.3, 4.4, 0.58, 0.58, 135.0, true, "GND"),
    ("U4", "1", 'B', 5.255, 11.3, 0.75, 0.5, 90.0, true, "SS"),
    ("U4", "2", 'B', 3.985, 11.3, 0.75, 0.5, 90.0, true, "SD1"),
    ("U4", "3", 'B', 2.715, 11.3, 0.75, 0.5, 90.0, true, "SD2"),
    ("U4", "4", 'B', 1.445, 11.3, 0.75, 0.5, 90.0, true, "GND"),
    ("U4", "5", 'B', 1.445, 5.9, 0.75, 0.5, 90.0, true, "SD0"),
    ("U4", "6", 'B', 2.715, 5.9, 0.75, 0.5, 90.0, true, "SCLK"),
    ("U4", "7", 'B', 3.985, 5.9, 0.75, 0.5, 90.0, true, "SD3"),
    ("U4", "8", 'B', 5.255, 5.9, 0.75, 0.5, 90.0, true, "N0"),
    ("U3", "1", 'B', 3.5625, 0.2, 0.875, 0.2, 0.0, false, "X"),
    ("U3", "52", 'B', 7.4, 0.8375, 0.2, 0.875, 0.0, true, "X"),
    ("U3", "53", 'B', 7.0, 0.8375, 0.2, 0.875, 0.0, true, "N0"),
    ("U3", "54", 'B', 6.6, 0.8375, 0.2, 0.875, 0.0, true, "X"),
    ("U3", "55", 'B', 6.2, 0.8375, 0.2, 0.875, 0.0, true, "SD3"),
    ("U3", "56", 'B', 5.8, 0.8375, 0.2, 0.875, 0.0, true, "SCLK"),
    ("U3", "57", 'B', 5.4, 0.8375, 0.2, 0.875, 0.0, true, "SD0"),
    ("U3", "58", 'B', 5.0, 0.8375, 0.2, 0.875, 0.0, true, "SD2"),
    ("U3", "59", 'B', 4.6, 0.8375, 0.2, 0.875, 0.0, true, "SD1"),
    ("U3", "60", 'B', 4.2, 0.8375, 0.2, 0.875, 0.0, false, "SS"),
];

/// The flash lines with four more nets laid at random between the parts round them (the small
/// boards the planner's moves were measured on, 2026-11-25), cut down to what still shows it.
#[rustfmt::skip]
const CROWDED: [Pad; 39] = [
    ("D93", "1", 'F', 4.525, 1.625, 0.45, 0.65, 0.0, false, "X"),
    ("D93", "2", 'F', 4.525, 2.575, 0.45, 0.65, 0.0, false, "X"),
    ("D93", "3", 'F', 5.775, 1.625, 0.45, 0.65, 0.0, false, "X"),
    ("D93", "4", 'F', 5.775, 2.575, 0.45, 0.65, 0.0, false, "X"),
    ("D94", "2", 'F', 4.525, 5.175, 0.45, 0.65, 0.0, false, "X"),
    ("D84", "4", 'F', 2.075, 6.575, 0.45, 0.65, 0.0, false, "X"),
    ("D95", "1", 'F', 4.525, 6.825, 0.45, 0.65, 0.0, false, "X"),
    ("R14", "1", 'B', 6.9, 4.11, 0.54, 0.64, 90.0, true, "N2"),
    ("R14", "2", 'B', 6.9, 3.09, 0.54, 0.64, 90.0, true, "X"),
    ("C4", "1", 'B', 3.8, 3.57, 0.56, 0.62, 270.0, true, "X"),
    ("C4", "2", 'B', 3.8, 4.53, 0.56, 0.62, 270.0, true, "GND"),
    ("R15", "1", 'B', 5.9, 4.11, 0.54, 0.64, 90.0, true, "X"),
    ("R15", "2", 'B', 5.9, 3.09, 0.54, 0.64, 90.0, true, "N3"),
    ("C13", "1", 'B', 4.9, 3.12, 0.56, 0.62, 270.0, true, "X"),
    ("C13", "2", 'B', 4.9, 4.08, 0.56, 0.62, 270.0, true, "GND"),
    ("C3", "1", 'B', 2.58, 2.4, 0.56, 0.62, 180.0, true, "N0"),
    ("C3", "2", 'B', 1.62, 2.4, 0.56, 0.62, 180.0, true, "GND"),
    ("R16", "1", 'B', 4.5407, 2.0963, 0.54, 0.64, 180.0, true, "SS"),
    ("R16", "2", 'B', 3.5207, 2.0963, 0.54, 0.64, 180.0, true, "X"),
    ("U6", "3", 'B', 1.87, 4.725, 0.1485, 0.1485, 180.0, false, "N0"),
    ("U6", "5", 'B', 2.3, 4.4, 0.58, 0.58, 135.0, true, "GND"),
    ("U4", "1", 'B', 5.255, 11.3, 0.75, 0.5, 90.0, true, "SS"),
    ("U4", "2", 'B', 3.985, 11.3, 0.75, 0.5, 90.0, true, "SD1"),
    ("U4", "3", 'B', 2.715, 11.3, 0.75, 0.5, 90.0, true, "SD2"),
    ("U4", "5", 'B', 1.445, 5.9, 0.75, 0.5, 90.0, true, "SD0"),
    ("U4", "6", 'B', 2.715, 5.9, 0.75, 0.5, 90.0, true, "SCLK"),
    ("U4", "7", 'B', 3.985, 5.9, 0.75, 0.5, 90.0, true, "SD3"),
    ("U4", "8", 'B', 5.255, 5.9, 0.75, 0.5, 90.0, true, "X"),
    ("C8", "1", 'B', 1.98, 0.4, 0.56, 0.62, 180.0, true, "N1"),
    ("U3", "1", 'B', 3.5625, 0.2, 0.875, 0.2, 0.0, false, "N3"),
    ("U3", "52", 'B', 7.4, 0.8375, 0.2, 0.875, 0.0, true, "X"),
    ("U3", "53", 'B', 7.0, 0.8375, 0.2, 0.875, 0.0, true, "N1"),
    ("U3", "54", 'B', 6.6, 0.8375, 0.2, 0.875, 0.0, true, "N2"),
    ("U3", "55", 'B', 6.2, 0.8375, 0.2, 0.875, 0.0, true, "SD3"),
    ("U3", "56", 'B', 5.8, 0.8375, 0.2, 0.875, 0.0, true, "SCLK"),
    ("U3", "57", 'B', 5.4, 0.8375, 0.2, 0.875, 0.0, true, "SD0"),
    ("U3", "58", 'B', 5.0, 0.8375, 0.2, 0.875, 0.0, true, "SD2"),
    ("U3", "59", 'B', 4.6, 0.8375, 0.2, 0.875, 0.0, true, "SD1"),
    ("U3", "60", 'B', 4.2, 0.8375, 0.2, 0.875, 0.0, false, "SS"),
];

/// The flash lines with more nets laid at random among the parts round them, cut down to what
/// still shows it: a line from a capacitor to a pin of the chip's row whose way goes round a
/// via of another net, between that via and the board's edge, and has no room there by a few
/// hundredths of a millimetre.
#[rustfmt::skip]
const BY_A_VIA: [Pad; 51] = [
    ("D94", "1", 'F', 4.525, 4.225, 0.45, 0.65, 0.0, false, "X"),
    ("D94", "2", 'F', 4.525, 5.175, 0.45, 0.65, 0.0, false, "X"),
    ("D94", "3", 'F', 5.775, 4.225, 0.45, 0.65, 0.0, false, "X"),
    ("D94", "4", 'F', 5.775, 5.175, 0.45, 0.65, 0.0, false, "X"),
    ("D84", "1", 'F', 0.825, 5.625, 0.45, 0.65, 0.0, false, "X"),
    ("D84", "2", 'F', 0.825, 6.575, 0.45, 0.65, 0.0, false, "X"),
    ("D84", "3", 'F', 2.075, 5.625, 0.45, 0.65, 0.0, false, "X"),
    ("D84", "4", 'F', 2.075, 6.575, 0.45, 0.65, 0.0, false, "X"),
    ("D95", "1", 'F', 4.525, 6.825, 0.45, 0.65, 0.0, false, "X"),
    ("D95", "2", 'F', 4.525, 7.775, 0.45, 0.65, 0.0, false, "X"),
    ("D95", "3", 'F', 5.775, 6.825, 0.45, 0.65, 0.0, false, "X"),
    ("D95", "4", 'F', 5.775, 7.775, 0.45, 0.65, 0.0, false, "X"),
    ("R14", "1", 'B', 6.9, 4.11, 0.54, 0.64, 90.0, true, "N0"),
    ("R14", "2", 'B', 6.9, 3.09, 0.54, 0.64, 90.0, true, "N2"),
    ("C22", "1", 'B', 6.7, 5.62, 0.56, 0.62, 270.0, true, "X"),
    ("C22", "2", 'B', 6.7, 6.58, 0.56, 0.62, 270.0, true, "GND"),
    ("C4", "1", 'B', 3.8, 3.57, 0.56, 0.62, 270.0, true, "N3"),
    ("C4", "2", 'B', 3.8, 4.53, 0.56, 0.62, 270.0, true, "GND"),
    ("R15", "1", 'B', 5.9, 4.11, 0.54, 0.64, 90.0, true, "N5"),
    ("R15", "2", 'B', 5.9, 3.09, 0.54, 0.64, 90.0, true, "X"),
    ("C13", "1", 'B', 4.9, 3.12, 0.56, 0.62, 270.0, true, "N0"),
    ("C13", "2", 'B', 4.9, 4.08, 0.56, 0.62, 270.0, true, "GND"),
    ("C3", "1", 'B', 2.58, 2.4, 0.56, 0.62, 180.0, true, "N2"),
    ("C3", "2", 'B', 1.62, 2.4, 0.56, 0.62, 180.0, true, "GND"),
    ("R16", "1", 'B', 4.5407, 2.0963, 0.54, 0.64, 180.0, true, "X"),
    ("R16", "2", 'B', 3.5207, 2.0963, 0.54, 0.64, 180.0, true, "X"),
    ("U6", "1", 'B', 2.73, 4.075, 0.1485, 0.1485, 180.0, false, "N4"),
    ("U6", "2", 'B', 2.73, 4.725, 0.1485, 0.1485, 180.0, false, "GND"),
    ("U6", "3", 'B', 1.87, 4.725, 0.1485, 0.1485, 180.0, false, "X"),
    ("U6", "4", 'B', 1.87, 4.075, 0.1485, 0.1485, 180.0, false, "N6"),
    ("U6", "5", 'B', 2.3, 4.4, 0.58, 0.58, 135.0, true, "GND"),
    ("U4", "1", 'B', 5.255, 11.3, 0.75, 0.5, 90.0, true, "X"),
    ("U4", "2", 'B', 3.985, 11.3, 0.75, 0.5, 90.0, true, "X"),
    ("U4", "3", 'B', 2.715, 11.3, 0.75, 0.5, 90.0, true, "SD2"),
    ("U4", "4", 'B', 1.445, 11.3, 0.75, 0.5, 90.0, true, "GND"),
    ("U4", "5", 'B', 1.445, 5.9, 0.75, 0.5, 90.0, true, "SD0"),
    ("U4", "6", 'B', 2.715, 5.9, 0.75, 0.5, 90.0, true, "SCLK"),
    ("U4", "7", 'B', 3.985, 5.9, 0.75, 0.5, 90.0, true, "SD3"),
    ("U4", "8", 'B', 5.255, 5.9, 0.75, 0.5, 90.0, true, "N4"),
    ("C8", "1", 'B', 1.98, 0.4, 0.56, 0.62, 180.0, true, "N6"),
    ("C8", "2", 'B', 1.02, 0.4, 0.56, 0.62, 180.0, true, "GND"),
    ("U3", "1", 'B', 3.5625, 0.2, 0.875, 0.2, 0.0, false, "N5"),
    ("U3", "52", 'B', 7.4, 0.8375, 0.2, 0.875, 0.0, true, "X"),
    ("U3", "53", 'B', 7.0, 0.8375, 0.2, 0.875, 0.0, true, "N3"),
    ("U3", "54", 'B', 6.6, 0.8375, 0.2, 0.875, 0.0, true, "X"),
    ("U3", "55", 'B', 6.2, 0.8375, 0.2, 0.875, 0.0, true, "SD3"),
    ("U3", "56", 'B', 5.8, 0.8375, 0.2, 0.875, 0.0, true, "SCLK"),
    ("U3", "57", 'B', 5.4, 0.8375, 0.2, 0.875, 0.0, true, "SD0"),
    ("U3", "58", 'B', 5.0, 0.8375, 0.2, 0.875, 0.0, true, "SD2"),
    ("U3", "59", 'B', 4.6, 0.8375, 0.2, 0.875, 0.0, true, "X"),
    ("U3", "60", 'B', 4.2, 0.8375, 0.2, 0.875, 0.0, false, "X"),
];

/// The same corner with other nets, cut down likewise: a wire that finds no path once the
/// wires beside it in its gaps are drawn, and has one when it is drawn before them.
#[rustfmt::skip]
const LATE: [Pad; 49] = [
    ("D93", "1", 'F', 4.525, 1.625, 0.45, 0.65, 0.0, false, "X"),
    ("D93", "2", 'F', 4.525, 2.575, 0.45, 0.65, 0.0, false, "X"),
    ("D93", "3", 'F', 5.775, 1.625, 0.45, 0.65, 0.0, false, "X"),
    ("D93", "4", 'F', 5.775, 2.575, 0.45, 0.65, 0.0, false, "X"),
    ("D83", "1", 'F', 0.825, 3.025, 0.45, 0.65, 0.0, false, "X"),
    ("D83", "2", 'F', 0.825, 3.975, 0.45, 0.65, 0.0, false, "X"),
    ("D83", "3", 'F', 2.075, 3.025, 0.45, 0.65, 0.0, false, "X"),
    ("D83", "4", 'F', 2.075, 3.975, 0.45, 0.65, 0.0, false, "X"),
    ("C5", "1", 'B', 7.02, 10.625, 0.9, 0.95, 90.0, true, "N8"),
    ("C5", "2", 'B', 7.02, 9.075, 0.9, 0.95, 90.0, true, "GND"),
    ("R14", "1", 'B', 6.9, 4.11, 0.54, 0.64, 90.0, true, "X"),
    ("R14", "2", 'B', 6.9, 3.09, 0.54, 0.64, 90.0, true, "N1"),
    ("C22", "1", 'B', 6.7, 5.62, 0.56, 0.62, 270.0, true, "X"),
    ("C22", "2", 'B', 6.7, 6.58, 0.56, 0.62, 270.0, true, "GND"),
    ("C4", "1", 'B', 3.8, 3.57, 0.56, 0.62, 270.0, true, "N7"),
    ("C4", "2", 'B', 3.8, 4.53, 0.56, 0.62, 270.0, true, "GND"),
    ("R15", "1", 'B', 5.9, 4.11, 0.54, 0.64, 90.0, true, "X"),
    ("R15", "2", 'B', 5.9, 3.09, 0.54, 0.64, 90.0, true, "N0"),
    ("C13", "1", 'B', 4.9, 3.12, 0.56, 0.62, 270.0, true, "N5"),
    ("C13", "2", 'B', 4.9, 4.08, 0.56, 0.62, 270.0, true, "GND"),
    ("C3", "1", 'B', 2.58, 2.4, 0.56, 0.62, 180.0, true, "N5"),
    ("C3", "2", 'B', 1.62, 2.4, 0.56, 0.62, 180.0, true, "GND"),
    ("R16", "1", 'B', 4.5407, 2.0963, 0.54, 0.64, 180.0, true, "SS"),
    ("R16", "2", 'B', 3.5207, 2.0963, 0.54, 0.64, 180.0, true, "N4"),
    ("U6", "1", 'B', 2.73, 4.075, 0.1485, 0.1485, 180.0, false, "N1"),
    ("U6", "2", 'B', 2.73, 4.725, 0.1485, 0.1485, 180.0, false, "GND"),
    ("U6", "3", 'B', 1.87, 4.725, 0.1485, 0.1485, 180.0, false, "N3"),
    ("U6", "4", 'B', 1.87, 4.075, 0.1485, 0.1485, 180.0, false, "N8"),
    ("U6", "5", 'B', 2.3, 4.4, 0.58, 0.58, 135.0, true, "GND"),
    ("U4", "1", 'B', 5.255, 11.3, 0.75, 0.5, 90.0, true, "SS"),
    ("U4", "2", 'B', 3.985, 11.3, 0.75, 0.5, 90.0, true, "X"),
    ("U4", "3", 'B', 2.715, 11.3, 0.75, 0.5, 90.0, true, "X"),
    ("U4", "4", 'B', 1.445, 11.3, 0.75, 0.5, 90.0, true, "GND"),
    ("U4", "5", 'B', 1.445, 5.9, 0.75, 0.5, 90.0, true, "SD0"),
    ("U4", "6", 'B', 2.715, 5.9, 0.75, 0.5, 90.0, true, "SCLK"),
    ("U4", "7", 'B', 3.985, 5.9, 0.75, 0.5, 90.0, true, "SD3"),
    ("U4", "8", 'B', 5.255, 5.9, 0.75, 0.5, 90.0, true, "N7"),
    ("C8", "1", 'B', 1.98, 0.4, 0.56, 0.62, 180.0, true, "N4"),
    ("C8", "2", 'B', 1.02, 0.4, 0.56, 0.62, 180.0, true, "GND"),
    ("U3", "1", 'B', 3.5625, 0.2, 0.875, 0.2, 0.0, false, "X"),
    ("U3", "52", 'B', 7.4, 0.8375, 0.2, 0.875, 0.0, true, "X"),
    ("U3", "53", 'B', 7.0, 0.8375, 0.2, 0.875, 0.0, true, "N0"),
    ("U3", "54", 'B', 6.6, 0.8375, 0.2, 0.875, 0.0, true, "N3"),
    ("U3", "55", 'B', 6.2, 0.8375, 0.2, 0.875, 0.0, true, "SD3"),
    ("U3", "56", 'B', 5.8, 0.8375, 0.2, 0.875, 0.0, true, "SCLK"),
    ("U3", "57", 'B', 5.4, 0.8375, 0.2, 0.875, 0.0, true, "SD0"),
    ("U3", "58", 'B', 5.0, 0.8375, 0.2, 0.875, 0.0, true, "X"),
    ("U3", "59", 'B', 4.6, 0.8375, 0.2, 0.875, 0.0, true, "X"),
    ("U3", "60", 'B', 4.2, 0.8375, 0.2, 0.875, 0.0, false, "SS"),
];

/// The pads as a board of four layers, the second a ground plane: tracks and clearances of
/// 0.1 mm, vias of 0.3 mm with a 0.15 mm hole that keeps 0.2 mm from other copper.
fn corner(pads: &[Pad]) -> Board {
    let mut nets: Vec<String> = vec![String::new(), "GND".to_string()];
    let mut parts: Vec<(&str, char, Vec<String>)> = Vec::new();
    for &(part, number, side, x, y, w, h, turn, round, net) in pads {
        let net = if net == "X" { format!("X{}", nets.len()) } else { net.to_string() };
        if !nets.contains(&net) {
            nets.push(net.clone());
        }
        let n = nets.iter().position(|x| *x == net).unwrap_or(0);
        let (shape, ratio) = if round { ("roundrect", " (roundrect_rratio 0.25)") } else { ("rect", "") };
        let pad = format!("(pad \"{number}\" smd {shape} (at {x} {y} {turn}) (size {w} {h}) (layers \"{side}.Cu\" \"{side}.Mask\" \"{side}.Paste\"){ratio} (net {n} \"{net}\"))");
        match parts.iter_mut().find(|p| p.0 == part && p.1 == side) {
            Some(p) => p.2.push(pad),
            None => parts.push((part, side, vec![pad])),
        }
    }
    let parts: String = parts.iter().map(|(part, side, pads)| format!("(footprint \"{part}\" (layer \"{side}.Cu\") (at 0 0) (property \"Reference\" \"{part}\") {})\n", pads.join(" "))).collect();
    let nets: String = nets.iter().enumerate().map(|(n, net)| format!("(net {n} \"{net}\") ")).collect();
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (1 \"In1.Cu\" signal) (2 \"In2.Cu\" signal) (31 \"B.Cu\" signal) (36 \"B.Paste\" user) (37 \"F.Paste\" user) (38 \"B.Mask\" user) (39 \"F.Mask\" user) (44 \"Edge.Cuts\" user))
         (setup (pad_to_mask_clearance 0))
         {nets}
         (gr_rect (start 0 0) (end 8 12.9) (layer \"Edge.Cuts\") (width 0.05))
         {parts}
         (zone (net 1) (net_name \"GND\") (layer \"In1.Cu\") (hatch edge 0.5) (connect_pads (clearance 0.1)) (min_thickness 0.1)
           (fill yes (thermal_gap 0.2) (thermal_bridge_width 0.2))
           (polygon (pts (xy 0.1 0.1) (xy 7.9 0.1) (xy 7.9 12.8) (xy 0.1 12.8)))
           (filled_polygon (layer \"In1.Cu\") (pts (xy 0.3 0.3) (xy 7.7 0.3) (xy 7.7 12.6) (xy 0.3 12.6)))))"
    );
    let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.1,"min_copper_edge_clearance":0.2,"min_track_width":0.1,"min_hole_clearance":0.2,"min_hole_to_hole":0.254,"min_via_annular_width":0.05,"min_via_diameter":0.2,"min_through_hole_diameter":0.15}}},
        "net_settings":{"classes":[{"name":"Default","clearance":0.1,"track_width":0.1,"via_diameter":0.3,"via_drill":0.15}]}}"#;
    let (pcb, copper) = kicad::parse_board(&text).unwrap();
    Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap())
}

/// The connections of every net that joins two pads or more, but ground: shortest first.
fn lines(board: &Board) -> Vec<plan::Want> {
    plan::wants(&board::connectivity_without_pours(board).airlines).into_iter().filter(|w| board.net_name(w.net) != "GND").collect()
}

/// What the plan left, by net.
fn left(board: &Board, plan: &plan::Plan) -> Vec<String> {
    plan.left.iter().map(|l| board.net_name(l.net).to_string()).collect()
}

/// The first line laid goes down past its neighbours' tips, between the resistor and the
/// capacitor below, and the gap there holds one track. A neighbour then has one way left that
/// the search can find, a via just past that track, and the plan cannot hold a via there: it
/// was left with no way, though moving the first line lets both through. All six are planned.
#[test]
fn a_pin_shut_in_by_its_neighbours_line_has_that_line_moved() {
    let board = corner(&FLASH);
    let mut plan = plan::start(&board);
    plan::add(&board, &mut plan, lines(&board));
    assert_eq!(plan.wants.len(), 7);
    assert!(plan.left.is_empty(), "left: {:?}", left(&board, &plan));
}

/// With each pin's way out settled first, a via at its tip: the LED's pads on the other side
/// stand opposite the tips of four of the pins, and no via may stand there. Each of those has
/// its via at the nearest place there is beside its tip instead; before, its track went
/// wherever a via could stand within reach, across the front of its neighbours, and one of
/// the six was left.
#[test]
fn a_pin_with_no_room_for_a_via_at_its_tip_has_one_as_near_as_may_be() {
    let board = corner(&FLASH);
    let wants = lines(&board);
    let (spots, stubs) = plan::escape(&board, &wants, plan::Fan::Tight);
    let mut plan = plan::start_from(&board, spots);
    plan::add(&board, &mut plan, stubs);
    plan::add(&board, &mut plan, wants);
    assert!(plan.left.is_empty(), "left: {:?}", left(&board, &plan));
}

/// A pin whose only gap out is full of other nets' strands. A way across them was looked for
/// only where the gap had room for one more beside them, so here none was found and the pin's
/// line was left; now the strands that fill a gap are counted as in the way, lifted, and laid
/// again after it, and all six connections are planned.
#[test]
fn a_pin_behind_a_gap_that_others_fill_has_them_moved() {
    let board = corner(&FULL_GAP);
    let mut plan = plan::start(&board);
    plan::add(&board, &mut plan, lines(&board));
    assert!(plan.left.is_empty(), "left: {:?}", left(&board, &plan));
}

/// Ten nets among vias the plan has put in for those laid before: the flash line SD2, from
/// the chip's row of pins to the flash chip, has no way even across other strands, because
/// the vias round the row stand where it would go down, and going across a strand moves no
/// via. Moving those vias outward one at a time, each one's connections laid again with no
/// via as near the row as it stood, gives it one, down an inner layer. All eleven connections
/// are planned.
#[test]
fn a_connection_shut_in_by_vias_has_them_moved_outward_one_at_a_time() {
    let board = corner(&CROWDED);
    let mut plan = plan::start(&board);
    plan::add(&board, &mut plan, lines(&board));
    assert_eq!(plan.wants.len(), 11);
    assert!(plan.left.is_empty(), "left: {:?}", left(&board, &plan));
}

/// On a board made with its vias filled, a pin with a connection that has no way is given a
/// via in itself, and the stubs in that via's way (its own and its neighbours' ways out,
/// settled first) are lifted for good. A connection laid from such a stub's via is then laid
/// again from its pin: before, it stayed as it was, ending in a via that reached nothing,
/// and the drawing trimmed it off as a dead end (the six-layer copy of the owner's
/// parallelogram board, 2026-11-24: a driver pin unconnected in the result with nothing
/// left and nothing undrawn to say so).
#[test]
fn a_connection_from_a_stub_lifted_for_a_via_in_a_pin_is_laid_again() {
    let mut board = corner(&FLASH);
    board.filled_vias = true;
    let wants = lines(&board);
    let (spots, stubs) = plan::escape(&board, &wants, plan::Fan::Tight);
    let mut first = plan::start_from(&board, spots);
    plan::add(&board, &mut first, stubs);
    plan::add(&board, &mut first, wants);
    // Each strand end in a via, with its connection and whether that is a stub.
    let ends = |plan: &plan::Plan| -> Vec<(usize, usize, bool)> {
        plan.sheets
            .iter()
            .flat_map(|s| s.laid().map(move |k| &s.strands[k]))
            .flat_map(|st| [st.from, st.to].into_iter().filter_map(move |e| if let plan::End::Site(k) = e { Some((k, st.connection, plan.wants[st.connection].stub)) } else { None }))
            .collect()
    };
    // The connections laid from a stub's via.
    let before = ends(&first);
    let mut from_stubs: Vec<usize> = before.iter().filter(|e| !e.2 && before.iter().any(|s| s.2 && s.0 == e.0)).map(|e| e.1).collect();
    from_stubs.dedup();
    assert!(!from_stubs.is_empty());
    let mut lifted = 0;
    for &c in &from_stubs {
        // A second connection of the same pin with no way, as when another LED of its net is
        // shut in: its pin is given a via.
        let mut plan = first.clone();
        let twin = plan.wants[c].clone();
        plan.left.push(plan::Left { connection: plan.wants.len(), net: twin.net, from: twin.from, to: twin.to, why: String::new() });
        plan.wants.push(twin);
        if !plan::hole(&board, &mut plan) {
            continue;
        }
        let after = ends(&plan);
        lifted += before.iter().filter(|e| e.2).count() - after.iter().filter(|e| e.2).count();
        // No connection ends in a via nothing else comes to.
        let holes = plan.sheets[0].space.spots.holes.len();
        let alone: Vec<_> = after.iter().filter(|e| !e.2 && e.0 >= holes && after.iter().filter(|o| o.0 == e.0).count() < 2).collect();
        assert!(alone.is_empty(), "{alone:?}");
    }
    assert!(lifted > 0);
}

/// The first plan of the board, as a run makes it, and its drawing.
fn drawn(board: &Board) -> (plan::Plan, wire::Drawing) {
    let mut plan = plan::start(board);
    plan::add(board, &mut plan, lines(board));
    plan::tidy(board, &mut plan);
    let drawing = wire::draw(board, &plan);
    (plan, drawing)
}

/// A wire the drawing finds no path for, because a via of another net stands a few hundredths
/// of a millimetre too near the line it must take: the via is moved that little away from the
/// line, the strands that end in it following, and the wire is drawn. Without the move it is
/// left undrawn, and its connection has to be laid again another way.
#[test]
fn a_wire_stuck_beside_a_via_is_drawn_once_the_via_is_moved_a_little() {
    let board = corner(&BY_A_VIA);
    let (mut plan, drawing) = drawn(&board);
    assert_eq!(drawing.undrawn.len(), 1, "{:?}", drawing.undrawn.iter().map(|u| &u.why).collect::<Vec<_>>());
    let vias: Vec<plan::space::P> = plan.vias.iter().map(|v| v.at).collect();
    let drawing = wire::nudge(&board, &mut plan, drawing);
    assert!(drawing.undrawn.is_empty(), "{:?}", drawing.undrawn.iter().map(|u| &u.why).collect::<Vec<_>>());
    // One via moved, by a twentieth or a tenth of a millimetre, and nothing the checker faults.
    let moved: Vec<f64> = plan.vias.iter().zip(&vias).map(|(v, &was)| plan::space::dist(v.at, was)).filter(|&d| d > 1e-9).collect();
    assert_eq!(moved.len(), 1, "{moved:?}");
    assert!(moved[0] < 0.1 + 1e-9, "{moved:?}");
    let (with, ids) = wire::onto(&board, &plan, &drawing);
    assert!(ids.iter().all(|&id| board::check_item(&with, id).is_empty()));
}

/// A wire with no path because the wires beside it were drawn first and lie, each within what
/// the plan lets it, where this one has its only way: once laying again has not got it drawn,
/// they are taken up, it is drawn, and they are drawn again round it, and no via is moved.
/// Before, only a wire whose first path was faulted against its neighbours had them give way.
#[test]
fn a_wire_with_no_path_is_drawn_before_the_wires_beside_it() {
    let board = corner(&LATE);
    let (mut plan, drawing) = drawn(&board);
    assert_eq!(drawing.undrawn.len(), 1, "{:?}", drawing.undrawn.iter().map(|u| &u.why).collect::<Vec<_>>());
    let vias: Vec<plan::space::P> = plan.vias.iter().map(|v| v.at).collect();
    let drawing = wire::nudge(&board, &mut plan, drawing);
    assert!(drawing.undrawn.is_empty(), "{:?}", drawing.undrawn.iter().map(|u| &u.why).collect::<Vec<_>>());
    assert_eq!(plan.vias.iter().map(|v| v.at).collect::<Vec<_>>(), vias);
    let (with, ids) = wire::onto(&board, &plan, &drawing);
    assert!(ids.iter().all(|&id| board::check_item(&with, id).is_empty()));
}
