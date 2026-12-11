//! Wires moved apart once all are drawn. Each wire is drawn alone and as short as it can be,
//! so where it runs beside another it runs at the nearest the rules let it, however much
//! room there is on its other side. A person spaces them: beside another net's copper a
//! track keeps about twice the least clearance where it can (the designers of the test set,
//! 2026-12-10: the nearest quarter of their side-by-side track is at twice the clearance or
//! more on the middle board, ours at the clearance itself).
//!
//! So each piece of a wire between two bends that lies nearer other nets' copper than
//! [`ROOM`] times its clearance is slid sideways, away from the side it is nearer on: as far
//! as it lacks, and no farther than half way to what lies on its other side, so that between
//! two it comes to the middle. Its two neighbours along the wire grow or shrink to meet it,
//! and no bend is added or turned. A piece is left where it is if
//!
//! - it runs into a pad of its own net: where a wire meets its pad stays;
//! - the slide would leave a pour that passes on the far side too little to pass by (its
//!   clearance either side and its least width): a track slid across a neck of pour cuts
//!   off what lies beyond, and a pad there is left short of spokes;
//! - [`straight::put`] refuses it: something between the old pieces and the new, a joint
//!   lost, an end piece shorter, or the checker not content.
//!
//! The whole is kept, like the straightening, only as far as it leaves no more connections
//! open and no more pads short of spokes; and the wires are straightened again after it,
//! one moved aside having left its neighbour a step for nothing.
//!
//! The test set, 2026-12-10 (243 boards, KiCad both sides): no board differs in what is
//! open or in KiCad's errors; track 0.4% longer; the gap at the nearest quarter of
//! side-by-side track 0.30 mm on the middle board against 0.20 (designers 0.51); track
//! packed at the clearance 12.4% against 16.3% (designers 12.6%); small sideways steps
//! 1,809 against 2,086 (designers 1,360), fewer on 91 boards and more on 22. (A first
//! version without the pour rule left one pad of klangorium short of a spoke.)

use board::{BBox, Board, Kind, Point, Shape};
use plan::space::P;
use plan::Plan;

use crate::convex::{add, cross, dot, len, scale, sub};
use crate::straight::{passed, put, Line};
use crate::Drawing;

/// How many times the least clearance a piece is given where there is room.
pub const ROOM: f64 = 2.0;
/// A slide that gains less than this, mm, is not worth making.
const GAIN: f64 = 0.02;
/// What is left over and above what a pour needs to pass, mm.
const PASS: f64 = 0.05;
/// How many times all the wires are gone through: one moved makes room for the next.
const ROUNDS: usize = 8;

fn nm(p: P) -> Point {
    Point::new((p[0] * 1e6).round() as i64, (p[1] * 1e6).round() as i64)
}

/// `drawing` with its wires moved apart (see the module), and how many pieces were.
pub fn spread(board: &Board, plan: &Plan, drawing: &Drawing) -> (Drawing, usize) {
    passed(board, plan, drawing, &on)
}

/// The lines on `work` moved apart there: how many slides were made, no more than `most`.
pub fn on(work: &mut Board, lines: &mut [Line], most: usize) -> usize {
    let mut done = 0;
    for _ in 0..ROUNDS {
        let before = done;
        for line in lines.iter_mut().filter(|l| !l.fixed) {
            let mut k = 1;
            while k + 2 < line.pts.len() && done < most {
                if slid(work, line, k) {
                    done += 1;
                }
                k += 1;
            }
        }
        if done == before {
            break;
        }
    }
    done
}

/// Where the line through `a` along `u` meets the line through `b` along `v`: none where
/// they run the same way.
fn meet(a: P, u: P, b: P, v: P) -> Option<P> {
    let den = cross(u, v);
    (den.abs() > 1e-9).then(|| add(a, scale(u, cross(sub(b, a), v) / den)))
}

/// Slides piece `k` of `line` (not its first or last) sideways to where it is farthest from
/// other nets' copper, if that is farther than it is: whether it was moved.
fn slid(work: &mut Board, line: &mut Line, k: usize) -> bool {
    let (p, a, b, q) = (line.pts[k - 1], line.pts[k], line.pts[k + 1], line.pts[k + 2]);
    let along = sub(b, a);
    let l = len(along);
    if l < 1e-6 {
        return false;
    }
    let u = scale(along, 1.0 / l);
    let n = [-u[1], u[0]];
    let (layer, net, width) = (line.layer, line.net, line.widths[k]);
    let r = (width * 1e6 / 2.0).round() as i64;
    // The clearance asked of it against each thing is the checker's affair; what it is given
    // room by is the board's least for its net against any other.
    let clear = work.clearance(net, net) as f64 / 1e6;
    let want = ROOM * clear;
    let shape = Shape::Capsule { a: nm(a), b: nm(b), r };
    // Where it lies in another net's pour, what that pour needs between it and the next
    // copper to pass between them: its clearance either side and its least width.
    let mid = nm(scale(add(a, b), 0.5));
    let pass = work.zone_areas.iter().filter(|z| z.net != net && z.layers & (1 << layer) != 0 && z.covers(mid)).map(|z| 2.0 * (z.clearance as f64 / 1e6).max(clear) + z.min_thickness as f64 / 1e6 + PASS).fold(0.0, f64::max);
    let reach = want.max(pass) + want;
    // It runs into a pad of its own net: where it meets the pad stays.
    let bb = BBox::of([Point::new(nm(a).x.min(nm(b).x) - r, nm(a).y.min(nm(b).y) - r), Point::new(nm(a).x.max(nm(b).x) + r, nm(a).y.max(nm(b).y) + r)]);
    if work.near(layer, bb).into_iter().filter_map(|id| work.item(id)).any(|o| o.net == net && matches!(o.kind, Kind::Pad { .. }) && shape.gap_within(&o.shape, 0.0) == 0.0) {
        return false;
    }
    // How near other nets' copper lies on one side of it (1 its left, -1 its right), mm: no
    // more than `reach`.
    let beside = |work: &Board, side: f64| -> f64 {
        let off = |p: P, by: f64| nm(add(p, scale(n, side * by)));
        let strip = [off(a, 0.0), off(b, 0.0), off(b, width / 2.0 + reach), off(a, width / 2.0 + reach)];
        let area = Shape::Polygon(strip.to_vec());
        let mut least = reach;
        for id in work.near(layer, BBox::of(strip)) {
            let Some(o) = work.item(id) else { continue };
            if o.net == net || !o.is_copper() || o.refilled() || area.gap_within(&o.shape, 0.0) > 0.0 {
                continue;
            }
            least = least.min(shape.gap_within(&o.shape, reach * 1e6) / 1e6);
        }
        least
    };
    let (left, right) = (beside(work, 1.0), beside(work, -1.0));
    let (tight, far, away) = if left <= right { (left, right, -1.0) } else { (right, left, 1.0) };
    if tight >= want - GAIN {
        return false;
    }
    // Away from the nearer side: as far as it lacks, no farther than half way to what is on
    // the other, and not so far that a pour which passes on that side no longer does.
    let mut by = (want - tight).min((far - tight) / 2.0);
    if pass > 0.0 && far >= pass - 1e-6 {
        by = by.min((far - pass).max(0.0));
    }
    if by < GAIN {
        return false;
    }
    let d = away * by;
    let at = add(a, scale(n, d));
    let (Some(a2), Some(b2)) = (meet(at, u, p, sub(a, p)), meet(at, u, q, sub(b, q))) else { return false };
    // Its neighbours run as they ran and the piece itself too, none shorter than a piece may
    // be, and an end piece of the wire no shorter than it was.
    let least = width / 2.0;
    let pieces = line.pts.len() - 1;
    let kept = |from: P, to: P, was_from: P, was_to: P, end: bool| {
        let (new, old) = (sub(to, from), sub(was_to, was_from));
        dot(new, old) > 0.0 && len(new) >= least && (!end || len(new) >= len(old) - 1e-9)
    };
    if !kept(p, a2, p, a, k == 1) || !kept(b2, q, b, q, k + 2 == pieces) || !kept(a2, b2, a, b, false) {
        return false;
    }
    put(work, line, k - 1, &[p, a, b, q], vec![p, a2, b2, q])
}
