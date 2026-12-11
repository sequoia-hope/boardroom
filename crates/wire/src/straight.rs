//! Wires drawn straighter once all are drawn. Each wire is drawn alone, every piece on a line
//! that something holds: an end, or a corner at the nearest the wire may come to it. Where two
//! corners along its way hold it at different distances the wire steps from one line to the
//! other, and where a corner holds it for a short way only it steps out and back: a board
//! full of such wires is full of small sideways steps no person would draw.
//!
//! So, last of all, each wire is gone along and every run of three to [`RUN`] of its pieces
//! looked at. Where the first and the last of a run lie on one line, the run is one straight
//! piece; where they are at 45 degrees to each other, they are drawn on to where they meet
//! and the pieces between go. Either is taken only where
//!
//! - nothing lies between the old pieces and the new: no copper of another net, and none of
//!   the wire's own net that the old pieces did not join;
//! - everything of its net the old pieces joined, the new ones join as firmly;
//! - an end piece of the wire is no shorter for it (it is as long as it is to be clear of its
//!   pad before the wire turns), and no other piece shorter than a wire's pieces may be;
//! - the checker passes the new pieces.
//!
//! The first and last pieces of a run stay on their lines and run the way they ran, so the
//! wire turns as before where it enters the run and where it leaves, and an axis piece and a
//! 45-degree piece between two places are as short a way between them as there is: the wire
//! is never longer for it. One wire made straighter leaves room for the next, so the wires
//! are gone through until none changes, [`ROUNDS`] times at most. The whole is kept only if
//! it leaves no more connections open and no more pads short of spokes than there were.

use std::collections::BTreeSet;

use board::{BBox, Board, Item, ItemId, Kind, Point, Shape};
use plan::space::P;
use plan::Plan;

use crate::convex::{add, cross, dot, len, scale, sub};
use crate::{amiss, onto, Drawing};

/// The most pieces of a wire taken as one run.
const RUN: usize = 6;
/// How many times all the wires are gone through.
const ROUNDS: usize = 6;

fn nm(p: P) -> Point {
    Point::new((p[0] * 1e6).round() as i64, (p[1] * 1e6).round() as i64)
}

fn unit(a: P, b: P) -> Option<P> {
    let d = sub(b, a);
    let l = len(d);
    (l > 1e-9).then(|| scale(d, 1.0 / l))
}

/// What a run of pieces through `pts` (its corners, end to end) may be drawn as instead, the
/// likeliest first: its two ends alone where its first and last pieces lie on one line; its
/// ends and the place its first and last pieces meet where they are at 45 degrees; and where
/// they are square to each other, the two drawn on towards where they meet with the corner
/// between cut at 45 degrees, along the line of a piece of the run that lies that way, or
/// else as near the corner as a cut may be (`cut` from it along each). `least` is the
/// shortest a piece may be. None of them is longer than the run, or has as many bends.
pub fn shorter(pts: &[P], least: f64, cut: f64) -> Vec<Vec<P>> {
    let n = pts.len();
    if n < 4 {
        return Vec::new();
    }
    let (a, b) = (pts[0], pts[n - 1]);
    let (Some(d1), Some(d2)) = (unit(a, pts[1]), unit(pts[n - 2], b)) else { return Vec::new() };
    let (along, turn) = (dot(d1, d2), cross(d1, d2));
    if along > 1.0 - 1e-9 {
        // One line, and the far end further along it.
        return if cross(d1, sub(b, a)).abs() < 1e-6 && dot(d1, sub(b, a)) > 1e-6 { vec![vec![a, b]] } else { Vec::new() };
    }
    // Where the first piece's line meets the last's: how far on from the run's start, and how
    // far short of its end.
    let t1 = cross(sub(b, a), d2) / turn;
    let meet = add(a, scale(d1, t1));
    let t2 = dot(sub(b, meet), d2);
    if (along - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-6 {
        return if t1 >= least - 1e-9 && t2 >= least - 1e-9 { vec![vec![a, meet, b]] } else { Vec::new() };
    }
    if along.abs() > 1e-6 || n < 5 {
        return Vec::new();
    }
    // Square to each other: the corner cut, on the line of each piece between that lies as
    // the cut does, and then as small as a cut may be.
    let was: f64 = pts.windows(2).map(|s| len(sub(s[1], s[0]))).sum();
    let across = scale(add(d1, d2), std::f64::consts::FRAC_1_SQRT_2);
    let mut cuts: Vec<f64> = pts[1..n - 1].windows(2).filter(|s| unit(s[0], s[1]).is_some_and(|d| dot(d, across) > 1.0 - 1e-9)).map(|s| dot(sub(meet, s[0]), d1) - cross(d1, sub(s[0], meet)).abs()).collect();
    cuts.push(cut);
    let mut out: Vec<Vec<P>> = Vec::new();
    for c in cuts {
        let made = vec![a, add(meet, scale(d1, -c)), add(meet, scale(d2, c)), b];
        let length: f64 = made.windows(2).map(|s| len(sub(s[1], s[0]))).sum();
        if c * std::f64::consts::SQRT_2 >= least - 1e-9 && t1 - c >= least - 1e-9 && t2 - c >= least - 1e-9 && length <= was + 1e-9 && !out.contains(&made) {
            out.push(made);
        }
    }
    out
}

/// Whether two pieces cross, or touch other than at an end they share.
fn cross_each_other(a: P, b: P, c: P, d: P) -> bool {
    let side = |p: P, q: P, r: P| cross(sub(q, p), sub(r, p));
    side(a, b, c) * side(a, b, d) < -1e-12 && side(c, d, a) * side(c, d, b) < -1e-12
}

/// A net's track on one layer from end to end, through the places where one wire of it ends
/// and another starts with nothing else there: its corners, and for each piece between two
/// of them its width, mm, the track it is on the board as, and which wire it came from.
#[derive(Debug, Clone)]
pub struct Line {
    pub layer: usize,
    pub net: u32,
    pub pts: Vec<P>,
    pub widths: Vec<f64>,
    pub ids: Vec<ItemId>,
    pub from: Vec<usize>,
    /// Left as it is: drawn as its strand lies, at whatever angles that is.
    pub fixed: bool,
}

/// Lines end to end as one where they meet: two of a net on a layer that end at one place,
/// and nothing else of the net there (a via, a pad, a third track: the two are then not all
/// that meets there, and the place is not theirs to move). Wires of two widths meet so where
/// one was laid narrower to get through, and wires of one where a via between them went.
pub fn joined(work: &Board, mut lines: Vec<Line>) -> Vec<Line> {
    loop {
        let mut ends: std::collections::BTreeMap<(u32, usize, Point), Vec<(usize, bool)>> = Default::default();
        for (k, l) in lines.iter().enumerate().filter(|(_, l)| !l.fixed && l.pts.len() >= 2) {
            ends.entry((l.net, l.layer, nm(l.pts[0]))).or_default().push((k, true));
            ends.entry((l.net, l.layer, nm(l.pts[l.pts.len() - 1]))).or_default().push((k, false));
        }
        let pair = ends.into_iter().find_map(|((net, layer, at), here)| {
            let [(a, a_first), (b, b_first)] = here[..] else { return None };
            if a == b {
                return None;
            }
            let theirs = [if a_first { lines[a].ids[0] } else { lines[a].ids[lines[a].ids.len() - 1] }, if b_first { lines[b].ids[0] } else { lines[b].ids[lines[b].ids.len() - 1] }];
            let alone = work.near(layer, BBox::of([at])).into_iter().all(|id| theirs.contains(&id) || !work.item(id).is_some_and(|it| it.net == net && it.is_copper() && !it.refilled() && it.shape.contains(at)));
            alone.then_some((a, a_first, b, b_first))
        });
        let Some((a, a_first, b, b_first)) = pair else { return lines };
        // The first to its end at the place, the second on from there.
        let turned = |l: &Line| Line { pts: l.pts.iter().rev().copied().collect(), widths: l.widths.iter().rev().copied().collect(), ids: l.ids.iter().rev().copied().collect(), from: l.from.iter().rev().copied().collect(), ..l.clone() };
        let mut one = if a_first { turned(&lines[a]) } else { lines[a].clone() };
        let other = if b_first { lines[b].clone() } else { turned(&lines[b]) };
        one.pts.extend(other.pts[1..].iter().copied());
        one.widths.extend(other.widths);
        one.ids.extend(other.ids);
        one.from.extend(other.from);
        lines[a] = one;
        lines.remove(b);
    }
}

/// `drawing` with its wires drawn straighter (see the module), and how many runs were. Where
/// all of them together leave a connection more open or a pad more short of spokes (a track
/// moved across a pour can cut a piece of it off), as many of them as do not, in the order
/// they are made ([`holding`]).
pub fn straight(board: &Board, plan: &Plan, drawing: &Drawing) -> (Drawing, usize) {
    passed(board, plan, drawing, &on)
}

/// `drawing` with `pass` made over its wires as lines on the board, and how many changes that
/// made; where all of them together leave a connection more open or a pad more short of
/// spokes, as many of them as do not, in the order they are made ([`holding`]).
pub(crate) fn passed(board: &Board, plan: &Plan, drawing: &Drawing, pass: &dyn Fn(&mut Board, &mut [Line], usize) -> usize) -> (Drawing, usize) {
    let made = |most: usize| -> (Drawing, usize) {
        let (mut work, new) = onto(board, plan, drawing);
        // `onto` puts in each wire's pieces in order before anything else.
        let mut lines: Vec<Line> = Vec::with_capacity(drawing.wires.len());
        let mut at = 0;
        for (k, w) in drawing.wires.iter().enumerate() {
            let n = w.pts.len().saturating_sub(1);
            lines.push(Line { layer: w.layer, net: w.net, pts: w.pts.clone(), widths: vec![w.width; n], ids: new[at..at + n].to_vec(), from: vec![k; n], fixed: w.as_planned });
            at += n;
        }
        let mut lines = joined(&work, lines);
        let done = pass(&mut work, &mut lines, most);
        // Wires again: each stretch of a line that is of one wire's width, as that wire.
        let mut wires = Vec::new();
        for l in &lines {
            let mut i = 0;
            while i < l.widths.len() {
                let j = (i..l.widths.len()).find(|&j| l.widths[j] != l.widths[i]).unwrap_or(l.widths.len());
                wires.push(crate::Wire { pts: l.pts[i..=j].to_vec(), width: l.widths[i], ..drawing.wires[l.from[i]].clone() });
                i = j;
            }
        }
        (Drawing { wires, ..drawing.clone() }, done)
    };
    let (all, done) = made(usize::MAX);
    if done == 0 {
        return (drawing.clone(), 0);
    }
    let was = amiss(board, plan, drawing);
    let holds = |made: &Drawing| {
        let now = amiss(board, plan, made);
        now.0 <= was.0 && now.1 <= was.1
    };
    if holds(&all) {
        return (all, done);
    }
    match holding(done, &|most| holds(&made(most).0)) {
        0 => (drawing.clone(), 0),
        most => made(most),
    }
}

/// The most runs, of `done` that together do harm, that `holds` says do none when only so
/// many are made: found by halving, so not surely the most there is, but surely harmless.
pub fn holding(done: usize, holds: &dyn Fn(usize) -> bool) -> usize {
    let (mut good, mut bad) = (0, done);
    while bad - good > 1 {
        let mid = good + (bad - good) / 2;
        if holds(mid) {
            good = mid;
        } else {
            bad = mid;
        }
    }
    good
}

/// The lines on `work` drawn straighter there (see the module), each left as it then lies.
/// How many runs were drawn as fewer pieces: no more than `most`, and the same ones in the
/// same order however often it is asked. Whether that opens a connection through a pour is
/// for whoever asks to see to ([`holding`]).
pub fn on(work: &mut Board, lines: &mut [Line], most: usize) -> usize {
    let mut done = 0;
    for _ in 0..ROUNDS {
        let before = done;
        for l in 0..lines.len() {
            if lines[l].fixed {
                continue;
            }
            // Along it from its start; after a run is drawn as fewer pieces, back far enough to
            // take in the runs the new pieces are part of.
            let mut i = 0;
            while i + 3 <= lines[l].pts.len().saturating_sub(1) && done < most {
                let pieces = lines[l].pts.len() - 1;
                if (3..=RUN.min(pieces - i)).rev().any(|n| run(work, lines, l, i, n)) {
                    done += 1;
                    i = i.saturating_sub(RUN);
                } else {
                    i += 1;
                }
            }
        }
        if done == before {
            break;
        }
    }
    done
}

/// Tries the `n` pieces of line `l` from piece `i` as fewer ([`shorter`]): whether they were
/// drawn so, on `work`, the board with every wire on it.
fn run(work: &mut Board, lines: &mut [Line], l: usize, i: usize, n: usize) -> bool {
    let old: Vec<P> = lines[l].pts[i..=i + n].to_vec();
    let narrow = lines[l].widths[i..i + n].iter().copied().fold(f64::MAX, f64::min);
    shorter(&old, narrow / 2.0, narrow).into_iter().any(|new| put(work, &mut lines[l], i, &old, new))
}

/// Draws `new` in place of the pieces of `line` through `old`, which start at its piece `i`,
/// if all that is asked of it holds (see the module): whether it was drawn. The first new
/// piece is as wide as the first old one and the last as the last; a piece between them, or
/// one that stands for both, as the narrower of the two.
pub(crate) fn put(work: &mut Board, line: &mut Line, i: usize, old: &[P], new: Vec<P>) -> bool {
    let n = old.len() - 1;
    let pieces = line.pts.len() - 1;
    let (layer, net) = (line.layer, line.net);
    let (first, last) = (line.widths[i], line.widths[i + n - 1]);
    let widths: Vec<f64> = (0..new.len() - 1).map(|k| if new.len() == 2 || (k > 0 && k + 2 < new.len()) { first.min(last) } else if k == 0 { first } else { last }).collect();
    // An end of the wire that stands in a pad is clear of the pad before the wire turns, if
    // it was: a wire leaves a pad along its length, and turns beside it only where it must.
    let turns_in_pad = |work: &Board, end: P, turn: P| {
        work.near(layer, BBox::of([nm(end)])).into_iter().filter_map(|id| work.item(id)).any(|it| matches!(it.kind, Kind::Pad { .. }) && it.net == net && it.shape.contains(nm(end)) && it.shape.contains(nm(turn)))
    };
    if (i == 0 && turns_in_pad(work, old[0], new[1]) && !turns_in_pad(work, old[0], old[1])) || (i + n == pieces && turns_in_pad(work, old[n], new[new.len() - 2]) && !turns_in_pad(work, old[n], old[n - 1])) {
        return false;
    }
    // The new pieces cross none of the old: what lies between the two is then one plain shape.
    for k in 1..n.saturating_sub(1) {
        if new.windows(2).any(|s| cross_each_other(s[0], s[1], old[k], old[k + 1])) {
            return false;
        }
    }
    let own: BTreeSet<ItemId> = line.ids.iter().copied().collect();
    let run_ids: Vec<ItemId> = line.ids[i..i + n].to_vec();
    // What of its net the old pieces join, the rest of the line aside.
    let joins = |work: &Board, pieces: &[ItemId]| -> BTreeSet<ItemId> {
        let mut out = BTreeSet::new();
        for &id in pieces {
            let Some(bb) = work.bbox(id) else { continue };
            for other in work.near(layer, bb) {
                if !own.contains(&other) && !pieces.contains(&other) && work.item(other).is_some_and(|o| o.net == net && o.is_copper()) && board::firmly_joined(work, id, other) {
                    out.insert(other);
                }
            }
        }
        out
    };
    let held = joins(work, &run_ids);
    // Nothing between the old pieces and the new but what the old ones join.
    let between: Vec<Point> = old.iter().copied().chain(new[1..new.len() - 1].iter().rev().copied()).map(nm).collect();
    let area = Shape::Polygon(between.clone());
    for other in work.near(layer, BBox::of(between.iter().copied())) {
        let Some(o) = work.item(other) else { continue };
        if own.contains(&other) || held.contains(&other) || !o.is_copper() || o.refilled() {
            continue;
        }
        if area.gap_within(&o.shape, 0.0) == 0.0 {
            return false;
        }
    }
    // The new pieces in place of the old, if the checker passes them and they join all the
    // old ones did.
    let taken: Vec<(ItemId, Item)> = run_ids.iter().filter_map(|&id| work.remove(id).map(|it| (id, it))).collect();
    let laid: Vec<ItemId> = new.windows(2).zip(&widths).map(|(s, w)| work.insert(Item { kind: Kind::Track, net, layers: 1 << layer, shape: Shape::Capsule { a: nm(s[0]), b: nm(s[1]), r: (w * 1e6 / 2.0).round() as i64 }, hole: None, locked: false, span: None })).collect();
    let good = laid.iter().all(|&id| board::check_item(work, id).is_empty()) && {
        let now = joins(work, &laid);
        held.iter().all(|h| now.contains(h))
    };
    if !good {
        for id in laid {
            work.remove(id);
        }
        for (id, it) in taken {
            work.restore(id, it);
        }
        return false;
    }
    let source = line.from[i];
    line.pts.splice(i..=i + n, new);
    line.from.splice(i..i + n, vec![source; laid.len()]);
    line.widths.splice(i..i + n, widths);
    line.ids.splice(i..i + n, laid);
    true
}
