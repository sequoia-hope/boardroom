//! Copper as a drawing of the plan (docs/one-system-spec.md): each strand of [`plan::Plan`] as
//! the track with fewest bends, in 0/45/90, that passes every corner beside the strand's gaps
//! on the side the plan passes it. A prototype.
//!
//! Each wire is drawn alone, from the plan and nothing else. From every corner it keeps the
//! corner's own distance and the room of the strands the plan has between the two, whether
//! those are drawn yet or not, and each of its pieces lies as near some corner as that allows
//! ([`chain`]). Each wire is then put to the exact checker; one it faults is not kept, and its
//! connection is laid again another way ([`route`]). Where the first path found for a wire is
//! faulted only against wires drawn before it, those are drawn again round it, if they can
//! be ([`give_way`]). Two of the ways a board is routed ([`WAYS`]) go further: a wire that
//! finds no path at all is drawn before the wires beside it in its gaps, and those again
//! round it; and one still not drawn when its connection has been laid again as often as it
//! may be has the vias at the gap it stuck in moved a little away from its line, one at a
//! time, the strands that end in them following ([`nudged`]).
//!
//! A net with a pour is left to its pour: [`route`] plans and draws the other nets, fills the
//! pours round them ([`board::Pours`]) and plans only what the pours leave apart, and again
//! what they leave apart once that is drawn: a connection that ended at a via in pour which
//! later wires cut off is laid again, the second time all the way to the pad. A pad the
//! wires leave fewer thermal spokes than the rules ask, because they shut in the pour a spoke
//! of it ends in ([`board::Pours::starved`]), is given a spoke drawn by hand ([`Tie`]), or
//! that pour a via down to the net's pour on another layer ([`Stitch`]), or those wires are
//! laid another way ([`shutting`]).
//!
//! Last of all, copper a net has no need of is taken out ([`spare`]): a wire is drawn from pad
//! to pad knowing nothing of the copper its net has already, and where it joins that copper a
//! second time one of the two ways round is spare. Where several wires of a net meet on a
//! layer through vias of their own and leave all on one other layer, they are joined on that
//! layer instead and the vias go ([`hops`]).

pub mod chain;
pub mod convex;
pub mod draw;
pub mod hops;
pub mod loose;
pub mod polar;
pub mod redraw;
pub mod spare;
pub mod spread;
pub mod straight;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use board::{Board, Item, ItemId, Kind, Shape};
use plan::space::{What, P};
use plan::{End, Plan, Sheet};
use serde::Serialize;

use chain::{Corner, Course, Gap, Stage, Wall};
use convex::{dot, left, sub};

/// A strand as copper: one track through `pts`.
#[derive(Debug, Clone, Serialize)]
pub struct Wire {
    pub layer: usize,
    pub strand: usize,
    pub net: u32,
    /// mm.
    pub width: f64,
    pub pts: Vec<P>,
    /// Drawn as the strand lies in the plan, at whatever angles that is, because no path in
    /// 0/45/90 was found for it.
    pub as_planned: bool,
}

/// A strand the drawing found no path for.
#[derive(Debug, Clone, Serialize)]
pub struct Undrawn {
    pub layer: usize,
    pub strand: usize,
    pub net: u32,
    pub why: String,
    /// The path the checker refused, when one was found.
    pub refused: Vec<P>,
    /// The gap of its course where it went wrong, by its two corners: the one the search for
    /// a path did not get across, or the one nearest what the checker faulted it against.
    pub gap: Option<[P; 2]>,
}

/// A track from a pad's middle straight across the gap its pour leaves round it, into the
/// pour: a spoke drawn by hand, where the pour's own leave the pad too few.
#[derive(Debug, Clone, Serialize)]
pub struct Tie {
    pub layer: usize,
    pub net: u32,
    /// mm.
    pub width: f64,
    pub pts: [P; 2],
}

/// A via that joins two pieces of a net's pour on two layers: one standing in a piece that
/// joins nothing but one pad, so that the pad's spokes into it lead somewhere ([`stitch`]),
/// or one where the two sides of a connection the pours leave open lie over each other
/// ([`stitched`]).
#[derive(Debug, Clone, Serialize)]
pub struct Stitch {
    pub net: u32,
    /// mm.
    pub at: P,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Drawing {
    pub wires: Vec<Wire>,
    pub undrawn: Vec<Undrawn>,
    pub ties: Vec<Tie>,
    pub stitches: Vec<Stitch>,
    /// Lengths of wire taken out again: each was one of two ways between the same two places
    /// of its net's copper, and the other is kept ([`spare`]).
    pub spare: Vec<Wire>,
}

fn nm(p: P) -> board::Point {
    board::Point::new((p[0] * 1e6).round() as i64, (p[1] * 1e6).round() as i64)
}

/// The triangle two edges are both sides of.
fn shared(sheet: &Sheet, e: usize, f: usize) -> Option<usize> {
    sheet.space.edges[e].t.iter().flatten().copied().find(|t| sheet.space.edges[f].t.contains(&Some(*t)))
}

/// The course of strand `s`: its ends, the gaps it crosses with where it may cross each, the
/// corners beside them with how near it may come to each, and the sides of obstacles it runs
/// along.
pub fn course(board: &Board, sheet: &Sheet, s: usize) -> Option<Course> {
    let space = &sheet.space;
    let strand = &sheet.strands[s];
    let c = &strand.crossings;
    let end = |e: End| space.ends.get(&e).copied();
    let (from, to) = (end(strand.from)?, end(strand.to)?);
    let own = |v: usize| space.vert_of[v] == Some(from) || space.vert_of[v] == Some(to);
    let same = |v: usize| space.vert_of[v].is_some_and(|o| space.obstacles[o].net == strand.net && strand.net != 0);
    let tris: Vec<Option<usize>> = (0..c.len().saturating_sub(1)).map(|i| shared(sheet, c[i], c[i + 1])).collect();
    // A gap with a corner on the pad the wire ends on is not one the wire is held to: which
    // side of its own pad's corner it passes is all the same. Those round each end go; the
    // gaps between are crossed in order.
    let gaps = c.len().saturating_sub(2);
    let beside = |k: usize, o: usize| space.edges[c[k]].v.iter().any(|&v| space.vert_of[v] == Some(o));
    let lead = (1..=gaps).take_while(|&k| beside(k, from)).count();
    let trail = (lead + 1..=gaps).rev().take_while(|&k| beside(k, to)).count();
    let last = gaps - trail;
    // The stage a wire is in once it is past crossing `k` of the strand.
    let stage = |k: usize| k.clamp(lead, last) - lead;
    let places = sheet.places(board);
    let mut stages: Vec<Stage> = vec![Stage::default(); last - lead + 1];
    let mut held: Vec<Gap> = Vec::new();
    let mut corners: HashMap<usize, Corner> = HashMap::new();
    let mut holds: HashMap<usize, Corner> = HashMap::new();
    let mut fronts: Vec<chain::Front> = Vec::new();
    for k in 1..=gaps {
        let edge = &space.edges[c[k]];
        let ends = edge.v.map(|v| space.verts[v]);
        let (lo, hi) = sheet.room(board, s, k)?;
        // Across the gap, into the triangle after it.
        let apex = space.tris[tris[k]?].v.iter().copied().find(|v| !edge.v.contains(v))?;
        let mut forward = left(sub(ends[1], ends[0]));
        if dot(forward, sub(space.verts[apex], ends[0])) < 0.0 {
            forward = [-forward[0], -forward[1]];
        }
        if k > lead && k <= last {
            held.push(Gap { ends, lo, hi, forward, mid: sheet.point(c[k], places[s][k]) });
        }
        for (i, r) in [(0, lo * edge.len), (1, (1.0 - hi) * edge.len)] {
            let v = edge.v[i];
            let side = dot(left(forward), sub(ends[i], ends[1 - i])) > 0.0;
            let corner = Corner { at: ends[i], r, left: side };
            // Copper of the wire's own net is nothing to keep from: a corner of its own pad
            // only holds a line, at what the strands between leave.
            if own(v) || (same(v) && r <= strand.width / 2.0 + 1e-9) {
                holds.entry(v).or_insert(corner).r = r.max(holds.get(&v).map_or(0.0, |h| h.r));
                continue;
            }
            corners.entry(v).or_insert(corner).r = r.max(corners.get(&v).map_or(0.0, |h| h.r));
            let along = sub(ends[1 - i], ends[i]);
            fronts.push(chain::Front { at: ends[i], r, along: [along[0] / edge.len.max(1e-12), along[1] / edge.len.max(1e-12)] });
            // Held from it on both sides of the gap.
            for m in [stage(k - 1), stage(k)] {
                stages[m].corners.push(corner);
            }
        }
    }
    // The sides of obstacles round the triangles the strand passes through. The corner just
    // beyond a triangle's third side is on the side of the wire that side's corners are on.
    let near = |v: usize| space.keep(board, v, strand.net) + strand.width / 2.0;
    for (m, t) in tris.iter().enumerate() {
        let Some(t) = *t else { continue };
        for x in space.tris[t].e {
            let edge = &space.edges[x];
            let r = |v: usize| corners.get(&v).map_or(near(v), |c| c.r);
            if !space.gap(x) {
                if !own(edge.v[0]) && !same(edge.v[0]) {
                    // The lesser of its corners' distances: each corner holds the wire to its own.
                    stages[stage(m)].walls.push(Wall { a: space.verts[edge.v[0]], b: space.verts[edge.v[1]], r: r(edge.v[0]).min(r(edge.v[1])) });
                }
                continue;
            }
            if x == c[m] || x == c[m + 1] {
                continue;
            }
            let Some(beyond) = edge.t.iter().flatten().copied().find(|&y| y != t && space.free(y)) else { continue };
            let Some(apex) = space.tris[beyond].v.iter().copied().find(|v| !edge.v.contains(v)) else { continue };
            let sides: Vec<bool> = edge.v.iter().filter_map(|v| corners.get(v).map(|c| c.left)).collect();
            if let Some(&side) = sides.first()
                && sides.iter().all(|&x| x == side)
                && !own(apex)
                && !same(apex)
                && !corners.contains_key(&apex)
            {
                stages[stage(m)].corners.push(Corner { at: space.verts[apex], r: near(apex), left: side });
            }
        }
    }
    // A bend may be anywhere in the box round the course, and a little way out of it: what
    // holds a wire is the corners it passes, not the triangles its strand was planned through.
    let (a, b) = (space.obstacles[from].centre, space.obstacles[to].centre);
    let (mut lo, mut hi) = (a, a);
    for p in corners.values().map(|c| c.at).chain([b]).chain(tris.iter().flatten().flat_map(|&t| space.tris[t].v.map(|v| space.verts[v]))) {
        for i in 0..2 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    let (lo, hi) = ([lo[0] - OUT, lo[1] - OUT], [hi[0] + OUT, hi[1] + OUT]);
    // The sides of the board's edge that come within reach of that box: an outline with its
    // cut-outs may have a thousand, and a wire is tried against each wall it is given.
    let mut walls = Vec::new();
    for o in space.obstacles.iter().filter(|o| o.what == What::Edge) {
        // A little over: a round cut-out is in the outline as chords, each a hair inside the
        // curve the checker measures from.
        let r = board.rules.min_copper_edge_clearance * 1e3 + strand.width / 2.0 + 0.02;
        let reaches = |a: P, b: P| (0..2).all(|i| a[i].min(b[i]) - r <= hi[i] && a[i].max(b[i]) + r >= lo[i]);
        walls.extend((0..o.poly.len()).map(|i| (o.poly[i], o.poly[(i + 1) % o.poly.len()])).filter(|&(a, b)| reaches(a, b)).map(|(a, b)| Wall { a, b, r }));
    }
    let within = vec![[lo, [hi[0], lo[1]], hi], [lo, hi, [lo[0], hi[1]]]];
    // A pad at least half as long again as it is wide is left, and come to, along its length.
    // (Tried 2026-11-13: by the side the plan has the strand cross, a long side straight out.
    // Every wire of the synthetic buses then left its pad by a hook out of the pad's side.)
    let along = |o: usize| -> Vec<usize> {
        let poly = &space.obstacles[o].poly;
        if poly.len() != 4 || space.obstacles[o].reach > 0.0 {
            return Vec::new();
        }
        let side = |i: usize| sub(poly[(i + 1) % 4], poly[i]);
        let (p, q) = (side(0), side(1));
        let (lp, lq) = (dot(p, p).sqrt(), dot(q, q).sqrt());
        let long = if lp >= 1.5 * lq { p } else if lq >= 1.5 * lp { q } else { return Vec::new() };
        let turn = long[1].atan2(long[0]) / std::f64::consts::FRAC_PI_4;
        if (turn - turn.round()).abs() > 1e-6 {
            return Vec::new();
        }
        let d = turn.round().rem_euclid(8.0) as usize;
        vec![d, (d + 4) % 8]
    };
    // As far as the pad's end, before it turns.
    let stub = |o: usize| {
        let poly = &space.obstacles[o].poly;
        (0..poly.len()).map(|i| dot(sub(poly[(i + 1) % poly.len()], poly[i]), sub(poly[(i + 1) % poly.len()], poly[i])).sqrt()).fold(0.0, f64::max) / 2.0
    };
    // The way a four-sided pad's longer side runs.
    let sides = |o: usize| -> Option<(P, bool)> {
        let poly = &space.obstacles[o].poly;
        if poly.len() != 4 || space.obstacles[o].reach > 0.0 {
            return None;
        }
        let (p, q) = (sub(poly[1], poly[0]), sub(poly[2], poly[1]));
        let (lp, lq) = (dot(p, p).sqrt(), dot(q, q).sqrt());
        let (long, l) = if lp >= lq { (p, lp) } else { (q, lq) };
        (l > 0.0).then(|| ([long[0] / l, long[1] / l], lp >= 1.5 * lq || lq >= 1.5 * lp))
    };
    // The pads beside its gaps, and at its ends, that are turned from the eight directions,
    // each with those of its corners the wire passes; pads turned alike together.
    let mut turned: Vec<chain::Turned> = Vec::new();
    let mut passed: Vec<(usize, usize)> = corners.keys().chain(holds.keys()).filter_map(|&v| space.vert_of[v].map(|o| (o, v))).collect();
    passed.sort_unstable();
    for (o, v) in passed {
        let pad = &space.obstacles[o];
        if pad.what != What::Pad || pad.poly.len() != 4 {
            continue;
        }
        let side = sub(pad.poly[1], pad.poly[0]);
        // Its angle past the nearest of the eight below it.
        let turn = side[1].atan2(side[0]).rem_euclid(std::f64::consts::FRAC_PI_4);
        let apart = |a: f64, b: f64| (a - b).abs().min(std::f64::consts::FRAC_PI_4 - (a - b).abs());
        if apart(turn, 0.0) <= chain::TURNED {
            continue;
        }
        match turned.iter_mut().find(|f| apart(f.turn, turn) < 0.0175) {
            Some(alike) => alike.corners.push(space.verts[v]),
            None => turned.push(chain::Turned { turn, corners: vec![space.verts[v]] }),
        }
    }
    // An end of the wire that stands in such room has it for its own.
    fronts.retain(|f| [a, b].iter().all(|&p| dot(sub(p, f.at), sub(p, f.at)).sqrt() >= f.r || dot(sub(p, f.at), f.along) < 0.0));
    Some(Course {
        a,
        b,
        gaps: held,
        stages,
        corners: Vec::new(),
        holds: {
            // In the corners' order, not a hash map's: the lines a wire may take are tried in
            // the order they are given, and two runs must draw the same wire.
            let mut holds: Vec<(usize, Corner)> = holds.into_iter().collect();
            holds.sort_by_key(|h| h.0);
            holds.into_iter().map(|h| h.1).collect()
        },
        fronts,
        beside: Vec::new(),
        walls,
        within,
        out: along(from),
        into: along(to),
        stub: [stub(from), stub(to)],
        least: strand.width / 2.0,
        frame: 0.0,
        along: Vec::new(),
        turned,
        sides: [sides(from), sides(to)],
    })
}

/// Copper that is no obstacle of the plan, for the wire of strand `s` to keep `r` from: its
/// corners and sides, on the side of the wire most of it lies on as the strand lies in the
/// plan. The spoke that joins a pad to its pour is such: wires may cut some of a pad's
/// spokes, and the checker faults the one that cuts too many.
fn learn_shape(board: &Board, sheet: &Sheet, s: usize, shape: &Shape, r: f64, course: &mut Course) -> bool {
    let poly = plan::space::outline(shape);
    if poly.len() < 2 || course.walls.iter().any(|w| w.a == poly[0] && w.b == poly[1]) {
        return false;
    }
    let strand = &sheet.strands[s];
    let places = sheet.places(board);
    let line: Vec<P> = std::iter::once(course.a).chain(strand.crossings.iter().enumerate().map(|(k, &e)| sheet.point(e, places[s][k]))).chain([course.b]).collect();
    let side_of = |at: P| line.windows(2).min_by(|x, y| chain::point_segment(at, x[0], x[1]).total_cmp(&chain::point_segment(at, y[0], y[1]))).is_some_and(|w| convex::cross(sub(w[1], w[0]), sub(at, w[0])) > 0.0);
    let side = poly.iter().filter(|&&p| side_of(p)).count() * 2 > poly.len();
    course.corners.extend(poly.iter().map(|&at| Corner { at, r, left: side }));
    course.walls.extend((0..poly.len()).map(|i| Wall { a: poly[i], b: poly[(i + 1) % poly.len()], r }));
    true
}

/// How a wire already drawn lies to the wire of strand `s`: which side of the new wire it is
/// on, as the plan has the two strands in a gap they both cross (or, with no such gap, the
/// side most of it lies on), and how near the middles of the two may be: the two wires' and
/// the room of the strands the plan has between them. None for a wire of the same net.
fn neighbour(board: &Board, sheet: &Sheet, s: usize, course: &Course, other: &Wire, need: bool) -> Option<(bool, f64)> {
    let space = &sheet.space;
    let (me, it) = (&sheet.strands[s], &sheet.strands[other.strand]);
    if me.net == it.net {
        return None;
    }
    let clear = |a: u32, b: u32| if a == b { 0.0 } else { board.clearance(a, b) as f64 / 1e6 };
    // A gap both cross: which of its corners the other is towards, and what lies between.
    let shared = me.crossings.iter().enumerate().skip(1).find_map(|(k, &e)| {
        let on = &sheet.on[e];
        let mine = on.iter().position(|&x| x == (s, k))?;
        let its = on.iter().position(|&x| x.0 == other.strand)?;
        let (lo, hi) = (mine.min(its), mine.max(its));
        let apart = apart(board, sheet, &on[lo..=hi]);
        let t = shared(sheet, e, *me.crossings.get(k + 1)?)?;
        let edge = &space.edges[e];
        let ends = edge.v.map(|v| space.verts[v]);
        let apex = space.tris[t].v.iter().copied().find(|v| !edge.v.contains(v))?;
        let mut forward = left(sub(ends[1], ends[0]));
        if dot(forward, sub(space.verts[apex], ends[0])) < 0.0 {
            forward = [-forward[0], -forward[1]];
        }
        let towards = if its < mine { 0 } else { 1 };
        Some((dot(left(forward), sub(ends[towards], ends[1 - towards])) > 0.0, apart))
    });
    let (side, apart) = match shared {
        Some(found) => found,
        None if need => return None,
        None => {
            let places = sheet.places(board);
            let line: Vec<P> = std::iter::once(course.a).chain(me.crossings.iter().enumerate().map(|(k, &e)| sheet.point(e, places[s][k]))).chain([course.b]).collect();
            let side_of = |at: P| line.windows(2).min_by(|x, y| chain::point_segment(at, x[0], x[1]).total_cmp(&chain::point_segment(at, y[0], y[1]))).is_some_and(|w| convex::cross(sub(w[1], w[0]), sub(at, w[0])) > 0.0);
            (other.pts.iter().filter(|&&p| side_of(p)).count() * 2 > other.pts.len(), me.width / 2.0 + clear(me.net, it.net) + other.width / 2.0)
        }
    };
    Some((side, apart))
}

/// How far apart the middles of the first and the last of `on` are at least, where those are
/// the strands that lie side by side in a gap from the one to the other: what all of them
/// take ([`Sheet::stack`], in which two of one net beside each other lie on each other as one
/// track) less half the width of each of the two.
fn apart(board: &Board, sheet: &Sheet, on: &[(usize, usize)]) -> f64 {
    let nets: Vec<(u32, f64)> = on.iter().map(|&(s, _)| (sheet.strands[s].net, sheet.strands[s].width)).collect();
    let (Some(first), Some(last)) = (nets.first(), nets.last()) else { return 0.0 };
    (Sheet::stack(board, &nets) - first.1 / 2.0 - last.1 / 2.0).max(0.0)
}

/// Holds the wire of strand `s` off a wire already drawn, in each gap the plan has them both
/// cross: no nearer where the drawn wire crosses it than the two may be with the strands the
/// plan has between them, on the side of it the plan has this one. Each wire is drawn alone,
/// and in a wide gap two drawn where each lies best can leave too little between them for a
/// third the plan has there.
fn keep_off(board: &Board, sheet: &Sheet, s: usize, course: &mut Course, other: &Wire) {
    let space = &sheet.space;
    let (me, it) = (&sheet.strands[s], &sheet.strands[other.strand]);
    if me.net == it.net {
        return;
    }
    let mut m = 0;
    for (k, &e) in me.crossings.iter().enumerate() {
        let edge = &space.edges[e];
        let ends = edge.v.map(|v| space.verts[v]);
        let Some(at) = (m..course.gaps.len()).find(|&x| course.gaps[x].ends == ends) else { continue };
        m = at + 1;
        let on = &sheet.on[e];
        let (Some(mine), Some(its)) = (on.iter().position(|&x| x == (s, k)), on.iter().position(|&x| x.0 == other.strand)) else { continue };
        let (lo, hi) = (mine.min(its), mine.max(its));
        let apart = apart(board, sheet, &on[lo..=hi]);
        // Where the drawn wire crosses the gap, as a share of the gap from its first corner.
        let along = sub(ends[1], ends[0]);
        let crossed = other.pts.windows(2).find_map(|w| {
            let d = sub(w[1], w[0]);
            let den = convex::cross(along, d);
            if den.abs() < 1e-12 {
                return None;
            }
            let t = convex::cross(sub(w[0], ends[0]), d) / den;
            let u = convex::cross(sub(w[0], ends[0]), along) / den;
            ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some(t)
        });
        let Some(t) = crossed else { continue };
        let gap = &mut course.gaps[at];
        let by = apart / edge.len.max(1e-12);
        let (new_lo, new_hi) = if its < mine { (gap.lo.max(t + by), gap.hi) } else { (gap.lo, gap.hi.min(t - by)) };
        // (Two that fit with nothing to spare come out a hair over in floating point.)
        if new_lo <= new_hi + 1e-6 {
            (gap.lo, gap.hi) = (new_lo.min(new_hi), new_hi);
        }
    }
}

/// A wire already drawn that the new wire was faulted against, for it to keep from: its
/// corners and pieces, on its side of the new wire, no nearer than the two may be.
fn learn_wire(board: &Board, sheet: &Sheet, s: usize, other: &Wire, course: &mut Course) -> bool {
    if course.walls.iter().any(|w| w.a == other.pts[0] && w.b == other.pts[1]) {
        return false;
    }
    let Some((side, r)) = neighbour(board, sheet, s, course, other, false) else { return false };
    course.corners.extend(other.pts.iter().map(|&at| Corner { at, r, left: side }));
    course.walls.extend(other.pts.windows(2).map(|w| Wall { a: w[0], b: w[1], r }));
    true
}

/// No wire has more bends than this, and one more for every [`GAPS_A_BEND`] gaps it crosses:
/// a wire that winds between the pads of a crowded board for half its length has a bend at
/// most of them.
const BENDS: u32 = 12;
const GAPS_A_BEND: usize = 2;
/// How far out of the box round its course a wire may bend, mm.
const OUT: f64 = 1.0;
/// How many times a wire is drawn again after the checker has faulted it against something its
/// course did not hold it from.
const AGAIN: usize = 4;

/// The corners and sides of an obstacle, for a wire of strand `s` to keep from: each corner on
/// the side of the wire it is on as the strand lies in the plan. Where the course already
/// holds the wire from them and the checker still faulted it, by `short` mm, it is held that
/// much further off: an obstacle's outline here is its shape made simpler, and may lie a
/// little inside it.
fn learn(board: &Board, sheet: &Sheet, s: usize, o: usize, short: f64, course: &mut Course) -> bool {
    let space = &sheet.space;
    let strand = &sheet.strands[s];
    let obstacle = &space.obstacles[o];
    if obstacle.net == strand.net && strand.net != 0 {
        return false;
    }
    let of: Vec<P> = space.verts.iter().enumerate().filter(|&(v, _)| space.vert_of[v] == Some(o)).map(|(_, &p)| p).collect();
    let known = course.stages.iter().flat_map(|x| &x.corners).chain(&course.corners).any(|c| of.contains(&c.at));
    if known && short > 0.0 && short < 0.05 {
        let more = short + 0.002;
        for c in course.stages.iter_mut().flat_map(|x| x.corners.iter_mut()).chain(course.corners.iter_mut()).filter(|c| of.contains(&c.at)) {
            c.r += more;
        }
        for w in course.stages.iter_mut().flat_map(|x| x.walls.iter_mut()).chain(course.walls.iter_mut()).filter(|w| of.contains(&w.a) && of.contains(&w.b)) {
            w.r += more;
        }
        return true;
    }
    // The strand as a line: its ends and where it lies in each gap.
    let places = sheet.places(board);
    let line: Vec<P> = std::iter::once(course.a).chain(strand.crossings.iter().enumerate().map(|(k, &e)| sheet.point(e, places[s][k]))).chain([course.b]).collect();
    let mut new = false;
    let mut r = 0.0f64;
    for (v, &at) in space.verts.iter().enumerate() {
        if space.vert_of[v] != Some(o) || course.corners.iter().any(|c| c.at == at) {
            continue;
        }
        let nearest = line.windows(2).min_by(|x, y| chain::point_segment(at, x[0], x[1]).total_cmp(&chain::point_segment(at, y[0], y[1])));
        let Some(w) = nearest else { continue };
        let keep = space.keep(board, v, strand.net) + strand.width / 2.0;
        r = r.max(keep);
        course.corners.push(Corner { at, r: keep, left: convex::cross(sub(w[1], w[0]), sub(at, w[0])) > 0.0 });
        new = true;
    }
    if new && obstacle.reach == 0.0 {
        course.walls.extend((0..obstacle.poly.len()).map(|i| Wall { a: obstacle.poly[i], b: obstacle.poly[(i + 1) % obstacle.poly.len()], r }));
    }
    new
}

/// Draws every strand of the plan, layer by layer, in the order the plan laid them.
pub fn draw(board: &Board, plan: &Plan) -> Drawing {
    draw_watching(board, plan, None).0
}

/// [`draw`], and a picture of the course of one strand (a layer and a strand's number): what it
/// keeps from, and the wire found.
pub fn draw_watching(board: &Board, plan: &Plan, watch: Option<(usize, usize)>) -> (Drawing, Option<String>) {
    draw_with(board, plan, watch, &mut chain::Memo::default(), false)
}

/// [`draw_watching`], with the chains found for courses drawn before. With `squeezed`, a wire
/// that finds no path is drawn before the wires beside it ([`beside`]), and those again
/// round it: how the squeezed ways draw ([`WAYS`]).
fn draw_with(board: &Board, plan: &Plan, watch: Option<(usize, usize)>, memo: &mut chain::Memo, squeezed: bool) -> (Drawing, Option<String>) {
    let mut drawing = Drawing::default();
    let mut watched = None;
    // The board as it fills: every wire is put to the exact checker as it is drawn, and one it
    // faults is not kept.
    let mut work = board.clone();
    let all = (1u64 << board.layers.len()) - 1;
    // Which wire of the drawing each track on the board is a piece of.
    let mut tracks: HashMap<ItemId, usize> = HashMap::new();
    let mut vias: HashMap<ItemId, usize> = HashMap::new();
    for v in &plan.vias {
        let c = nm(v.at);
        let (r, drill) = plan::via_size(board, v.net);
        let id = work.insert(Item { kind: Kind::Via, net: v.net, layers: all, shape: Shape::Capsule { a: c, b: c, r }, hole: Some((c, drill)), locked: false, span: None });
        vias.insert(id, v.site);
    }
    let middle = polar::middle(board);
    for (layer, sheet) in plan.sheets.iter().enumerate() {
        // The order wires are drawn in: the plan's, but each strand's neighbours in its gaps
        // straight after it, so that a bundle is drawn from one side across and each wire
        // has one beside it to run along.
        let laid: Vec<usize> = sheet.laid().collect();
        let mut next_to: HashMap<usize, Vec<usize>> = HashMap::new();
        for on in &sheet.on {
            for pair in on.windows(2) {
                next_to.entry(pair[0].0).or_default().push(pair[1].0);
                next_to.entry(pair[1].0).or_default().push(pair[0].0);
            }
        }
        let mut order: Vec<usize> = Vec::new();
        let mut queued: std::collections::HashSet<usize> = std::collections::HashSet::new();
        for &first in &laid {
            let mut queue = std::collections::VecDeque::from([first]);
            while let Some(s) = queue.pop_front() {
                if !queued.insert(s) {
                    continue;
                }
                order.push(s);
                let mut beside: Vec<usize> = next_to.get(&s).cloned().unwrap_or_default();
                beside.sort();
                beside.dedup();
                queue.extend(beside.into_iter().filter(|x| !queued.contains(x)));
            }
        }
        let easel = Easel { board, plan, layer, sheet, vias: &vias, middle };
        for s in order {
            match one(&easel, &mut work, &drawing.wires, &tracks, memo, s, &[], &[], watch.filter(|w| *w == (layer, s)).map(|_| &mut watched)) {
                Drawn::Wire(wire, ids) => {
                    tracks.extend(ids.iter().map(|&id| (id, drawing.wires.len())));
                    drawing.wires.push(wire);
                }
                Drawn::Not(undrawn, first) => {
                    let mut gave = first.is_some_and(|(pts, in_the_way)| give_way(&easel, &mut work, &mut drawing, &mut tracks, memo, s, Some(pts), &in_the_way));
                    // With no path at all: the wires drawn already in the gaps it crosses
                    // are taken up, it is drawn first, and they are drawn again round it;
                    // those right beside it alone, and then all of them.
                    if !gave && squeezed {
                        for all in [false, true] {
                            let beside = beside(sheet, s, layer, &drawing.wires, all);
                            if !beside.is_empty() && give_way(&easel, &mut work, &mut drawing, &mut tracks, memo, s, None, &beside) {
                                gave = true;
                                break;
                            }
                        }
                    }
                    if !gave {
                        drawing.undrawn.push(undrawn);
                    }
                }
            }
        }
    }
    (drawing, watched)
}

/// What one layer's wires are drawn from.
struct Easel<'a> {
    board: &'a Board,
    plan: &'a Plan,
    layer: usize,
    sheet: &'a Sheet,
    /// The plan's via each via on the board is.
    vias: &'a HashMap<ItemId, usize>,
    /// The middle of the board, where it is a round one ([`polar::middle`]).
    middle: Option<P>,
}

/// What came of drawing one strand.
enum Drawn {
    /// Its wire, and the tracks it is on the board as.
    Wire(Wire, Vec<ItemId>),
    /// No wire. Where the first path found for it was faulted against wires already drawn and
    /// against nothing else, that path and those wires, by their numbers in the drawing.
    Not(Undrawn, Option<(Vec<P>, Vec<usize>)>),
}

/// Draws strand `s` on `work`, the board with `wires` on it (`tracks` tells which wire each
/// track is a piece of): its tracks are left on the board if the checker passes them. The
/// wires numbered `skip` are taken as not there (they are off the board, to be drawn again), and
/// the wire is told of `told` before it is first drawn.
#[allow(clippy::too_many_arguments)]
fn one(easel: &Easel, work: &mut Board, wires: &[Wire], tracks: &HashMap<ItemId, usize>, memo: &mut chain::Memo, s: usize, skip: &[usize], told: &[&Wire], watched: Option<&mut Option<String>>) -> Drawn {
    let Easel { board, plan, layer, sheet, vias, middle } = *easel;
    let mut watched = watched;
    let strand = &sheet.strands[s];
    let Some(mut course) = course(board, sheet, s) else {
        return Drawn::Not(Undrawn { layer, strand: s, net: strand.net, why: "its gaps do not follow one another".to_string(), refused: Vec::new(), gap: None }, None);
    };
    // The wires already drawn that the plan has in a gap with this one: their bends
    // hold lines right beside them, for this wire to run along where it can.
    for (_, other) in wires.iter().enumerate().filter(|(w, other)| other.layer == layer && !skip.contains(w)) {
        if let Some((side, r)) = neighbour(board, sheet, s, &course, other, true) {
            course.beside.extend(other.pts.windows(2).map(|w| (w[0], w[1], r, side)));
            keep_off(board, sheet, s, &mut course, other);
        }
    }
    for other in told {
        learn_wire(board, sheet, s, other, &mut course);
    }
    let mut first = None;
    let mut again = 0;
    // A wire between pads turned to face the middle of a round board is drawn in rings and
    // spokes about it, if such a wire is found and the checker passes it.
    let mut rings = middle.filter(|&c| polar::turned(&course, c));
    let plain = course.clone();
    let mut ring_tries = 0;
    loop {
        // Along the pads' lengths if that can be; else any way out of them.
        let bends = BENDS + (course.gaps.len() / GAPS_A_BEND) as u32;
        let rolled = rings.and_then(|c| polar::unroll(&course, c)).and_then(|u| {
            let path = memo.chain(&u.course, bends).or_else(|_| memo.chain(&Course { out: Vec::new(), into: Vec::new(), ..u.course.clone() }, bends)).ok()?;
            let pts = u.roll(&path);
            Some(chain::Path { length: pts.windows(2).map(|w| convex::len(sub(w[1], w[0]))).sum(), pts })
        });
        let in_rings = rolled.is_some();
        let found = match rolled {
            Some(path) => Ok(path),
            None => memo.chain(&course, bends).or_else(|_| memo.chain(&Course { out: Vec::new(), into: Vec::new(), ..course.clone() }, bends)).or_else(|stuck| {
                // With no path in the eight directions and turned pads beside it: with
                // pieces along those pads' sides as well.
                if course.turned.is_empty() {
                    return Err(stuck);
                }
                memo.chain(&Course { out: Vec::new(), into: Vec::new(), along: course.turned.clone(), ..course.clone() }, bends)
            }),
        };
        if let Some(watched) = watched.as_deref_mut() {
            let places = sheet.places(board);
            let line: Vec<P> = std::iter::once(course.a).chain(strand.crossings.iter().enumerate().map(|(k, &e)| sheet.point(e, places[s][k]))).chain([course.b]).collect();
            let drawn: Vec<&Wire> = wires.iter().filter(|w| w.layer == layer).collect();
            *watched = Some(draw::course(board, sheet, &course, found.as_ref().ok(), &drawn, &line));
        }
        // The gap the search did not get across.
        let stuck = found.as_ref().err().and_then(|&m| course.gaps.get(m).or(course.gaps.last())).map(|g| g.ends);
        // With no path in 0/45/90: the strand as it lies in the plan, from gap to gap.
        // The plan keeps every strand its room in every gap, so that is a wire the
        // checker passes wherever the gaps tell the whole of what is near.
        let as_planned = found.is_err();
        let path = found.unwrap_or_else(|_| {
            let places = sheet.places(board);
            let mut pts = vec![course.a];
            for p in strand.crossings.iter().enumerate().map(|(k, &e)| sheet.point(e, places[s][k])).chain([course.b]) {
                // A point on the line between its neighbours adds nothing.
                while pts.len() >= 2 && chain::point_segment(pts[pts.len() - 1], pts[pts.len() - 2], p) < 1e-6 {
                    pts.pop();
                }
                if pts.last().is_none_or(|&q| convex::len(sub(p, q)) > 1e-6) {
                    pts.push(p);
                }
            }
            chain::Path { length: pts.windows(2).map(|w| convex::len(sub(w[1], w[0]))).sum(), pts }
        });
        let ids = lay(work, &path.pts, strand, layer);
        let faults: Vec<board::Violation> = ids.iter().flat_map(|&id| board::check_item(work, id)).collect();
        if faults.is_empty() {
            return Drawn::Wire(Wire { layer, strand: s, net: strand.net, width: strand.width, pts: path.pts, as_planned }, ids);
        }
        for &id in &ids {
            work.remove(id);
        }
        // What it is faulted for may lie on its own pad, past where it came onto it:
        // the middle of a pad on the board's edge, or of one under a rule area.
        if let Some(short) = short_of_pads(board, plan, strand, layer, &path.pts).filter(|_| !in_rings) {
            let ids = lay(work, &short, strand, layer);
            if ids.iter().all(|&id| board::check_item(work, id).is_empty()) {
                return Drawn::Wire(Wire { layer, strand: s, net: strand.net, width: strand.width, pts: short, as_planned }, ids);
            }
            for &id in &ids {
                work.remove(id);
            }
        }
        // The first path found, where only wires drawn before it are in its way: those may
        // be the ones that should give way ([`give_way`]).
        if again == 0 && !as_planned && !in_rings {
            let others: Vec<Option<usize>> = faults.iter().flat_map(|f| [Some(f.a), f.b]).flatten().filter(|id| !ids.contains(id)).map(|id| tracks.get(&id).copied()).collect();
            if !others.is_empty() && others.iter().all(|w| w.is_some_and(|w| wires[w].layer == layer)) && faults.iter().all(|f| f.b.is_some()) {
                let mut in_the_way: Vec<usize> = others.into_iter().flatten().collect();
                in_the_way.sort_unstable();
                in_the_way.dedup();
                first = Some((path.pts.clone(), in_the_way));
            }
        }
        // What it was faulted against that its course did not hold it from: a pad or a
        // via that is not beside the gaps its strand crosses, or a wire drawn before it
        // that lies where the plan gave it no reason not to. The wire is drawn again
        // told of it.
        let mut learnt = false;
        for other in faults.iter().flat_map(|f| [Some(f.a), f.b]).flatten().filter(|id| !ids.contains(id)) {
            if let Some(&w) = tracks.get(&other) {
                learnt |= wires[w].layer == layer && learn_wire(board, sheet, s, &wires[w], &mut course);
                continue;
            }
            let o = match vias.get(&other) {
                Some(&site) => sheet.space.sites.get(site).map(|x| x.obstacle),
                None => sheet.space.obstacles.iter().position(|x| x.item == Some(other)),
            };
            let short = faults.iter().filter(|f| f.a == other || f.b == Some(other)).map(|f| (f.required as f64 - f.gap) / 1e6).fold(0.0, f64::max);
            match o {
                Some(o) => learnt |= learn(board, sheet, s, o, short, &mut course),
                None => {
                    if let Some(item) = work.item(other).filter(|i| matches!(i.kind, Kind::Spoke { .. }) && i.on(layer)) {
                        let need = faults.iter().filter(|f| f.a == other || f.b == Some(other)).map(|f| f.required).max().unwrap_or(0);
                        learnt |= learn_shape(board, sheet, s, &item.shape, need as f64 / 1e6 + strand.width / 2.0, &mut course);
                    }
                }
            }
        }
        // In rings it is drawn again told of what it broke a rule against, as any wire is: a
        // ring runs on past things the plan's strand, which cuts straight across, is nowhere
        // near. Told of nothing new, or told often enough, it is drawn the plain way from the
        // start, as if rings had never been tried.
        if in_rings {
            ring_tries += 1;
            if !learnt || ring_tries > AGAIN {
                rings = None;
                course = plain.clone();
            }
            continue;
        }
        again += 1;
        if !learnt || again > AGAIN || as_planned {
            let why = if as_planned { "no path in 0/45/90, and as planned it breaks a rule" } else { "the path found breaks a rule" };
            // The gap nearest what it was faulted against.
            let other = faults.iter().flat_map(|f| [Some(f.a), f.b]).flatten().find(|id| !ids.contains(id)).and_then(|id| work.bbox(id));
            let near = other.and_then(|b| {
                let at = [(b.min.x + b.max.x) as f64 / 2e6, (b.min.y + b.max.y) as f64 / 2e6];
                course.gaps.iter().min_by(|x, y| chain::point_segment(at, x.ends[0], x.ends[1]).total_cmp(&chain::point_segment(at, y.ends[0], y.ends[1]))).map(|g| g.ends)
            });
            // With no gap held: the one in the middle of its strand.
            let middle = strand.crossings.get(strand.crossings.len() / 2).map(|&e| sheet.space.edges[e].v.map(|v| sheet.space.verts[v]));
            // What it was faulted against, in a word.
            let against = match faults.iter().flat_map(|f| [Some(f.a), f.b]).flatten().find(|id| !ids.contains(id)) {
                Some(id) if tracks.contains_key(&id) => "another wire",
                Some(id) if vias.contains_key(&id) => "a via",
                Some(id) => match work.item(id).map(|i| &i.kind) {
                    Some(Kind::Pad { .. }) => "a pad",
                    Some(Kind::Spoke { .. }) => "a pad's spoke to its pour",
                    Some(Kind::Keepout { .. }) => "a keepout",
                    _ => "copper",
                },
                None if format!("{:?}", faults[0].rule) == "Keepout" => "an area its net is kept out of",
                None => "the board's edge",
            };
            let undrawn = Undrawn { layer, strand: s, net: strand.net, why: format!("{why} ({:?} against {against}, {:.3} of {:.3} mm)", faults[0].rule, faults[0].gap / 1e6, faults[0].required as f64 / 1e6), refused: path.pts, gap: stuck.or(near).or(middle) };
            return Drawn::Not(undrawn, first);
        }
    }
}

/// The wires of `wires` on `layer` that lie in a gap strand `s` crosses, by their numbers:
/// those right beside it there, or with `all` every one of them.
fn beside(sheet: &Sheet, s: usize, layer: usize, wires: &[Wire], all: bool) -> Vec<usize> {
    let mut strands: Vec<usize> = Vec::new();
    for (k, &e) in sheet.strands[s].crossings.iter().enumerate() {
        let on = &sheet.on[e];
        let Some(at) = on.iter().position(|&x| x == (s, k)) else { continue };
        if all {
            strands.extend(on.iter().map(|x| x.0));
        } else {
            strands.extend(at.checked_sub(1).map(|i| on[i].0));
            strands.extend(on.get(at + 1).map(|x| x.0));
        }
    }
    strands.sort_unstable();
    strands.dedup();
    let mut out: Vec<usize> = wires.iter().enumerate().filter(|(_, w)| w.layer == layer && w.strand != s && strands.contains(&w.strand)).map(|(i, _)| i).collect();
    out.sort_unstable();
    out
}

/// Draws strand `s`, along `pts`, the first path found for it, or with no path given as it
/// comes out once they are gone, by having the wires in its way
/// drawn again round it: each wire is drawn alone, and one drawn earlier may lie, within
/// what the plan lets it, where a later one has its only way (a wire that comes onto its pad
/// down the middle of the row, where the wire of the next pad has to leave). Whether that
/// was done: if any of those wires cannot be drawn again, all is left as it was.
#[allow(clippy::too_many_arguments)]
fn give_way(easel: &Easel, work: &mut Board, drawing: &mut Drawing, tracks: &mut HashMap<ItemId, usize>, memo: &mut chain::Memo, s: usize, pts: Option<Vec<P>>, in_the_way: &[usize]) -> bool {
    let Easel { layer, sheet, .. } = *easel;
    let strand = &sheet.strands[s];
    // Off the board: the wires in its way.
    for &w in in_the_way {
        let ids: Vec<ItemId> = tracks.iter().filter(|x| *x.1 == w).map(|x| *x.0).collect();
        for id in ids {
            work.remove(id);
            tracks.remove(&id);
        }
    }
    let before: Vec<(usize, Wire)> = in_the_way.iter().map(|&w| (w, drawing.wires[w].clone())).collect();
    let n = drawing.wires.len();
    // Along the path given; with none, as it comes out with those wires gone.
    let found = pts.is_none();
    let mut done = match pts {
        Some(pts) => {
            let ids = lay(work, &pts, strand, layer);
            let passed = ids.iter().all(|&id| board::check_item(work, id).is_empty());
            if passed {
                tracks.extend(ids.iter().map(|&id| (id, n)));
                drawing.wires.push(Wire { layer, strand: s, net: strand.net, width: strand.width, pts, as_planned: false });
            } else {
                for &id in &ids {
                    work.remove(id);
                }
            }
            passed
        }
        None => match one(easel, work, &drawing.wires, tracks, memo, s, in_the_way, &[], None) {
            Drawn::Wire(wire, ids) if !wire.as_planned => {
                tracks.extend(ids.iter().map(|&id| (id, n)));
                drawing.wires.push(wire);
                true
            }
            Drawn::Wire(_, ids) => {
                for &id in &ids {
                    work.remove(id);
                }
                false
            }
            Drawn::Not(..) => false,
        },
    };
    if done {
        for (i, &w) in in_the_way.iter().enumerate() {
            let new = drawing.wires[n].clone();
            // Those still to be drawn again are not there; with a path given, as it was
            // before there was any other way: only the one being drawn is not.
            let gone: &[usize] = if found { &in_the_way[i..] } else { std::slice::from_ref(&in_the_way[i]) };
            match one(easel, work, &drawing.wires, tracks, memo, drawing.wires[w].strand, gone, &[&new], None) {
                Drawn::Wire(wire, ids) => {
                    tracks.extend(ids.iter().map(|&id| (id, w)));
                    drawing.wires[w] = wire;
                }
                Drawn::Not(..) => {
                    done = false;
                    break;
                }
            }
        }
    }
    if done {
        return true;
    }
    // As it was: the new wire and what was drawn again come off, the old wires go back.
    let off: Vec<ItemId> = tracks.iter().filter(|x| *x.1 == n || in_the_way.contains(x.1)).map(|x| *x.0).collect();
    for id in off {
        work.remove(id);
        tracks.remove(&id);
    }
    drawing.wires.truncate(n);
    for (w, wire) in before {
        let ids = lay(work, &wire.pts, &sheet.strands[wire.strand], layer);
        tracks.extend(ids.iter().map(|&id| (id, w)));
        drawing.wires[w] = wire;
    }
    false
}

/// The pieces of a wire of `strand` through `pts`, put on the board as tracks.
fn lay(work: &mut Board, pts: &[P], strand: &plan::strands::Strand, layer: usize) -> Vec<ItemId> {
    pts.windows(2)
        .map(|seg| {
            let shape = Shape::Capsule { a: nm(seg[0]), b: nm(seg[1]), r: (strand.width * 1e6 / 2.0).round() as i64 };
            work.insert(Item { kind: Kind::Track, net: strand.net, layers: 1 << layer, shape, hole: None, locked: false, span: None })
        })
        .collect()
}

/// How far onto its pad a wire that stops short of the pad's middle goes, mm: enough for its
/// end to lie on the pad's copper, and no more than half its width.
const ONTO: f64 = 0.05;

/// A wire's path cut short at each end that is a pad: to just past where it first comes onto
/// the copper of that pad, or of a pad joined to it on the bare board. A wire need not reach
/// the middle of its pad to be joined to it. None where that leaves the path as it is.
fn short_of_pads(board: &Board, plan: &Plan, strand: &plan::strands::Strand, layer: usize, pts: &[P]) -> Option<Vec<P>> {
    let copper = |end: End| -> Vec<&Shape> {
        let End::Item(id) = end else { return Vec::new() };
        std::iter::once(id).chain(plan.joined.get(&id).into_iter().flatten().copied()).filter_map(|p| board.item(p)).filter(|i| i.on(layer)).map(|i| &i.shape).collect()
    };
    // The path from its far end towards the pad whose copper is `on`: up to the last point off
    // that copper, and then just onto it.
    let cut = |pts: &[P], on: &[&Shape]| -> Option<Vec<P>> {
        let inside = |p: P| on.iter().any(|s| s.contains(nm(p)));
        let last = (0..pts.len().saturating_sub(1)).rev().find(|&i| !inside(pts[i]))?;
        let (a, b) = (pts[last], pts[last + 1]);
        if !inside(b) {
            return None;
        }
        // Where the piece from `a` to `b` comes onto the copper.
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..30 {
            let mid = (lo + hi) / 2.0;
            if inside([a[0] + (b[0] - a[0]) * mid, a[1] + (b[1] - a[1]) * mid]) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        let len = convex::len(sub(b, a));
        let t = (hi + ONTO.min(strand.width / 2.0) / len.max(1e-9)).min(1.0);
        let mut out = pts[..=last].to_vec();
        out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        Some(out)
    };
    let (from, to) = (copper(strand.from), copper(strand.to));
    let mut out = pts.to_vec();
    if let Some(shorter) = cut(&out, &to) {
        out = shorter;
    }
    out.reverse();
    if let Some(shorter) = cut(&out, &from) {
        out = shorter;
    }
    out.reverse();
    let same = out.len() == pts.len() && out.iter().zip(pts).all(|(a, b)| convex::len(sub(*a, *b)) < 1e-6);
    (!same && out.len() >= 2).then_some(out)
}

/// How many times the connections that could not be drawn are laid again.
const ROUNDS: usize = 8;
/// How many more rounds there may be in which a wire was made narrower: a track's width is
/// halved at most twice (`plan`'s `NARROWEST`).
const NARROWER: usize = 2;

/// The connections a board's pours leave to make once `drawing` is on it, for the nets in
/// `poured`: the pours are filled round the drawn copper, and what a piece of pour reaches it
/// joins. Each is from pad to pad, and comes with the spots where a via would stand in pour
/// its far end is joined to. And how many connections are open in all, of any net.
fn left_by_pours(board: &Board, plan: &Plan, drawing: &Drawing, poured: &[u32]) -> (Vec<plan::Want>, usize) {
    let (with, _) = onto(board, plan, drawing);
    let pours = board::Pours::of(&with);
    let joined = board::connectivity_poured(&with, &pours);
    let Some(spots) = plan.sheets.first().map(|s| s.space.spots.clone()) else { return (Vec::new(), joined.airlines.len()) };
    let (r, _) = plan::via_size(board, 0);
    // The cluster of copper each piece of pour is part of.
    let mut cluster_of: HashMap<usize, usize> = HashMap::new();
    for (&id, &cluster) in &joined.cluster {
        let Some(item) = with.item(id) else { continue };
        if !poured.contains(&item.net) {
            continue;
        }
        for layer in (0..with.layers.len()).filter(|l| item.on(*l)) {
            for piece in pours.joined(&with, id, layer) {
                cluster_of.insert(piece, cluster);
            }
        }
    }
    // Per net, the spots a via would stand in its pour at, with the cluster that joins it to.
    let mut stands: HashMap<u32, Vec<(usize, usize)>> = HashMap::new();
    for &net in poured {
        let list = stands.entry(net).or_default();
        for (c, p) in spots.at.iter().enumerate() {
            let cluster = (0..with.layers.len()).find_map(|l| pours.piece(net, l, nm(*p), r).and_then(|piece| cluster_of.get(&piece).copied()));
            if let Some(cluster) = cluster {
                list.push((c, cluster));
            }
        }
    }
    // The same on the side of a two-layer board kept as its ground ([`plan::keep_ground`])
    // only: where a pad of the net that the pour does not reach may go down to it
    // ([`own_way_down`]).
    let kept: &[usize] = if with.layers.len() == 2 { &plan.planes } else { &[] };
    let mut planes: HashMap<u32, Vec<(usize, usize)>> = HashMap::new();
    for &net in poured {
        let list = planes.entry(net).or_default();
        for (c, p) in spots.at.iter().enumerate() {
            let cluster = kept.iter().find_map(|&l| pours.piece(net, l, nm(*p), r).and_then(|piece| cluster_of.get(&piece).copied()));
            if let Some(cluster) = cluster {
                list.push((c, cluster));
            }
        }
    }
    // The pads of each cluster of copper, and each pad's middle.
    let middle = |id: ItemId| board.bbox(id).map(|b| board::Point::new((b.min.x + b.max.x) / 2, (b.min.y + b.max.y) / 2));
    let mut pads: HashMap<usize, Vec<(ItemId, board::Point)>> = HashMap::new();
    for (&id, &cluster) in &joined.cluster {
        if board.item(id).is_some_and(|i| matches!(i.kind, Kind::Pad { .. })) {
            pads.entry(cluster).or_default().extend(middle(id).map(|m| (id, m)));
        }
    }
    // (Each cluster's pads in their own order: which is the nearest of two as near is not to
    // turn on the order a hash map gives them in.)
    for of in pads.values_mut() {
        of.sort_by_key(|p| p.0);
    }
    // An end that is a wire or a via (one that stands in pour the wires have since cut off
    // from what it was to join, say) is taken as the pad of its copper nearest the other end.
    let pad_of = |end: ItemId, other: board::Point| -> Option<(ItemId, board::Point)> {
        let of = pads.get(joined.cluster.get(&end)?)?;
        of.iter().find(|p| p.0 == end).or_else(|| of.iter().min_by(|x, y| (x.0 != end, other.distance(x.1)).partial_cmp(&(y.0 != end, other.distance(y.1))).unwrap_or(std::cmp::Ordering::Equal))).copied()
    };
    let mut wants = Vec::new();
    for line in joined.airlines.iter().filter(|a| poured.contains(&a.net)) {
        let (Some(from), Some(to)) = (pad_of(line.from_item, line.to), pad_of(line.to_item, line.from)) else { continue };
        let line = &board::Airline { net: line.net, from: from.1, to: to.1, from_item: from.0, to_item: to.0 };
        let into = |end: ItemId| -> Vec<usize> {
            let cluster = joined.cluster.get(&end);
            stands[&line.net].iter().filter(|(_, k)| Some(k) == cluster).map(|(c, _)| *c).collect()
        };
        let mut want = plan::Want::of(line);
        want.into = into(want.to);
        // From the end that has no pour to the end that has.
        if want.into.is_empty() {
            let back = into(want.from);
            if !back.is_empty() {
                (want.from, want.to, want.into) = (want.to, want.from, back);
            }
        }
        wants.push(want);
    }
    // A plane no copper reaches yet (every pad of its net on the outer layers, before any via
    // goes down to it) joins nothing, so neither end of a connection has a spot in it: laid as
    // they come, the net's pads would be chained with tracks. Each such connection instead
    // goes down to the plane from its end farther from one of the net's clusters, taken as the
    // root, and the root by a way of its own: every cluster has its via.
    // Only on an inner layer, where a via is the one way in, and of the net's pieces there the
    // largest. A piece of pour between the pads of an outer layer that nothing reaches is no
    // way to join anything (CAL430FR, two layers: 5 open with such pieces taken for planes, 2
    // without). Not only the layers the plan takes for planes: a board poured on every layer
    // has none of those (the simple earring).
    // The side of a two-layer board kept as its ground ([`plan::keep_ground`]) is one as well,
    // for a net nothing of whose pour is reached yet: all of that side is pour, and where the
    // net's pads are all on the other side nothing reaches it until a via does. Its pads were
    // chained with tracks on the parts' side and the pour left joined to nothing
    // (gb-hardware_GB-CART256K-A: 186 mm of ground track there, its designer's 37 mm and a
    // via beside each pad; 2026-12-11).
    let mut inner: Vec<usize> = (1..with.layers.len().saturating_sub(1)).collect();
    inner.extend(kept.iter().copied());
    let bare_nets: Vec<u32> = if inner.is_empty() { Vec::new() } else { poured.iter().copied().filter(|&net| wants.iter().any(|w| w.net == net && w.into.is_empty()) && !(!kept.is_empty() && stands.get(&net).is_some_and(|s| !s.is_empty()))).collect() };
    let islands = if bare_nets.is_empty() { None } else { Some(board::Pours::with_islands(&with)) };
    // (In the nets' order, not a hash map's: each net's root is given a connection of its own
    // below, and two as long as each other are laid in the order they are added in.)
    let mut free: Vec<(u32, Vec<usize>)> = Vec::new();
    for (&net, islands) in bare_nets.iter().zip(std::iter::repeat(&islands)) {
        let Some(islands) = islands else { continue };
        let mut by: HashMap<usize, Vec<usize>> = HashMap::new();
        for (c, p) in spots.at.iter().enumerate() {
            if (0..with.layers.len()).any(|l| pours.piece(net, l, nm(*p), r).is_some()) {
                continue;
            }
            if let Some(piece) = inner.iter().find_map(|&l| islands.piece(net, l, nm(*p), r)) {
                by.entry(piece).or_default().push(c);
            }
        }
        if let Some((_, list)) = by.into_iter().max_by_key(|(piece, l)| (l.len(), std::cmp::Reverse(*piece))) {
            free.push((net, list));
        }
    }
    for (net, list) in &free {
        let net = *net;
        let cluster = |id: ItemId| joined.cluster.get(&id).copied();
        let bare: Vec<usize> = (0..wants.len()).filter(|&i| wants[i].net == net && wants[i].into.is_empty()).collect();
        let Some(root) = bare.first().and_then(|&i| cluster(wants[i].to)) else { continue };
        // How far each cluster is from the root, along the connections.
        let mut depth: HashMap<usize, usize> = HashMap::from([(root, 0)]);
        loop {
            let mut grew = false;
            for &i in &bare {
                let (Some(a), Some(b)) = (cluster(wants[i].from), cluster(wants[i].to)) else { continue };
                match (depth.get(&a).copied(), depth.get(&b).copied()) {
                    (Some(d), None) => _ = depth.insert(b, d + 1),
                    (None, Some(d)) => _ = depth.insert(a, d + 1),
                    _ => continue,
                }
                grew = true;
            }
            if !grew {
                break;
            }
        }
        for &i in &bare {
            let w = &mut wants[i];
            let (Some(a), Some(b)) = (cluster(w.from).and_then(|c| depth.get(&c)), cluster(w.to).and_then(|c| depth.get(&c))) else { continue };
            if a < b {
                (w.from, w.to) = (w.to, w.from);
            }
            w.into = list.clone();
        }
        // And the root itself, which nothing goes down from: a way of its own into the plane,
        // from its end of one of its connections.
        if let Some(&i) = bare.iter().find(|&&i| cluster(wants[i].to) == Some(root) && !wants[i].into.is_empty()) {
            let mut own = wants[i].clone();
            (own.from, own.to) = (own.to, own.from);
            wants.push(own);
        }
    }
    own_way_down(&mut wants, &planes, &|id| joined.cluster.get(&id).copied());
    wants.sort_by(|a, b| a.apart.total_cmp(&b.apart));
    (wants, joined.airlines.len())
}

/// A connection between two pads of a poured net neither of which the pour reaches is given
/// the board's kept ground side to end in as well: the spots that stand in the piece of the
/// net's pour there that the connections lead to (`planes`: each such spot, with the cluster
/// that piece is part of), the connection turned to run toward it. Left as it was, such a
/// connection is a track from pad to pad: a net's pads on the side without its pour were
/// chained with tracks to the one of them that had a via, where a designer drops each to the
/// ground beside itself (gb-hardware_GB-MBCTEST: 305 mm of ground and power track and 20
/// vias, its designer's 66 mm and 39; 2026-12-11). The track to the next pad is still weighed
/// against the via, so pads close together share one. Only into a kept ground side: a board
/// whose pours are scraps between its tracks has none, and a via into a scrap is one KiCad's
/// fill may not join (kinetoscope_microcontroller, 4 left open so); and into the inner planes
/// of a board of more layers it shortened four test boards' poured nets by a third but left
/// easy2350 with 4 open for 2 in one order of five, the vias in the way of signals still to
/// lay (lab `patches/bus-2026-12-11`).
fn own_way_down(wants: &mut [plan::Want], planes: &HashMap<u32, Vec<(usize, usize)>>, cluster: &dyn Fn(ItemId) -> Option<usize>) {
    let mut nets: Vec<u32> = wants.iter().filter(|w| w.into.is_empty()).map(|w| w.net).collect();
    nets.sort();
    nets.dedup();
    for net in nets {
        let Some(stand) = planes.get(&net).filter(|s| !s.is_empty()) else { continue };
        // Each cluster a plane's pour is part of leads to itself; each other, along the
        // connections, to the one it is fewest connections from: how far, and which.
        let mut leads: HashMap<usize, (usize, usize)> = stand.iter().map(|&(_, k)| (k, (0, k))).collect();
        let of: Vec<usize> = (0..wants.len()).filter(|&i| wants[i].net == net).collect();
        loop {
            let mut grew = false;
            for &i in &of {
                let (Some(a), Some(b)) = (cluster(wants[i].from), cluster(wants[i].to)) else { continue };
                match (leads.get(&a).copied(), leads.get(&b).copied()) {
                    (Some((d, root)), None) => _ = leads.insert(b, (d + 1, root)),
                    (None, Some((d, root))) => _ = leads.insert(a, (d + 1, root)),
                    _ => continue,
                }
                grew = true;
            }
            if !grew {
                break;
            }
        }
        for &i in &of {
            let w = &mut wants[i];
            if !w.into.is_empty() {
                continue;
            }
            let (Some(&(a, _)), Some(&(b, _))) = (cluster(w.from).and_then(|c| leads.get(&c)), cluster(w.to).and_then(|c| leads.get(&c))) else { continue };
            if a < b {
                (w.from, w.to) = (w.to, w.from);
            }
            let Some(&(_, root)) = cluster(w.to).and_then(|c| leads.get(&c)) else { continue };
            w.into = stand.iter().filter(|(_, k)| *k == root).map(|(c, _)| *c).collect();
        }
    }
}

/// How many connections are still open with `drawing` on the board and the pours filled round
/// it.
pub fn open(board: &Board, plan: &Plan, drawing: &Drawing) -> usize {
    let (with, _) = onto(board, plan, drawing);
    board::connectivity_poured(&with, &board::Pours::of(&with)).airlines.len()
}

/// What a round of [`settle`] came to, as one number: the wires drawn, the vias, the wires
/// that stuck with where and along what path, the connections with no way, and what each
/// connection has been told so far (how narrow it is laid, the gaps it is barred from): the
/// next round starts from all of that, and from nothing else.
fn outcome(plan: &Plan, drawing: &Drawing, stuck: &[(usize, plan::space::GapKey)]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let nm = |p: P| ((p[0] * 1e6).round() as i64, (p[1] * 1e6).round() as i64);
    for w in &drawing.wires {
        (w.layer, w.net, (w.width * 1e6).round() as i64, w.pts.iter().map(|&p| nm(p)).collect::<Vec<_>>()).hash(&mut h);
    }
    plan.vias.iter().map(|v| (nm(v.at), v.net)).collect::<Vec<_>>().hash(&mut h);
    stuck.hash(&mut h);
    for u in &drawing.undrawn {
        u.refused.iter().map(|&p| nm(p)).collect::<Vec<_>>().hash(&mut h);
    }
    plan.left.iter().map(|l| l.connection).collect::<Vec<_>>().hash(&mut h);
    for w in &plan.wants {
        (w.narrow.map(f64::to_bits), &w.avoid).hash(&mut h);
    }
    h.finish()
}

/// Draws the plan, and while some strand cannot be drawn, lays its connection again narrower,
/// or at its narrowest barred from the gap its wire stuck in, and draws again: the rest of
/// the plan stays, so what was drawn stays drawn. A gap's length is the most it can hold; what
/// it does hold depends on
/// what stands round it, and drawing is what finds that out. The plan is left as it was
/// when fewest of its connections were open.
/// A connection with no way whose pad could hold a hole: the pad is given one, and it and
/// whatever lay in the hole's way are laid again. After the first plan, and after each time
/// connections are laid again or what the pours leave open is planned: a poured net's
/// connections are planned only then, and laying again leaves others with no way that had
/// one (the six-layer copy of the owner's parallelogram board, 2026-11-24: 7 and 5
/// connections open with holes given after the first plan only, none in four runs with
/// these; without the one after laying again, one open in one run of three).
fn holed(board: &Board, plan: &mut Plan, said: &dyn Fn(&str, &Plan, Option<&Drawing>), stop: &AtomicBool) {
    for _ in 0..HOLE_ROUNDS {
        if stop.load(Ordering::Relaxed) || !plan::hole(board, plan) {
            break;
        }
        said("holes put in pads", plan, None);
    }
}

/// How near the gap a wire stuck in a via stands that is moved to let the wire through, mm,
/// how many of them are tried, the nearest first, and how far each is moved, mm.
const NUDGE_NEAR: f64 = 0.3;
const NUDGE_VIAS: usize = 4;
const NUDGE_STEPS: [f64; 2] = [0.05, 0.1];

/// What laying connections again has not got drawn, got in where it is: the plan is drawn
/// again with each wire that finds no path drawn before the wires beside it, those then drawn
/// round it ([`draw_with`]), and then again with a via moved a little, for as long as that
/// leaves fewer wires undrawn: for each wire that could not be drawn, the vias that stand at the gap it stuck in are
/// moved, one at a time, a step straight away from the line the wire was to take, or half
/// a right angle to either side of that, the strands that end in the via following
/// ([`plan::shift`]), and the whole plan is drawn again with it there. The first move after
/// which fewer wires are undrawn is kept, and the wires then left are gone through again.
/// A move tried for a wire is not tried for it again in the same run.
/// (The owner finished parallelogram p2-132-usb6 by hand, 2026-11-24, by such moves: vias
/// and the tracks on them shifted a little toward free ground, the routing otherwise kept.)
fn nudged(board: &Board, plan: &mut Plan, mut drawing: Drawing, memo: &mut chain::Memo, said: &dyn Fn(&str, &Plan, Option<&Drawing>), stop: &AtomicBool) -> Drawing {
    // `WIRE_NUDGE`: each move tried is told, with what came of it.
    let tell = std::env::var("WIRE_NUDGE").is_ok();
    // First with nothing moved: each wire with no path drawn before the wires beside it.
    let squeezed = draw_with(board, plan, None, memo, true).0;
    if squeezed.undrawn.len() < drawing.undrawn.len() {
        drawing = squeezed;
        said("drawn again, wires with no path before those beside them", plan, Some(&drawing));
    }
    if drawing.undrawn.is_empty() {
        return drawing;
    }
    loop {
        let before = drawing.undrawn.len();
        let mut better: Option<(Plan, Drawing, String)> = None;
        'wires: for u in &drawing.undrawn {
            let Some(gap) = u.gap else { continue };
            let holes = plan.sheets.first().map_or(0, |s| s.space.spots.holes.len());
            let mut near: Vec<(f64, usize, P, u32)> = plan.vias.iter().filter(|v| v.site >= holes).map(|v| (chain::point_segment(v.at, gap[0], gap[1]), v.site, v.at, v.net)).filter(|v| v.0 < NUDGE_NEAR).collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            near.truncate(NUDGE_VIAS);
            for (_, site, at, net) in near {
                // The place of the wire's line nearest the via: the via moves away from it.
                let line: Vec<P> = if u.refused.len() > 1 { u.refused.clone() } else { gap.to_vec() };
                let nearest = line
                    .windows(2)
                    .map(|w| {
                        let d = sub(w[1], w[0]);
                        let l2 = dot(d, d);
                        let t = if l2 > 0.0 { (dot(sub(at, w[0]), d) / l2).clamp(0.0, 1.0) } else { 0.0 };
                        [w[0][0] + d[0] * t, w[0][1] + d[1] * t]
                    })
                    .min_by(|a, b| plan::space::dist(*a, at).total_cmp(&plan::space::dist(*b, at)));
                let Some(from) = nearest else { continue };
                let away = plan::space::dist(from, at);
                if away < 1e-6 {
                    continue;
                }
                let out = [(at[0] - from[0]) / away, (at[1] - from[1]) / away];
                let h = std::f64::consts::FRAC_1_SQRT_2;
                for step in NUDGE_STEPS {
                    for dir in [out, [(out[0] - out[1]) * h, (out[0] + out[1]) * h], [(out[0] + out[1]) * h, (out[1] - out[0]) * h]] {
                        if stop.load(Ordering::Relaxed) {
                            return drawing;
                        }
                        let to = [at[0] + dir[0] * step, at[1] + dir[1] * step];
                        let nm = |x: f64| (x * 1e6).round() as i64;
                        if !memo.1.insert((u.layer, u.net, [nm(at[0]), nm(at[1]), nm(to[0]), nm(to[1])])) {
                            continue;
                        }
                        let trial = match plan::shift_or(board, plan, site, to) {
                            Ok(trial) => trial,
                            Err(why) => {
                                if tell {
                                    eprintln!("WIRE_NUDGE {} via at {at:?} to {to:?}: not held: {why}", board.net_name(u.net));
                                }
                                continue;
                            }
                        };
                        // Drawing the whole plan again is most of the work: only where the
                        // wire itself can be drawn with the via there.
                        if !worth(board, plan, &trial, &drawing, memo, site, u) {
                            if tell {
                                eprintln!("WIRE_NUDGE {} via at {at:?} to {to:?}: the wire is not drawn even so", board.net_name(u.net));
                            }
                            continue;
                        }
                        let drawn = draw_with(board, &trial, None, memo, true).0;
                        if tell {
                            eprintln!("WIRE_NUDGE {} via at {at:?} to {to:?}: {} undrawn, were {before}", board.net_name(u.net), drawn.undrawn.len());
                        }
                        if drawn.undrawn.len() < before {
                            let what = format!("a via of {} moved from ({:.3}, {:.3}) to ({:.3}, {:.3}) for a wire of {}, drawn", board.net_name(net), at[0], at[1], to[0], to[1], board.net_name(u.net));
                            better = Some((trial, drawn, what));
                            break 'wires;
                        }
                    }
                }
            }
        }
        let Some((moved, drawn, what)) = better else { return drawing };
        (*plan, drawing) = (moved, drawn);
        said(&what, plan, Some(&drawing));
    }
}

/// Whether a via's move is worth drawing the whole plan again for: `trial` is the plan `was`
/// with the via numbered `site` moved, `drawing` what was drawn of `was`, and `u` a wire of
/// it that could not be drawn. On the board as it is drawn, with the via where it would
/// stand and without the wires that end in the via or that its new place is too near (they
/// would be drawn again), whether the wire can be drawn. A move this does not pass is not
/// tried further; one it passes is still judged by the whole plan drawn again. (Asking that
/// those wires could each be drawn again round it as well refused moves the whole drawing
/// then made good: the wire in `crates/wire/tests/corner.rs`.)
fn worth(board: &Board, was: &Plan, trial: &Plan, drawing: &Drawing, memo: &mut chain::Memo, site: usize, u: &Undrawn) -> bool {
    // A sheet read off again numbers its strands as they were laid, in their order.
    let renumber: Vec<HashMap<usize, usize>> = was.sheets.iter().map(|s| s.laid().enumerate().map(|(new, old)| (old, new)).collect()).collect();
    let mut wires: Vec<Wire> = Vec::with_capacity(drawing.wires.len());
    for w in &drawing.wires {
        let Some(&strand) = renumber[w.layer].get(&w.strand) else { return false };
        wires.push(Wire { strand, ..w.clone() });
    }
    let Some(&stuck) = renumber[u.layer].get(&u.strand) else { return false };
    let mut work = board.clone();
    let all = (1u64 << board.layers.len()) - 1;
    let mut vias: HashMap<ItemId, usize> = HashMap::new();
    let mut moved = None;
    for v in &trial.vias {
        let c = nm(v.at);
        let (r, drill) = plan::via_size(board, v.net);
        let id = work.insert(Item { kind: Kind::Via, net: v.net, layers: all, shape: Shape::Capsule { a: c, b: c, r }, hole: Some((c, drill)), locked: false, span: None });
        vias.insert(id, v.site);
        if v.site == site {
            moved = Some(id);
        }
    }
    let Some(moved) = moved else { return false };
    // The wires as they are drawn, but for those that end in the via: those follow it.
    let mut tracks: HashMap<ItemId, usize> = HashMap::new();
    let mut gone: Vec<usize> = Vec::new();
    for (i, w) in wires.iter().enumerate() {
        let Some(strand) = trial.sheets[w.layer].strands.get(w.strand) else { return false };
        if strand.from == End::Site(site) || strand.to == End::Site(site) {
            gone.push(i);
            continue;
        }
        tracks.extend(lay(&mut work, &w.pts, strand, w.layer).into_iter().map(|id| (id, i)));
    }
    // Nor those its new place is too near; too near anything else, and the move is no good.
    for fault in board::check_item(&work, moved) {
        for id in [Some(fault.a), fault.b].into_iter().flatten().filter(|&id| id != moved) {
            match tracks.get(&id) {
                Some(&w) => gone.push(w),
                None => return false,
            }
        }
    }
    gone.sort_unstable();
    gone.dedup();
    let off: Vec<ItemId> = tracks.iter().filter(|x| gone.contains(x.1)).map(|x| *x.0).collect();
    for id in off {
        work.remove(id);
        tracks.remove(&id);
    }
    let easel = Easel { board, plan: trial, layer: u.layer, sheet: &trial.sheets[u.layer], vias: &vias, middle: polar::middle(board) };
    matches!(one(&easel, &mut work, &wires, &tracks, memo, stuck, &gone, &[], None), Drawn::Wire(..))
}

/// A plan's drawing with what it could not draw got in where that can be ([`nudged`]): each
/// such wire drawn before the wires beside it, and then the vias beside those still not
/// drawn moved a little. The plan is left with its vias where they then stand.
pub fn nudge(board: &Board, plan: &mut Plan, drawing: Drawing) -> Drawing {
    nudged(board, plan, drawing, &mut chain::Memo::default(), &|_, _, _| (), &AtomicBool::new(false))
}

fn settle(board: &Board, plan: &mut Plan, memo: &mut chain::Memo, said: &dyn Fn(&str, &Plan, Option<&Drawing>), stop: &AtomicBool, squeezed: bool) -> Drawing {
    let mut best: Option<(usize, Plan, Drawing)> = None;
    // A round that only made wires narrower is not counted: a few of those.
    let (mut rounds, mut more) = (0, NARROWER);
    // What the round before came to: a round that comes to the same has changed nothing, and
    // the next would be the same again.
    let mut before: Option<u64> = None;
    while rounds < ROUNDS && !stop.load(Ordering::Relaxed) {
        rounds += 1;
        // A stub nothing starts from is not drawn.
        plan::tidy(board, plan);
        let drawing = draw_with(board, plan, None, memo, squeezed).0;
        said("drawn", plan, Some(&drawing));
        let open = plan.left.len() + drawing.undrawn.len();
        let stuck: Vec<(usize, plan::space::GapKey)> =
            drawing.undrawn.iter().filter_map(|u| Some((plan.sheets[u.layer].strands[u.strand].connection, u.gap.map(|g| plan::space::gap_key(g[0], g[1]))?))).collect();
        let same = before.replace(outcome(plan, &drawing, &stuck)) == before;
        if best.as_ref().is_none_or(|b| open < b.0) {
            best = Some((open, plan.clone(), drawing));
        }
        if open == 0 || stuck.is_empty() || same {
            break;
        }
        if plan::again(board, plan, &stuck) && more > 0 {
            more -= 1;
            rounds -= 1;
        }
        said("laid again", plan, None);
        // Laying again can leave a connection no way that had one.
        holed(board, plan, said, stop);
    }
    let (_, kept, drawing) = best.unwrap_or_else(|| (0, plan.clone(), Drawing::default()));
    *plan = kept;
    // What laying again has not got drawn: the vias beside it are moved a little.
    if squeezed && !drawing.undrawn.is_empty() {
        return nudged(board, plan, drawing, memo, said, stop);
    }
    drawing
}

/// The pads `drawing` leaves with too few spokes to their pour, as KiCad counts them once the
/// pours are filled round it, but for those in `before`, which the bare board has already.
pub(crate) fn starved(board: &Board, plan: &Plan, drawing: &Drawing, before: &[(ItemId, usize)]) -> Vec<board::Starved> {
    let (with, _) = onto(board, plan, drawing);
    board::Pours::likely(&with).starved(&with).into_iter().filter(|s| !before.contains(&(s.pad, s.layer))).collect()
}

/// What is wrong with `drawing` on the board once the pours are filled round it: how many
/// connections are still open, and how many pads are left too few spokes to their pour that
/// had enough on the bare board (KiCad's `starved_thermal`).
pub fn amiss(board: &Board, plan: &Plan, drawing: &Drawing) -> (usize, usize) {
    let before = bare_starved(board);
    (open(board, plan, drawing), starved(board, plan, drawing, &before).len())
}

/// The pads the bare board leaves with too few spokes already: the same whatever is drawn, so
/// worked out once by whoever asks [`starved`] of several drawings.
pub(crate) fn bare_starved(board: &Board) -> Vec<(ItemId, usize)> {
    board::Pours::likely(board).starved(board).iter().map(|s| (s.pad, s.layer)).collect()
}

/// The wires that shut in the pour a starved pad's spokes end in, each as its connection and
/// the gap of its strand nearest the pad: a spoke into a piece of pour that joins nothing
/// else is no spoke, and it is the wires round that piece that made it one.
pub fn shutting(board: &Board, plan: &Plan, drawing: &Drawing, starved: &[board::Starved]) -> Vec<(usize, plan::space::GapKey)> {
    let (with, new) = onto(board, plan, drawing);
    let pours = board::Pours::likely(&with);
    // The tracks of each wire, in the order `onto` lays them.
    let of_wire = drawing.wires.iter().enumerate().flat_map(|(w, wire)| std::iter::repeat_n(w, wire.pts.len().saturating_sub(1)));
    let mut out = Vec::new();
    for (&id, w) in new.iter().zip(of_wire) {
        let wire = &drawing.wires[w];
        for s in starved.iter().filter(|s| s.layer == wire.layer) {
            let Some(pad) = with.item(s.pad).filter(|p| p.net != wire.net) else { continue };
            if !s.pockets.iter().any(|&piece| pours.beside(&with, piece, id)) {
                continue;
            }
            let sheet = &plan.sheets[wire.layer];
            let strand = &sheet.strands[wire.strand];
            let b = pad.shape.bbox();
            let at = [(b.min.x + b.max.x) as f64 / 2e6, (b.min.y + b.max.y) as f64 / 2e6];
            let ends = |e: usize| sheet.space.edges[e].v.map(|v| sheet.space.verts[v]);
            let nearest = strand.crossings.iter().filter(|&&e| sheet.space.gap(e)).map(|&e| ends(e)).min_by(|x, y| chain::point_segment(at, x[0], x[1]).total_cmp(&chain::point_segment(at, y[0], y[1])));
            if let Some(gap) = nearest {
                let bar = (strand.connection, plan::space::gap_key(gap[0], gap[1]));
                if !out.contains(&bar) {
                    out.push(bar);
                }
            }
        }
    }
    out
}

/// How far `shape` reaches from `c` along `dir`, nm.
fn extent(shape: &Shape, c: board::Point, dir: [f64; 2]) -> f64 {
    let along = |p: board::Point| (p.x - c.x) as f64 * dir[0] + (p.y - c.y) as f64 * dir[1];
    match shape {
        Shape::Polygon(points) => points.iter().map(|p| along(*p)).fold(0.0, f64::max),
        Shape::Capsule { a, b, r } => along(*a).max(along(*b)) + *r as f64,
    }
}

/// How much farther than across its gap and the zone's least width a spoke drawn by hand may
/// reach for pour, nm, nearest first.
const TIE_ON: [f64; 5] = [0.0, 250_000.0, 500_000.0, 1_000_000.0, 1_500_000.0];

/// A spoke drawn by hand for pad `s` of `with`, the board with the drawing on it and `pours`
/// its pours: a straight track from the pad's middle across its gap and the zone's least
/// width on into pour that is not shut in, where the pad has no spoke already and the checker
/// passes it. One of the eight ways first, the diagonals before the others (a pad's own spokes
/// mostly run along its sides); then the ways between those that are not hard beside a spoke
/// the pad has; then each of them farther on
/// ([`TIE_ON`]), for the pour that a hole or a neighbour's clearance keeps a little way off
/// (a USB-C socket's ground pins beside its mounting holes, sra_dev_board's J1). The track is
/// left on `with`.
fn tie(with: &mut Board, pours: &board::Pours, s: &board::Starved, how: Hand) -> Option<Tie> {
    let pad = with.item(s.pad)?.clone();
    let b = pad.shape.bbox();
    let c = board::Point::new((b.min.x + b.max.x) / 2, (b.min.y + b.max.y) / 2);
    let gap = *with.relief_pads.get(&(s.pad, s.zone))? as f64;
    let least = with.zone_areas.iter().find(|z| z.zone == s.zone)?.min_thickness as f64;
    if !pad.shape.contains(c) {
        return None;
    }
    let class = plan::width(with, pad.net);
    let narrow = (class / 2.0).max(with.rules.min_track_width * 1e3).max(with.min_track_width_of(pad.net) as f64 / 1e6);
    if how == Hand::Bridge {
        // Straight to the middle of a pad its spoke meets the spoke of.
        for other in pours.bridged(with, s.pad, s.layer) {
            let Some(ob) = with.bbox(other) else { continue };
            let far = board::Point::new((ob.min.x + ob.max.x) / 2, (ob.min.y + ob.max.y) / 2);
            for width in [class, narrow] {
                let r = (width * 1e6 / 2.0).round() as i64;
                let id = with.insert(Item { kind: Kind::Track, net: pad.net, layers: 1 << s.layer, shape: Shape::Capsule { a: c, b: far, r }, hole: None, locked: false, span: None });
                if board::check_item(with, id).is_empty() {
                    let mm = |p: board::Point| [p.x as f64 / 1e6, p.y as f64 / 1e6];
                    return Some(Tie { layer: s.layer, net: pad.net, width, pts: [mm(c), mm(far)] });
                }
                with.remove(id);
            }
        }
        return None;
    }
    // Twenty-fourths of a turn: the eight ways, then those between them. None of those between
    // that lies nearer than an eighth of a turn to a spoke the pad has: a track hard beside a
    // spoke is no second way to the pour.
    let spokes: Vec<[f64; 2]> = with
        .near(s.layer, b)
        .into_iter()
        .filter_map(|q| with.item(q))
        .filter(|it| matches!(it.kind, Kind::Spoke { pad, .. } if pad == s.pad) && it.on(s.layer))
        .filter_map(|it| {
            let sb = it.shape.bbox();
            let (dx, dy) = (((sb.min.x + sb.max.x) / 2 - c.x) as f64, ((sb.min.y + sb.max.y) / 2 - c.y) as f64);
            let d = dx.hypot(dy);
            (d > 0.0).then(|| [dx / d, dy / d])
        })
        .collect();
    let beside = |turn: usize| {
        let (sin, cos) = (turn as f64 * std::f64::consts::TAU / 24.0).sin_cos();
        !turn.is_multiple_of(3) && spokes.iter().any(|d| d[0] * cos + d[1] * sin > (std::f64::consts::FRAC_PI_4 - 0.01).cos())
    };
    let turns: Vec<usize> = [3, 9, 15, 21, 0, 6, 12, 18].into_iter().chain((0..24).filter(|t: &usize| !t.is_multiple_of(3))).filter(|&t| how != Hand::Apart || !beside(t)).collect();
    for on in TIE_ON {
        for width in [class, narrow] {
            let r = (width * 1e6 / 2.0).round();
            for &turn in &turns {
                let (sin, cos) = (turn as f64 * std::f64::consts::TAU / 24.0).sin_cos();
                let reach = extent(&pad.shape, c, [cos, sin]);
                let at = |d: f64| board::Point::new(c.x + (cos * d).round() as i64, c.y + (sin * d).round() as i64);
                let (ring, far) = (at(reach + gap / 2.0), at(reach + gap + least + r + on));
                let own = |p: board::Point| {
                    with.near(s.layer, board::BBox::of([p])).into_iter().any(|q| with.item(q).is_some_and(|it| matches!(it.kind, Kind::Spoke { pad, .. } if pad == s.pad) && it.on(s.layer) && it.shape.contains(p)))
                };
                let leads_on = pours.piece(pad.net, s.layer, far, r as i64).is_some_and(|piece| how == Hand::Scrap || !s.pockets.contains(&piece));
                if !leads_on || (how == Hand::Apart && own(ring)) {
                    continue;
                }
                let id = with.insert(Item { kind: Kind::Track, net: pad.net, layers: 1 << s.layer, shape: Shape::Capsule { a: c, b: far, r: r as i64 }, hole: None, locked: false, span: None });
                if board::check_item(with, id).is_empty() {
                    let mm = |p: board::Point| [p.x as f64 / 1e6, p.y as f64 / 1e6];
                    return Some(Tie { layer: s.layer, net: pad.net, width, pts: [mm(c), mm(far)] });
                }
                with.remove(id);
            }
        }
    }
    None
}

/// Where a spoke drawn by hand may go ([`tie`]), the first that can be done taken.
#[derive(Clone, Copy, PartialEq)]
enum Hand {
    /// Well away from the spokes the pad has, into pour that leads on: a second way to the
    /// pour.
    Apart,
    /// Along a spoke that meets another pad's, to that pad's middle: the track a designer
    /// draws between two pads of a net that stand too near for pour between them and are
    /// joined by their spokes alone (TheTick's R8, test set).
    Bridge,
    /// Beside a spoke the pad has, or along it, into pour that leads on: more copper on the
    /// way it has, as a designer runs a track from such a pad along its one spoke into the
    /// pour (hm-mod-rpi-rtc's C3, test set). KiCad's check counts a track of the pad that ends
    /// in the pour as a spoke, wherever it runs.
    Beside,
    /// Into a scrap of pour that the pad's spoke ends in and that joins nothing else: the pad
    /// is joined to its net by its own wire, and the scrap, which no wire can take away, is
    /// what KiCad's check counts its one spoke by (TheTick's U2, BMS-bq76940's BMS1, test
    /// set). With a track of the pad in it the scrap joins two things and the check has its
    /// two.
    Scrap,
}

/// How far apart the places tried for a via in a piece of pour are, nm, and how many of them
/// the checker is asked about.
const STITCH_APART: i64 = 100_000;
const STITCH_TRIES: usize = 48;

/// A via for pad `s` of `with`, the board with the drawing on it and `pours` its pours: in a
/// piece of pour the pad's spokes end in that joins nothing else, where the via stands wholly
/// in that piece and wholly in the net's pour on another layer, and the checker passes it;
/// the place nearest the middle of the piece's room for one. The via is left on `with`.
fn stitch(with: &mut Board, pours: &board::Pours, s: &board::Starved) -> Option<Stitch> {
    let net = with.item(s.pad)?.net;
    let (r, drill) = plan::via_size(with, net);
    let all = (1u64 << with.layers.len()) - 1;
    for &pocket in &s.pockets {
        let leads_on = |p: board::Point| (0..with.layers.len()).filter(|&l| l != s.layer).any(|l| pours.piece(net, l, p, r).is_some_and(|k| !s.pockets.contains(&k)));
        let mut room: Vec<board::Point> = pours.room(pocket, r, STITCH_APART).into_iter().filter(|&p| leads_on(p)).collect();
        if room.is_empty() {
            continue;
        }
        let n = room.len() as i64;
        let middle = board::Point::new(room.iter().map(|p| p.x).sum::<i64>() / n, room.iter().map(|p| p.y).sum::<i64>() / n);
        room.sort_by(|a, b| a.distance(middle).total_cmp(&b.distance(middle)).then((a.x, a.y).cmp(&(b.x, b.y))));
        // Spread over the room where there is more of it than is tried.
        let every = room.len().div_ceil(STITCH_TRIES);
        for &p in room.iter().step_by(every) {
            let id = with.insert(Item { kind: Kind::Via, net, layers: all, shape: Shape::Capsule { a: p, b: p, r }, hole: Some((p, drill)), locked: false, span: None });
            if board::check_item(with, id).is_empty() {
                return Some(Stitch { net, at: [p.x as f64 / 1e6, p.y as f64 / 1e6] });
            }
            with.remove(id);
        }
    }
    None
}

/// `drawing` with a spoke drawn by hand for each pad it leaves short of spokes ([`tie`]), or,
/// where there is no room for one, a via that joins the pour its spokes end in to the net's
/// pour on another layer ([`stitch`]), or failing that a spoke drawn along one that meets
/// another pad's, beside one it has, or into the scrap of pour its spoke ends in ([`Hand`]),
/// and how many pads are short still.
///
/// A pad in `before`, short on the bare board already, is drawn a spoke too where there is
/// room, though it is not counted and gets no via. KiCad may well have passed it on the bare
/// board: its check counts the stump of a spoke that a neighbouring pad cuts off short of the
/// pad, and the wires round the pad then take the pour such a stump stands on.
fn tied(board: &Board, plan: &Plan, mut drawing: Drawing, before: &[(ItemId, usize)]) -> (Drawing, usize) {
    for _ in 0..SPOKES {
        let (mut with, _) = onto(board, plan, &drawing);
        let pours = board::Pours::likely(&with);
        let (mut ties, mut stitches, mut short) = (Vec::new(), Vec::new(), 0);
        for s in &pours.starved(&with) {
            let already = before.contains(&(s.pad, s.layer));
            short += usize::from(!already);
            if let Some(t) = tie(&mut with, &pours, s, Hand::Apart) {
                ties.push(t);
                continue;
            }
            if !already && let Some(via) = stitch(&mut with, &pours, s) {
                stitches.push(via);
                continue;
            }
            ties.extend(tie(&mut with, &pours, s, Hand::Bridge).or_else(|| tie(&mut with, &pours, s, Hand::Beside)).or_else(|| tie(&mut with, &pours, s, Hand::Scrap)));
        }
        if ties.is_empty() && stitches.is_empty() {
            return (drawing, short);
        }
        drawing.ties.extend(ties);
        drawing.stitches.extend(stitches);
    }
    let short = starved(board, plan, &drawing, before).len();
    (drawing, short)
}

/// Plans a stripped board and draws the plan ([`settle`]).
///
/// A net with a pour is left to its pour: the other nets are planned and drawn first, the
/// pours are filled round them, and only what the pours then leave apart is planned, each such
/// connection to the nearest pad of the other part or to a via standing in its pour. A pad
/// the wires then leave too few spokes, because they shut in the pour a spoke of it ends in,
/// is given one drawn by hand ([`Tie`]); where it has no room for one, the pour is joined to
/// the net's pour on another layer by a via ([`Stitch`]), or the wires that shut the
/// pour in are laid another way, if that leaves no more open than before.
///
/// A board that is not whole that way, and has parts whose pins stand nearer each other than
/// vias may, is routed with those parts' ways out settled first as well ([`plan::escape`]),
/// twice: with a row of vias a little way out for each row of such a part's pads, one for
/// each pad in the pads' order ([`plan::Fan::Spread`]), and with each pad's via at its tip
/// ([`plan::Fan::Tight`]); the connections then from via to via. And each of those two again
/// squeezed ([`WAYS`]): a wire that finds no path drawn before the wires beside it, and the
/// vias beside what is still not drawn moved a little. The one with fewest connections open
/// is kept (the first of them where two tie). The five are worked out side by side, on a
/// thread each, and the four fanned out are dropped where the first comes out whole. Which
/// is kept follows from what each comes to and never from which thread was quicker
/// ([`Race`]): a board routed again comes out the same.
///
/// A two-layer board with a ground side ([`plan::ground_side`]: the one side a pour covers,
/// or of two the one without the surface-mount parts) is routed one way more beside those,
/// as the first but with that side kept ([`plan::keep_ground`]): a track there costs four
/// times its length, so a connection runs on the other side and crosses this one in a short
/// hop where it must, as the designers of such boards do, and the pour stays in one piece.
/// Whole so, that is the board, whatever the others come to, and they are ended. Else it is
/// still taken where it leaves no more open than the best of them: keeping the pour whole
/// never costs a connection. It is given up where it falls well behind the first way as the
/// pours are joined ([`Race`]), so a board it does not suit is not held up by it.
pub fn route(board: &Board) -> (Plan, Drawing) {
    route_watched(board, &|_| (), &|way, why| eprintln!("wire: the {} way crashed and is left out: {why}", WAYS[way]))
}

/// What the ways of [`route`] are called where a run tells of them: the first, with a row of
/// vias a little way out of each fine-pitch part ([`plan::Fan::Spread`]), with a via at
/// each pin's tip ([`plan::Fan::Tight`]), and each of those two again squeezed: every wire
/// that finds no path drawn before the wires beside it, and the vias beside what is still
/// not drawn moved a little ([`nudged`]).
///
/// The last is the first again with the board's ground side kept ([`GROUND`]), for a
/// two-layer board that has one.
///
/// The squeezed ways are ways of their own, and not how the others are drawn, because what
/// they come to is another board and not always a better one (2026-11-30 and 12-01, with
/// every way squeezed: parallelogram p2-132-usb6 with filled vias 1, 9, 3, 0, 10 connections
/// open over five orders against 5, 6, 12, 11, 9, but easy2350 2 or 4 to 5 over thirteen
/// against a steady 3, and pendant p1-66 12 over five against 7). Side by side the one with
/// fewest open is kept, and a way that ties with an earlier one is not.
pub const WAYS: [&str; 6] = ["first", "spread", "tips", "spread2", "tips2", "ground"];

/// Which of [`WAYS`] is the one with the board's ground side kept.
const GROUND: usize = 5;

/// One stage of a run come to its end: which way it is of ([`WAYS`]), how long that way has
/// been at work, what was done, and the plan as it then stands, with its drawing where the
/// stage drew one. The drawing is that plan's, so the two can be written as a board.
pub struct Step<'a> {
    pub way: usize,
    pub seconds: f64,
    pub what: &'a str,
    pub plan: &'a Plan,
    pub drawing: Option<&'a Drawing>,
    /// The board has nets left to their pours and this way has not come to them yet: the
    /// plan holds none of their connections, so its counts are without what the pours will
    /// leave apart, and are not to be set beside the counts after.
    pub pours_to_come: bool,
}

/// [`route`], with each stage of each way told to `watch` as it ends, from the thread that
/// way is on: for a run to be followed while it goes, and for what it has so far to be kept
/// should it never end. What is told changes nothing of what is routed.
///
/// A way that panics is left out, `crashed` told which and with what, and the others are gone
/// on with: the fault is that way's, and what the others come to is still a board. Only when
/// every way has panicked does the first one's panic go on.
pub fn route_watched(board: &Board, watch: &(dyn Fn(&Step) + Sync), crashed: &dyn Fn(usize, &str)) -> (Plan, Drawing) {
    if std::env::var("WIRE_FIRST").is_ok() {
        let (plan, drawing) = route_with(board, None, false, &AtomicBool::new(false), &|_| (), watch).unwrap_or_else(|| (plan::start(board), Drawing::default()));
        let drawing = without_spare(board, &plan, drawing);
        let (plan, drawing) = loose::loose(board, &plan, &drawing);
        let (plan, drawing, _) = hops::hops(board, plan, drawing);
        return (plan, drawing);
    }
    let kept = raced(board, watch, crashed);
    let Some((_, plan, drawing)) = kept else { return (plan::start(board), Drawing::default()) };
    let said = |what: &str, plan: &Plan, drawing: &Drawing| {
        if std::env::var("WIRE_LOOSE").is_ok() {
            let (ends, lone) = loose::ends(board, plan, drawing);
            eprintln!("WIRE_LOOSE {what}: {} ends {:?}; {} vias {:?}", ends.len(), ends.iter().map(|(n, l, p)| (board.net_name(*n), *l, *p)).collect::<Vec<_>>(), lone.len(), lone.iter().map(|(n, p)| (board.net_name(*n), *p)).collect::<Vec<_>>());
        }
        // `WIRE_AT=x,y,r[;x,y,r...]`: the wires and vias with a corner within r of (x, y), in mm.
        if let Ok(at) = std::env::var("WIRE_AT") {
            for place in at.split(';') {
                let v: Vec<f64> = place.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                let [x, y, r] = v[..] else { continue };
                let near = |p: &P| (p[0] - x).hypot(p[1] - y) <= r;
                for w in drawing.wires.iter().filter(|w| w.pts.iter().any(near)) {
                    eprintln!("WIRE_AT {what} ({x}, {y}): wire {} layer {} strand {} width {} {:?}", board.net_name(w.net), w.layer, w.strand, w.width, w.pts);
                }
                for v in plan.vias.iter().filter(|v| near(&v.at)) {
                    eprintln!("WIRE_AT {what} ({x}, {y}): via {} {:?}", board.net_name(v.net), v.at);
                }
            }
        }
    };
    said("kept", &plan, &drawing);
    let drawing = without_spare(board, &plan, drawing);
    said("without spare", &plan, &drawing);
    // Vias and wires left joining nothing where a wire beside them could not be drawn.
    let (plan, drawing) = loose::loose(board, &plan, &drawing);
    said("loose", &plan, &drawing);
    // A net that steps up to another layer and down again for nothing, joined where it is.
    let (plan, drawing, _) = hops::hops(board, plan, drawing);
    said("hops", &plan, &drawing);
    // Each wire straighter where it steps sideways for nothing that is there any more.
    let (drawing, _) = straight::straight(board, &plan, &drawing);
    said("straight", &plan, &drawing);
    // Each piece that runs nearer other copper than it need, slid away from it where there is
    // room; and straighter again, where that has left a step nothing asks for.
    let (drawing, _) = spread::spread(board, &plan, &drawing);
    let (drawing, _) = straight::straight(board, &plan, &drawing);
    said("spread", &plan, &drawing);
    (plan, drawing)
}

/// The ways of [`WAYS`] side by side, and the one kept: with how many connections it leaves
/// open. None where none of them came to a board.
fn raced(board: &Board, watch: &(dyn Fn(&Step) + Sync), crashed: &dyn Fn(usize, &str)) -> Option<(usize, Plan, Drawing)> {
    // The ways side by side, each on a thread of its own. The fanned-out ones are for a board
    // the first leaves open, and are told to stop, at the end of what they are at, once the
    // first has come out whole and is sure to be kept; and a way well behind the others where
    // the pours are joined is told to stop too ([`Race`]). What is kept is as it would be with
    // one after the other and the same ways dropped.
    let race = Race::default();
    let (plain, fanned, ground) = std::thread::scope(|scope| {
        let race = &race;
        let fanned: Vec<_> = [(plan::Fan::Spread, false), (plan::Fan::Tight, false), (plan::Fan::Spread, true), (plan::Fan::Tight, true)].into_iter().enumerate().map(|(i, (fan, squeezed))| scope.spawn(move || race.run(i + 1, |told| route_with(board, Some(fan), squeezed, &race.stop[i + 1], told, watch)))).collect();
        // With the ground side kept, where the board has one: whole, and not given up on the
        // way, it ends the others.
        let ground = scope.spawn(move || {
            let drawn = race.run(GROUND, |told| route_as(board, None, false, true, &race.stop[GROUND], told, watch));
            if drawn.as_ref().is_some_and(|(plan, drawing)| open(board, plan, drawing) == 0) {
                race.ground_whole();
            }
            drawn
        });
        let plain = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| race.run(0, |told| route_with(board, None, false, &race.stop[0], told, watch))));
        let still = plain.as_ref().ok().and_then(|p| p.as_ref()).map(|p| open(board, &p.0, &p.1));
        if still == Some(0) {
            race.whole();
        }
        let mut ways = outlived(std::iter::once(plain).chain(fanned.into_iter().map(|f| f.join())).chain([ground.join()]).collect(), crashed).into_iter();
        let plain = ways.next().flatten();
        let mut fanned: Vec<_> = ways.collect();
        let ground = fanned.pop().flatten();
        (plain.zip(still), fanned, ground)
    });
    let dropped = race.dropped();
    let ground = ground.filter(|_| !dropped[GROUND]).map(|(plan, drawing)| (open(board, &plan, &drawing), plan, drawing));
    if ground.as_ref().is_some_and(|g| g.0 == 0) {
        return ground;
    }
    let mut kept: Option<(usize, Plan, Drawing)> = plain.filter(|_| !dropped[0]).map(|((plan, drawing), still)| (still, plan, drawing));
    for (i, way) in fanned.into_iter().enumerate() {
        if kept.as_ref().is_some_and(|k| k.0 == 0) {
            break;
        }
        let Some((other, drawn)) = way.filter(|_| !dropped[i + 1]) else { continue };
        let open = open(board, &other, &drawn);
        if kept.as_ref().is_none_or(|k| open < k.0) {
            kept = Some((open, other, drawn));
        }
    }
    // With the ground side kept and no more open than the best of the others: that one.
    match (ground, kept) {
        (Some(ground), Some(kept)) => Some(if ground.0 <= kept.0 { ground } else { kept }),
        (ground, kept) => ground.or(kept),
    }
}

/// What each way came to, a way that panicked having come to nothing: `crashed` is told which
/// and with what. All of them panicked: the first one's panic goes on, there being no board.
fn outlived<T>(ways: Vec<std::thread::Result<Option<T>>>, crashed: &dyn Fn(usize, &str)) -> Vec<Option<T>> {
    if !ways.is_empty() && ways.iter().all(|w| w.is_err()) {
        let first = ways.into_iter().find_map(|w| w.err()).expect("all are panics");
        std::panic::resume_unwind(first);
    }
    let came_to = |(way, w): (usize, std::thread::Result<Option<T>>)| {
        w.unwrap_or_else(|panic| {
            crashed(way, panic.downcast_ref::<String>().map(String::as_str).or_else(|| panic.downcast_ref::<&str>().copied()).unwrap_or("no message"));
            None
        })
    };
    ways.into_iter().enumerate().map(came_to).collect()
}

/// How far behind the way with fewest connections open another may be, where the pours are
/// joined, and still be gone on with: a quarter of what that one has open and this many more.
/// The rounds of laying again move a count by a few either way.
const BEHIND: usize = 3;

/// The ways of [`route`] side by side, and which of them are not worth going on with. Each
/// says how many connections it has open at each round of joining its pours ([`pour`]), and
/// when it has done with them. The rounds are judged in order, the first apart (nothing is
/// joined by then), each once every way still in has come to it or has done: a way whose
/// fewest open so far is more than [`BEHIND`] allows over the least of the ways' is dropped,
/// told to stop at the end of what it is at, and whatever it comes to is not taken. So which
/// are dropped follows from the counts alone, not from which thread was quicker, and a way
/// that is kept is worked out to its end as it would be alone.
///
/// The first way come out whole ends the others, which could do no better. Not at once: it
/// may have been well behind at a round the others have not come to yet, and would have been
/// dropped there, and stopped short of whole, had they been quicker. It waits for those
/// rounds to be judged ([`Race::whole`]), and ends the others only if it is still in then.
///
/// The way with the ground side kept ([`GROUND`]) is apart from all that. It is the board
/// wherever it comes out whole, so the first way come out whole does not end it, and its
/// counts drop no other way. It is set beside the first way alone, round by round, and given
/// up where its fewest open so far is more than [`BEHIND`] allows over the first way's: by
/// the first way's counts only, because those are the same however the threads fall (the
/// fanned-out ways tell as far as they came before they were ended), and no further than
/// the round the first way was itself dropped at, where it was. Come out whole, it waits as
/// the first way does for the rounds that could still have it given up
/// ([`Race::ground_whole`]), and then ends every other way.
#[derive(Default)]
struct Race {
    stop: [AtomicBool; WAYS.len()],
    state: std::sync::Mutex<Judged>,
    /// Woken whenever a way has told something: what [`Race::whole`] waits on.
    told: std::sync::Condvar,
}

#[derive(Default)]
struct Judged {
    /// Each way's connections open, round by round.
    open: [Vec<usize>; WAYS.len()],
    done: [bool; WAYS.len()],
    dropped: [bool; WAYS.len()],
    /// The last round judged.
    round: usize,
    /// The first way came out whole and is kept: the fanned-out ways are judged no more.
    over: bool,
    /// The round the first way was dropped at.
    first_dropped_at: Option<usize>,
    /// The last round the way with the ground side kept was set beside the first way at.
    ground_round: usize,
    /// The way with the ground side kept came out whole and is the board: nothing more is
    /// judged.
    ended: bool,
}

impl Judged {
    /// Whether the first way, done, is still in for good (true) or dropped (false); None
    /// while a round is still to be judged that could drop it. A way with [`BEHIND`] open or
    /// fewer at some round is behind no other from then on, so only the rounds before that
    /// one count: all of them, for a way that never had so few, which is then sure only once
    /// the others have told all they will.
    fn first_kept(&self) -> Option<bool> {
        if self.dropped[0] {
            return Some(false);
        }
        let fewest = self.open[0].iter().scan(usize::MAX, |least, &open| {
            *least = open.min(*least);
            Some(*least)
        });
        let judged = match fewest.enumerate().find(|&(_, least)| least <= BEHIND) {
            Some((round, _)) => self.round + 1 >= round,
            None => self.open[0].is_empty(),
        };
        (judged || (1..GROUND).all(|w| self.done[w] || self.dropped[w])).then_some(true)
    }

    /// Whether the way with the ground side kept, done, is still in for good (true) or given
    /// up (false); None while a round is still to be judged that could have it given up, as
    /// with [`Judged::first_kept`]. Every round is judged in the end ([`Race::beside_first`]),
    /// so it never waits for nothing.
    fn ground_kept(&self) -> Option<bool> {
        if self.dropped[GROUND] {
            return Some(false);
        }
        let fewest = self.open[GROUND].iter().scan(usize::MAX, |least, &open| {
            *least = open.min(*least);
            Some(*least)
        });
        let judged = match fewest.enumerate().find(|&(_, least)| least <= BEHIND) {
            Some((round, _)) => self.ground_round + 1 >= round,
            None => self.ground_round + 1 >= self.open[GROUND].len(),
        };
        judged.then_some(true)
    }
}

impl Race {
    /// Runs `way`, given what to tell its counts to (None once its pours are done with).
    fn run<T>(&self, way: usize, work: impl FnOnce(&dyn Fn(Option<usize>)) -> T) -> T {
        // Done with, however the work ends: a way that panics is not waited for.
        struct Done<'a>(&'a Race, usize);
        impl Drop for Done<'_> {
            fn drop(&mut self) {
                self.0.told(self.1, None);
            }
        }
        let _done = Done(self, way);
        work(&|open| self.told(way, open))
    }

    fn told(&self, way: usize, open: Option<usize>) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if s.ended || (s.over && way != GROUND) {
            // Done all the same, for whoever waits on it.
            s.done[way] |= open.is_none();
            self.told.notify_all();
            return;
        }
        match open {
            Some(open) if !s.done[way] => s.open[way].push(open),
            _ => s.done[way] = true,
        }
        self.told.notify_all();
        loop {
            let round = s.round + 1;
            let ways: Vec<usize> = (0..GROUND).filter(|&w| !s.dropped[w] && !s.open[w].is_empty()).collect();
            let all_there = (0..GROUND).all(|w| s.dropped[w] || s.done[w] || s.open[w].len() > round);
            if s.over || !all_there || !ways.iter().any(|&w| s.open[w].len() > round) {
                break;
            }
            let fewest = |w: usize| s.open[w].iter().take(round + 1).copied().min().unwrap_or(usize::MAX);
            let least = ways.iter().map(|&w| fewest(w)).min().unwrap_or(0);
            let behind: Vec<(usize, usize)> = ways.into_iter().map(|w| (w, fewest(w))).filter(|&(_, open)| open > least + least / 4 + BEHIND).collect();
            for (w, open) in behind {
                if std::env::var("WIRE_TIMES").is_ok() {
                    eprintln!("           {} dropped at round {round} of the pours: {open} open at its fewest, {least} the least", format_args!("the {} way", WAYS[w]));
                }
                s.dropped[w] = true;
                self.stop[w].store(true, Ordering::Relaxed);
                if w == 0 {
                    s.first_dropped_at = Some(round);
                }
            }
            s.round = round;
        }
        self.beside_first(&mut s);
    }

    /// The way with the ground side kept set beside the first way alone, each round once the
    /// first way has come to it or can tell no more, and once it is sure whether the first
    /// way is dropped by then: its counts after the round it is dropped at are as far as it
    /// came before it stopped, and not to be judged by.
    fn beside_first(&self, s: &mut Judged) {
        loop {
            let round = s.ground_round + 1;
            let sure = s.over || s.dropped[0] || s.round >= round || (0..GROUND).all(|w| s.done[w] || s.dropped[w]);
            let there = s.dropped[0] || s.done[0] || s.open[0].len() > round;
            if s.dropped[GROUND] || s.open[GROUND].len() <= round || !sure || !there {
                break;
            }
            let to = s.first_dropped_at.map_or(round, |at| at.min(round));
            let fewest = |w: usize, to: usize| s.open[w].iter().take(to + 1).copied().min().unwrap_or(usize::MAX);
            let (first, ground) = (fewest(0, to), fewest(GROUND, round));
            if ground > first.saturating_add(first / 4 + BEHIND) {
                if std::env::var("WIRE_TIMES").is_ok() {
                    eprintln!("           the ground way given up at round {round} of the pours: {ground} open at its fewest, {first} the first way's");
                }
                s.dropped[GROUND] = true;
                self.stop[GROUND].store(true, Ordering::Relaxed);
            }
            s.ground_round = round;
        }
    }

    fn dropped(&self) -> [bool; WAYS.len()] {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).dropped
    }

    /// The first way has come out whole. Waits until it is known whether it is kept
    /// ([`Judged::first_kept`]), the other ways going on meanwhile; kept, it ends them, and
    /// nothing more is judged. Whether it was kept.
    fn whole(&self) -> bool {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if s.ended {
                return false;
            }
            if let Some(kept) = self.settle(&mut s) {
                return kept;
            }
            s = self.told.wait(s).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// The way with the ground side kept has come out whole. Waits until it is known whether
    /// it is kept ([`Judged::ground_kept`]); kept, it is the board: every other way is ended
    /// and nothing more is judged. Whether it was kept.
    fn ground_whole(&self) -> bool {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(kept) = self.ground_settle(&mut s) {
                return kept;
            }
            s = self.told.wait(s).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// [`Race::ground_whole`] as far as it can be told now: None while it has to wait.
    fn ground_settle(&self, s: &mut Judged) -> Option<bool> {
        let kept = s.ground_kept()?;
        if kept {
            s.ended = true;
            self.stop[..GROUND].iter().for_each(|stop| stop.store(true, Ordering::Relaxed));
            self.told.notify_all();
        }
        Some(kept)
    }

    /// [`Race::whole`] as far as it can be told now: None while it has to wait.
    fn settle(&self, s: &mut Judged) -> Option<bool> {
        let kept = s.first_kept()?;
        if kept {
            s.over = true;
            self.stop[..GROUND].iter().for_each(|stop| stop.store(true, Ordering::Relaxed));
            // The first way is sure now, and the one with the ground side kept may be waiting
            // on that.
            self.beside_first(s);
            self.told.notify_all();
        }
        Some(kept)
    }
}

/// `drawing` with the copper its nets have no need of taken out ([`spare::spare`]), where
/// that leaves no more connections open and no more pads short of spokes: a track that lies
/// in its net's pour can be all that joins a piece of the pour, and a track from a pad into
/// its pour counts as a spoke of the pad. Where it does leave more, the nets with pours are
/// left as they are; and where that does too, all are.
fn without_spare(board: &Board, plan: &Plan, drawing: Drawing) -> Drawing {
    let mut poured: Vec<u32> = board.zone_areas.iter().map(|z| z.net).collect();
    poured.sort_unstable();
    poured.dedup();
    let was = amiss(board, plan, &drawing);
    for leave in [&[][..], &poured[..]] {
        let (less, taken) = spare::spare(board, plan, &drawing, leave);
        // (Nothing taken out, and no via joined to its track either.)
        if taken == 0 && less.wires.len() == drawing.wires.len() {
            continue;
        }
        let now = amiss(board, plan, &less);
        if now.0 <= was.0 && now.1 <= was.1 {
            return less;
        }
    }
    drawing
}

/// [`route`] one way: with the fine-pitch parts' ways out settled first, or without. None
/// where there is no such part.
fn route_with(board: &Board, fan: Option<plan::Fan>, squeezed: bool, stop: &AtomicBool, told: &dyn Fn(Option<usize>), watch: &(dyn Fn(&Step) + Sync)) -> Option<(Plan, Drawing)> {
    route_as(board, fan, squeezed, false, stop, told, watch)
}

/// [`route_with`], and with `ground` the board's ground side kept ([`plan::keep_ground`]):
/// None where it has none. Such a way tells of its stages as the one of [`WAYS`] it is.
fn route_as(board: &Board, fan: Option<plan::Fan>, squeezed: bool, ground: bool, stop: &AtomicBool, told: &dyn Fn(Option<usize>), watch: &(dyn Fn(&Step) + Sync)) -> Option<(Plan, Drawing)> {
    let mut poured: Vec<u32> = board.zone_areas.iter().filter(|z| !z.kept && z.net != 0).map(|z| z.net).collect();
    poured.sort_unstable();
    poured.dedup();
    if ground && plan::ground_side(board).is_none() {
        return None;
    }
    let lines = board::connectivity_without_pours(board).airlines;
    let mut memo = chain::Memo::default();
    let times = std::env::var("WIRE_TIMES").is_ok();
    let clock = std::time::Instant::now();
    let way = match fan {
        _ if ground => GROUND,
        None => 0,
        Some(plan::Fan::Spread) => 1,
        Some(plan::Fan::Tight) => 2,
    } + if squeezed { 2 } else { 0 };
    // Whether the nets left to their pours are still to be planned: until the pours' first
    // round, the plan holds none of their connections.
    let pours_to_come = std::cell::Cell::new(!poured.is_empty());
    let said = |what: &str, plan: &Plan, drawing: Option<&Drawing>| {
        if what.starts_with("poured") {
            pours_to_come.set(false);
        }
        watch(&Step { way, seconds: clock.elapsed().as_secs_f64(), what, plan, drawing, pours_to_come: pours_to_come.get() });
        if times {
            eprintln!("{:7.2} s  {}{what}: {} strands, {} vias, {} left{}", clock.elapsed().as_secs_f64(), match way { 1 => "ways out first, ", 2 => "ways out at the tips, ", 3 => "ways out first, squeezed, ", 4 => "ways out at the tips, squeezed, ", GROUND => "ground side kept, ", _ => "" }, plan.sheets.iter().map(|s| s.laid().count()).sum::<usize>(), plan.vias.len(), plan.left.len(), drawing.map_or(String::new(), |d| format!(", {} drawn, {} not", d.wires.len(), d.undrawn.len())));
            if std::env::var("WIRE_LEFT").is_ok() {
                let pad = |id: ItemId| match board.item(id).map(|it| &it.kind) {
                    Some(board::Kind::Pad { footprint, number, .. }) => format!("{}-{number}", board.footprints[*footprint].reference),
                    _ => "?".to_string(),
                };
                let left: Vec<String> = plan.left.iter().map(|l| format!("{} {} to {} (barred from {} gaps{})", board.net_name(l.net), pad(l.from), pad(l.to), plan.wants[l.connection].avoid.len(), plan.wants[l.connection].narrow.map_or(String::new(), |n| format!(", {n:.3} mm wide")))).collect();
                let not: Vec<String> = drawing.map_or(Vec::new(), |d| d.undrawn.iter().map(|u| format!("{} [{}]{}", board.net_name(u.net), u.why, u.gap.map_or(String::new(), |g| format!(" at the gap ({:.3}, {:.3}) ({:.3}, {:.3}) of {}", g[0][0], g[0][1], g[1][0], g[1][1], board.layers[u.layer])))).collect());
                eprintln!("           no way: {}; not drawn: {}", if left.is_empty() { "none".to_string() } else { left.join(", ") }, if not.is_empty() { "none".to_string() } else { not.join(", ") });
                // A net in pieces that the plan does not know of: none of its connections is
                // said to have no way.
                for (net, pieces) in plan::apart(plan).into_iter().filter(|(net, _)| !poured.contains(net)) {
                    eprintln!("           in pieces unknown to the plan: {} {}", board.net_name(net), pieces.iter().map(|p| format!("[{}]", p.iter().map(|&id| pad(id)).collect::<Vec<_>>().join(" "))).collect::<Vec<_>>().join(" "));
                }
            }
        }
    };
    // Told to stop: at the end of each thing it does, it does no more.
    let stopped = || stop.load(Ordering::Relaxed);
    let wants: Vec<plan::Want> = plan::wants(&lines).into_iter().filter(|w| !poured.contains(&w.net)).collect();
    let mut plan = if let Some(fan) = fan {
        let (spots, stubs) = plan::escape(board, &wants, fan);
        if stubs.is_empty() {
            return None;
        }
        let mut plan = plan::start_from(board, spots);
        plan::add(board, &mut plan, stubs);
        said("fanned out", &plan, None);
        plan
    } else {
        plan::start(board)
    };
    if ground && !plan::keep_ground(board, &mut plan) {
        return None;
    }
    if stopped() {
        return None;
    }
    // On a board made with its vias filled: a link between neighbouring pads that needed a
    // via is given a hole in each pad, and the board is planned again from the start with
    // those holes there.
    let begun = board.filled_vias.then(|| plan.clone());
    plan::add(board, &mut plan, wants.clone());
    if let Some(mut again) = begun {
        let pads = plan::served_by_holes(board, &plan);
        if !stopped() && !pads.is_empty() && plan::holes_before(board, &mut again, pads) > 0 {
            said("planned, and holes put in the pads of links that took vias", &plan, None);
            plan::add(board, &mut again, wants);
            plan = again;
        }
    }
    said("planned", &plan, None);
    holed(board, &mut plan, &said, stop);
    // WIRE_FIRST: the first plan and its drawing, with nothing laid again and no pours: what
    // the plan lays that cannot be drawn.
    if std::env::var("WIRE_FIRST").is_ok() {
        plan::tidy(board, &mut plan);
        let drawing = draw_with(board, &plan, None, &mut memo, false).0;
        said("drawn", &plan, Some(&drawing));
        return Some((plan, drawing));
    }
    let mut drawing = settle(board, &mut plan, &mut memo, &said, stop, squeezed);
    if poured.is_empty() {
        return Some((plan, drawing));
    }
    drawing = pour(board, &mut plan, drawing, &poured, &mut memo, &said, stop, &|open| told(Some(open)), squeezed);
    if ground {
        drawing = let_ground(board, &mut plan, drawing, &poured, &mut memo, &said, stop, &|open| told(Some(open)), squeezed);
    }
    drawing = stitched(board, &plan, drawing, &poured);
    told(None);
    if stopped() {
        return None;
    }
    let before: Vec<(ItemId, usize)> = board::Pours::likely(board).starved(board).iter().map(|s| (s.pad, s.layer)).collect();
    let (mut drawing, mut short) = tied(board, &plan, drawing, &before);
    for _ in 0..SPOKES {
        if short == 0 {
            break;
        }
        let bars = shutting(board, &plan, &drawing, &starved(board, &plan, &drawing, &before));
        said(&format!("{short} pads short of spokes, {} wires shutting them in", bars.len()), &plan, None);
        if bars.is_empty() {
            break;
        }
        let mut other = plan.clone();
        plan::bar(board, &mut other, &bars);
        let redrawn = settle(board, &mut other, &mut memo, &said, stop, squeezed);
        let redrawn = pour(board, &mut other, redrawn, &poured, &mut memo, &said, stop, &|_| (), squeezed);
        let redrawn = stitched(board, &other, redrawn, &poured);
        if stopped() {
            return None;
        }
        let (redrawn, left) = tied(board, &other, redrawn, &before);
        if (open(board, &other, &redrawn), left) >= (open(board, &plan, &drawing), short) {
            break;
        }
        (plan, drawing, short) = (other, redrawn, left);
    }
    Some((plan, drawing))
}

/// What a board routed with its ground side kept still has open is laid again with that side
/// let to it at the price of the other, the rest staying where it is: a wire that cannot be
/// drawn among the others on the crowded side runs on the ground side, and the board comes
/// out whole with the rest of that side kept. The plan and drawing are left as they were
/// where that leaves no fewer open. (gb-hardware_GB-CART256K-A, 2026-12-10: one data line
/// not drawn with the back kept, so the board was the first way's, its back in six pieces of
/// pour, 1,382 mm2; with this the back is in two, 2,251 mm2, its designer's 2,096 in one.
/// The same again with the side still dear closes neither that board nor computie_Z80Proto.)
#[allow(clippy::too_many_arguments)]
fn let_ground(board: &Board, plan: &mut Plan, drawing: Drawing, poured: &[u32], memo: &mut chain::Memo, said: &dyn Fn(&str, &Plan, Option<&Drawing>), stop: &AtomicBool, told: &dyn Fn(usize), squeezed: bool) -> Drawing {
    let was = open(board, plan, &drawing);
    if was == 0 || plan.planes.is_empty() || stop.load(Ordering::Relaxed) {
        return drawing;
    }
    let (kept, drawn) = (plan.clone(), drawing);
    plan.planes.clear();
    said(&format!("{was} open with the ground side kept: that side let to them"), plan, None);
    let drawing = settle(board, plan, memo, said, stop, squeezed);
    let drawing = pour(board, plan, drawing, poured, memo, said, stop, told, squeezed);
    if open(board, plan, &drawing) >= was {
        *plan = kept;
        return drawn;
    }
    drawing
}

/// Plans and draws what the pours leave apart, and then what they leave apart once that is
/// drawn: a wire laid to join one pad can cut the pour another was joined by, or the pour a
/// connection laid before it ends in. A round may leave more open than it found: the plan and
/// the drawing are left as they were when fewest connections were open.
#[allow(clippy::too_many_arguments)]
fn pour(board: &Board, plan: &mut Plan, mut drawing: Drawing, poured: &[u32], memo: &mut chain::Memo, said: &dyn Fn(&str, &Plan, Option<&Drawing>), stop: &AtomicBool, told: &dyn Fn(usize), squeezed: bool) -> Drawing {
    // The connection the plan has already for a pair of pads.
    let had = |plan: &Plan, w: &plan::Want| plan.wants.iter().position(|x| x.net == w.net && !x.stub && ((x.from, x.to) == (w.from, w.to) || (x.from, x.to) == (w.to, w.from)));
    // How many were found the round before: a round that finds no fewer is the last.
    let mut found = usize::MAX;
    // How many times each connection has been laid again.
    let mut again_so_far: HashMap<usize, usize> = HashMap::new();
    // The plan and drawing as they were when fewest connections were open: a round may leave
    // more open than it found.
    let mut best: Option<(usize, Plan, Drawing)> = None;
    for _ in 0..POURS {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let (mut wants, open) = left_by_pours(board, plan, &drawing, poured);
        told(open);
        if best.as_ref().is_none_or(|b| open < b.0) {
            best = Some((open, plan.clone(), drawing.clone()));
        }
        // A connection the plan has already, open all the same: it ended at a via in pour
        // that wires laid since have cut off. It is taken out, so that its own copper counts
        // for nothing, and laid again to where the pour reaches now.
        let mut again: Vec<usize> = wants.iter().filter_map(|w| had(plan, w)).collect();
        again.sort_unstable();
        again.dedup();
        if !again.is_empty() {
            plan::lift_out(board, plan, &again);
            drawing = draw_with(board, plan, None, memo, squeezed).0;
            wants = left_by_pours(board, plan, &drawing, poured).0;
        }
        let (renewed, rest): (Vec<plan::Want>, Vec<plan::Want>) = wants.into_iter().partition(|w| had(plan, w).is_some());
        let mut renewed: Vec<(usize, plan::Want)> = renewed.into_iter().filter_map(|w| had(plan, &w).map(|c| (c, w))).collect();
        renewed.sort_by_key(|r| r.0);
        renewed.dedup_by_key(|r| r.0);
        said(&format!("poured, {open} open: {} left by the pours and {} to lay again", rest.len(), renewed.len()), plan, None);
        if rest.is_empty() && renewed.is_empty() && again.is_empty() {
            // Nothing done since it was counted: it is the best, or as good.
            return match best {
                Some((fewest, kept, drawn)) if fewest < open => {
                    *plan = kept;
                    drawn
                }
                _ => drawing,
            };
        }
        // One laid again before and open again: its wire moves the wires beside it, and those
        // cut the pour it ends in. It goes all the way to the pad.
        for (c, want) in renewed.iter_mut() {
            let times = again_so_far.entry(*c).or_insert(0);
            *times += 1;
            if *times > 1 {
                want.into.clear();
            }
        }
        let times: Vec<usize> = renewed.iter().map(|(c, _)| again_so_far[c]).collect();
        let stalled = last_round(found, rest.len(), &times);
        found = rest.len() + renewed.len();
        plan::renew(board, plan, renewed);
        plan::add(board, plan, rest);
        said("planned", plan, None);
        holed(board, plan, said, stop);
        drawing = settle(board, plan, memo, said, stop, squeezed);
        if stalled {
            break;
        }
    }
    if let Some((fewest, kept, drawn)) = best
        && fewest < open(board, plan, &drawing)
    {
        (*plan, drawing) = (kept, drawn);
    }
    drawing
}

/// How far round a connection the pours leave open a place is looked for where a via would
/// join its two sides, and how far apart the places looked at are, nm.
const JOIN_REACH: i64 = 5_000_000;
const JOIN_APART: i64 = 250_000;

/// The connections the pours still leave open, joined by a via each where they can be: a
/// connection whose two sides each reach a piece of the net's pour, one piece lying over the
/// other on another layer, is made by a via of the net standing in both, if the checker
/// passes one. The rounds of [`pour`] lay a wire for such a connection, and the wire can move
/// the wires beside it to part the pours again; a via through both moves nothing.
fn stitched(board: &Board, plan: &Plan, mut drawing: Drawing, poured: &[u32]) -> Drawing {
    for _ in 0..SPOKES {
        let (mut with, _) = onto(board, plan, &drawing);
        let pours = board::Pours::of(&with);
        let joined = board::connectivity_poured(&with, &pours);
        // The cluster of copper each piece of pour is part of.
        let mut cluster_of: HashMap<usize, usize> = HashMap::new();
        for (&id, &cluster) in &joined.cluster {
            let Some(item) = with.item(id) else { continue };
            if !poured.contains(&item.net) {
                continue;
            }
            for layer in (0..with.layers.len()).filter(|l| item.on(*l)) {
                for piece in pours.joined(&with, id, layer) {
                    cluster_of.insert(piece, cluster);
                }
            }
        }
        let all = (1u64 << with.layers.len()) - 1;
        let mut made = Vec::new();
        for line in joined.airlines.iter().filter(|a| poured.contains(&a.net)) {
            let (Some(&a), Some(&b)) = (joined.cluster.get(&line.from_item), joined.cluster.get(&line.to_item)) else { continue };
            let (r, drill) = plan::via_size(&with, line.net);
            // The places round the connection where a via would stand in pour of both sides.
            let (lo, hi) = ((line.from.x.min(line.to.x) - JOIN_REACH, line.from.y.min(line.to.y) - JOIN_REACH), (line.from.x.max(line.to.x) + JOIN_REACH, line.from.y.max(line.to.y) + JOIN_REACH));
            let mut places: Vec<board::Point> = Vec::new();
            for y in (lo.1..=hi.1).step_by(JOIN_APART as usize) {
                for x in (lo.0..=hi.0).step_by(JOIN_APART as usize) {
                    let p = board::Point::new(x, y);
                    let here: Vec<usize> = (0..with.layers.len()).filter_map(|l| pours.piece(line.net, l, p, r).and_then(|k| cluster_of.get(&k).copied())).collect();
                    if here.contains(&a) && here.contains(&b) {
                        places.push(p);
                    }
                }
            }
            // The nearest the connection's two ends first.
            places.sort_by(|p, q| (p.distance(line.from) + p.distance(line.to)).total_cmp(&(q.distance(line.from) + q.distance(line.to))).then((p.x, p.y).cmp(&(q.x, q.y))));
            for &p in places.iter().step_by(places.len().div_ceil(STITCH_TRIES).max(1)) {
                let id = with.insert(Item { kind: Kind::Via, net: line.net, layers: all, shape: Shape::Capsule { a: p, b: p, r }, hole: Some((p, drill)), locked: false, span: None });
                if board::check_item(&with, id).is_empty() {
                    made.push(Stitch { net: line.net, at: [p.x as f64 / 1e6, p.y as f64 / 1e6] });
                    break;
                }
                with.remove(id);
            }
        }
        if made.is_empty() {
            break;
        }
        drawing.stitches.extend(made);
    }
    drawing
}

/// Whether a round of [`pour`] is the last: it found no fewer connections to make than the
/// round before (`found`), of them `left` new ones and one for each of `again`, how many times
/// that one has been laid again with this round. Unless one of those is about to be laid a
/// way not tried yet: the first time into the pour as it is now, the second all the way to
/// the pad (deskbot_breakout's ground pin, whose wire into the pour each time moved the wires
/// beside it to shut that pour in: the round that would have taken it to the pad never came).
fn last_round(found: usize, left: usize, again: &[usize]) -> bool {
    left + again.len() >= found && again.iter().all(|&times| times > 2)
}

/// How many times at most the pours are filled to see what they leave apart: fewer where a
/// round finds no less to do than the one before.
const POURS: usize = 6;
/// How many times wires that shut a pad's spokes in are laid another way, and how many
/// spokes a pad may be drawn by hand.
const SPOKES: usize = 3;

/// How many times pads are given holes: a connection laid by one can leave another with no way.
const HOLE_ROUNDS: usize = 3;

/// The board with the drawing's copper on it: the wires as tracks, the plan's vias, the ties
/// and then the stitches, and which items those are.
pub fn onto(board: &Board, plan: &Plan, drawing: &Drawing) -> (Board, Vec<ItemId>) {
    let mut out = board.clone();
    let mut new = Vec::new();
    let at = |p: P| board::Point::new((p[0] * 1e6).round() as i64, (p[1] * 1e6).round() as i64);
    for w in &drawing.wires {
        for seg in w.pts.windows(2) {
            let shape = Shape::Capsule { a: at(seg[0]), b: at(seg[1]), r: (w.width * 1e6 / 2.0).round() as i64 };
            new.push(out.insert(Item { kind: Kind::Track, net: w.net, layers: 1 << w.layer, shape, hole: None, locked: false, span: None }));
        }
    }
    let all = (1u64 << board.layers.len()) - 1;
    for v in &plan.vias {
        let c = at(v.at);
        let (r, drill) = plan::via_size(board, v.net);
        new.push(out.insert(Item { kind: Kind::Via, net: v.net, layers: all, shape: Shape::Capsule { a: c, b: c, r }, hole: Some((c, drill)), locked: false, span: None }));
    }
    for t in &drawing.ties {
        let shape = Shape::Capsule { a: at(t.pts[0]), b: at(t.pts[1]), r: (t.width * 1e6 / 2.0).round() as i64 };
        new.push(out.insert(Item { kind: Kind::Track, net: t.net, layers: 1 << t.layer, shape, hole: None, locked: false, span: None }));
    }
    for v in &drawing.stitches {
        let c = at(v.at);
        let (r, drill) = plan::via_size(board, v.net);
        new.push(out.insert(Item { kind: Kind::Via, net: v.net, layers: all, shape: Shape::Capsule { a: c, b: c, r }, hole: Some((c, drill)), locked: false, span: None }));
    }
    (out, new)
}

/// The board file's text with its unlocked tracks and vias taken out and the drawing put in.
pub fn write(text: &str, original: &Board, plan: &Plan, drawing: &Drawing) -> String {
    write_over(text, original, plan, drawing, &|_| true)
}

/// [`write`], with only the unlocked tracks and vias `gone` says taken out.
pub fn write_over(text: &str, original: &Board, plan: &Plan, drawing: &Drawing, gone: &dyn Fn(ItemId) -> bool) -> String {
    let mut edit = kicad::write::Edit { uuid_seed: Some(1), ..Default::default() };
    edit.remove = original.items().filter(|(id, i)| matches!(i.kind, Kind::Track | Kind::Via) && !i.locked && gone(*id)).filter_map(|(_, i)| i.span).collect();
    let m = |p: P| [p[0] / 1e3, p[1] / 1e3];
    for w in &drawing.wires {
        let (width, layer, net) = (w.width / 1e3, original.layers[w.layer].clone(), original.file_net(w.net));
        for piece in polar::pieces(&w.pts) {
            match piece {
                polar::Piece::Line(a, b) => edit.tracks.push(kicad::write::NewTrack { start: m(a), end: m(b), width, layer: layer.clone(), net, locked: false }),
                polar::Piece::Arc(a, mid, b) => edit.arcs.push(kicad::write::NewArc { start: m(a), mid: m(mid), end: m(b), width, layer: layer.clone(), net, locked: false }),
            }
        }
    }
    for t in &drawing.ties {
        edit.tracks.push(kicad::write::NewTrack { start: m(t.pts[0]), end: m(t.pts[1]), width: t.width / 1e3, layer: original.layers[t.layer].clone(), net: original.file_net(t.net), locked: false });
    }
    let (Some(top), Some(bottom)) = (original.layers.first(), original.layers.last()) else { return kicad::write::apply(text, &edit) };
    for (at, net) in plan.vias.iter().map(|v| (v.at, v.net)).chain(drawing.stitches.iter().map(|v| (v.at, v.net))) {
        let (r, drill) = plan::via_size(original, net);
        edit.vias.push(kicad::write::NewVia { at: m(at), size: 2.0 * r as f64 / 1e9, drill: 2.0 * drill as f64 / 1e9, layers: [top.clone(), bottom.clone()], net: original.file_net(net), locked: false });
    }
    kicad::write::apply(text, &edit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use plan::strands::Strand;

    /// Three strands side by side in a gap, the last two of one net: those two lie on each
    /// other as one track, so the first and the last are as far apart as two tracks are, and
    /// the first two the same.
    #[test]
    fn strands_of_one_net_beside_each_other_take_one_tracks_room_between_drawn_wires() {
        let text = "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
            (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user))
            (net 0 \"\") (net 1 \"A\") (net 2 \"B\")
            (gr_rect (start 0 0) (end 20 20) (layer \"Edge.Cuts\") (width 0.1)))";
        let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.2,"min_track_width":0.1}}},
            "net_settings":{"classes":[{"name":"Default","clearance":0.2,"track_width":0.1,"via_diameter":0.8,"via_drill":0.4}]}}"#;
        let (pcb, copper) = kicad::parse_board(text).unwrap();
        let board = Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap());
        let mut sheet = Sheet::new(plan::Space::new(&board, 0, &[], &Default::default()));
        let end = End::Site(0);
        for net in [2, 1, 1] {
            sheet.strands.push(Strand { net, connection: 0, from: end, to: end, width: 0.1, crossings: Vec::new() });
        }
        let on = [(0, 0), (1, 0), (2, 0)];
        assert!((apart(&board, &sheet, &on) - 0.3).abs() < 1e-9, "{}", apart(&board, &sheet, &on));
        assert!((apart(&board, &sheet, &on[..2]) - 0.3).abs() < 1e-9);
        assert!(apart(&board, &sheet, &on[1..]).abs() < 1e-9);
    }
}

/// A race of the first three ways: the squeezed ones have done before it starts.
#[cfg(test)]
fn three() -> Race {
    let race = Race::default();
    (3..WAYS.len()).for_each(|w| race.told(w, None));
    race
}

#[cfg(test)]
mod race {
    use super::*;

    /// The counts of three ways round by round, told in the given order of ways.
    fn told(counts: [&[usize]; 3], order: &[usize]) -> ([bool; 3], [bool; 3]) {
        let race = three();
        let mut next = [0; 3];
        for &w in order {
            match counts[w].get(next[w]) {
                Some(&open) => race.told(w, Some(open)),
                None => race.told(w, None),
            }
            next[w] += 1;
        }
        (std::array::from_fn(|w| race.dropped()[w]), std::array::from_fn(|w| race.stop[w].load(Ordering::Relaxed)))
    }

    #[test]
    fn a_way_well_behind_once_the_pours_are_joined_is_dropped_whichever_is_quicker() {
        // p2-132-usb6: the first way, ways out first, ways out at the tips.
        let counts: [&[usize]; 3] = [&[148, 39, 32, 34], &[142, 38, 31], &[146, 23, 25]];
        // One after the other, turn about, and the last first.
        let orders: [&[usize]; 3] = [&[0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2], &[0, 1, 2, 0, 1, 2, 0, 1, 2, 0, 1, 2, 0], &[2, 2, 2, 2, 1, 1, 1, 1, 0, 0, 0, 0, 0]];
        for order in orders {
            assert_eq!(told(counts, order), ([true, true, false], [true, true, false]), "{order:?}");
        }
        // Not before the slowest has come to the round: the quick one says nothing of the others.
        assert_eq!(told(counts, &[2, 2, 2, 2, 1, 1, 1, 0]).0, [false; 3]);
        assert_eq!(told(counts, &[2, 2, 2, 2, 1, 1, 1, 0, 0]).0, [true, true, false]);
    }

    #[test]
    fn ways_near_each_other_all_go_on_and_the_first_round_says_nothing() {
        // The first round is before anything is joined: far apart there, and nothing dropped.
        let counts: [&[usize]; 3] = [&[90, 12, 9], &[40, 10, 11], &[41, 14, 8]];
        assert_eq!(told(counts, &[0, 1, 2, 0, 1, 2, 0, 1, 2, 0, 1, 2]).0, [false; 3]);
        // A way with no fine-pitch part to fan out says nothing and is done at once; one that
        // comes out whole drops one with more than a few open.
        let counts: [&[usize]; 3] = [&[20, 0], &[], &[22, 5]];
        assert_eq!(told(counts, &[1, 0, 2, 0, 2, 0, 2]).0, [false, false, true]);
    }
}

#[cfg(test)]
mod ground_way {
    use super::*;

    /// The counts of the first way, the first fanned-out way and the way with the ground side
    /// kept, told in the given order of those three (0, 1, 2), each done after its last and a
    /// way told to stop telling no more. Which were dropped: the first, the fanned-out one,
    /// the one with the ground side kept.
    fn told(counts: [&[usize]; 3], order: &[usize]) -> [bool; 3] {
        const WAY: [usize; 3] = [0, 1, GROUND];
        let race = Race::default();
        (2..GROUND).for_each(|w| race.told(w, None));
        let mut next = [0; 3];
        for &i in order {
            if next[i] > counts[i].len() {
                continue;
            }
            if race.stop[WAY[i]].load(Ordering::Relaxed) {
                next[i] = counts[i].len();
            }
            race.told(WAY[i], counts[i].get(next[i]).copied());
            next[i] += 1;
        }
        assert!(next.iter().zip(counts).all(|(n, c)| *n > c.len()), "every way has its turns to the end");
        WAY.map(|w| race.dropped()[w])
    }

    /// One after the other, turn about, and the last first.
    const ORDERS: [&[usize]; 3] = [&[0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2], &[0, 1, 2, 0, 1, 2, 0, 1, 2, 0, 1, 2], &[2, 2, 2, 2, 1, 1, 1, 1, 0, 0, 0, 0]];

    #[test]
    fn well_behind_the_first_way_it_is_given_up_whichever_is_quicker() {
        // kinetoscope_cart: the first way has its pours joined at the second round, and with
        // the ground side kept 11 connections are still open there.
        for order in ORDERS {
            assert_eq!(told([&[47, 0], &[], &[50, 11, 7]], order), [false, false, true], "{order:?}");
        }
        // Near the first way it goes on, and the first round says nothing.
        for order in ORDERS {
            assert_eq!(told([&[9, 4, 1], &[], &[42, 6, 2]], order), [false; 3], "{order:?}");
        }
    }

    #[test]
    fn its_counts_drop_no_other_way_and_the_fanned_out_ways_do_not_have_it_given_up() {
        // Well ahead of the first way: the first way goes on.
        for order in ORDERS {
            assert_eq!(told([&[30, 20, 18], &[], &[30, 2, 0]], order), [false; 3], "{order:?}");
        }
        // The fanned-out way is well ahead of both and drops the first; the way with the
        // ground side kept is no worse than the first way and stays.
        for order in ORDERS {
            assert_eq!(told([&[30, 20], &[10, 9, 8], &[30, 20, 19]], order), [true, false, false], "{order:?}");
        }
    }

    #[test]
    fn what_the_first_way_tells_after_it_is_dropped_is_not_judged_by() {
        // The first way is dropped at the second round (20 open to another's 9). Quick, it
        // had told a third count of 2 before it was; slow, it never told it. The way with the
        // ground side kept, 9 open at the third round, stays either way.
        for order in ORDERS {
            assert_eq!(told([&[30, 20, 2], &[10, 9, 8], &[30, 20, 9]], order), [true, false, false], "{order:?}");
        }
    }

    #[test]
    fn whole_it_waits_for_the_first_way_and_then_ends_every_other() {
        let race = Race::default();
        (1..GROUND).for_each(|w| race.told(w, None));
        for open in [40, 6, 0] {
            race.told(GROUND, Some(open));
        }
        race.told(GROUND, None);
        // Six open at the second round: the first way, not there yet, could have it given up.
        race.told(0, Some(38));
        assert_eq!(race.ground_settle(&mut race.state.lock().unwrap()), None);
        race.told(0, Some(4));
        assert_eq!(race.ground_settle(&mut race.state.lock().unwrap()), Some(true));
        assert!(race.stop[..GROUND].iter().all(|s| s.load(Ordering::Relaxed)), "the others are ended");
        // And the first way, come out whole after all, is not the board.
        race.told(0, None);
        assert!(!race.whole());

        // Given up at that round, it is not kept though it came out whole.
        let race = Race::default();
        (1..GROUND).for_each(|w| race.told(w, None));
        for open in [40, 6, 0] {
            race.told(GROUND, Some(open));
        }
        race.told(GROUND, None);
        race.told(0, Some(38));
        race.told(0, Some(1));
        assert_eq!(race.ground_settle(&mut race.state.lock().unwrap()), Some(false));
        assert!(!race.stop[0].load(Ordering::Relaxed));
    }

    #[test]
    fn the_first_way_whole_does_not_end_it_and_it_is_still_judged() {
        let race = Race::default();
        (1..GROUND).for_each(|w| race.told(w, None));
        for open in [40, 2, 0] {
            race.told(0, Some(open));
        }
        race.told(0, None);
        assert!(race.whole());
        assert!(!race.stop[GROUND].load(Ordering::Relaxed));
        race.told(GROUND, Some(41));
        race.told(GROUND, Some(5));
        assert!(!race.dropped()[GROUND]);
        race.told(GROUND, Some(4));
        assert!(race.dropped()[GROUND] && race.stop[GROUND].load(Ordering::Relaxed), "4 open where the first way has none");
    }
}

#[cfg(test)]
mod whole {
    use super::*;

    /// The three ways run to their ends, each telling its next count at its turn in `order`
    /// and that it is done after its last; a way told to stop tells no more. The first way
    /// comes out whole. Whether it was kept, and which ways were dropped.
    fn ran(counts: [&[usize]; 3], order: &[usize]) -> (bool, [bool; 3]) {
        let race = three();
        let mut next = [0; 3];
        let mut kept = None;
        for &w in order {
            if next[w] > counts[w].len() {
                continue;
            }
            if race.stop[w].load(Ordering::Relaxed) {
                next[w] = counts[w].len();
            }
            race.told(w, counts[w].get(next[w]).copied());
            next[w] += 1;
            // The first way, done, hears of every turn, as it does where it waits.
            if next[0] > counts[0].len() && kept.is_none() {
                kept = race.settle(&mut race.state.lock().unwrap());
            }
        }
        (kept.expect("every way has its turns to the end"), std::array::from_fn(|w| race.dropped()[w]))
    }

    /// The first way quickest, turn about, and the first way slowest.
    const ORDERS: [&[usize]; 3] = [&[0, 0, 0, 0, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2], &[0, 1, 2, 0, 1, 2, 0, 1, 2, 0, 1, 2, 0, 1, 2], &[1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 0, 0, 0, 0]];

    #[test]
    fn the_first_way_whole_but_well_behind_on_the_way_is_dropped_however_quick_it_was() {
        // At the second round it has 20 open to another's 9: dropped there, where the others
        // are as quick as it. Quicker than they, it is whole before they come to that round,
        // and is dropped all the same.
        let counts: [&[usize]; 3] = [&[30, 20, 0], &[10, 9, 8], &[25, 24, 23]];
        for order in ORDERS {
            assert_eq!(ran(counts, order), (false, [true, false, true]), "{order:?}");
        }
    }

    #[test]
    fn the_first_way_whole_and_never_well_behind_is_kept_however_slow_the_others() {
        let counts: [&[usize]; 3] = [&[30, 12, 0], &[10, 9, 8], &[11, 10, 9]];
        for order in ORDERS {
            let (kept, dropped) = ran(counts, order);
            assert!(kept && !dropped[0], "{order:?}");
        }
        // It waits for the round it could be dropped at, and for no more: the others have
        // told their second counts and not their third.
        let race = three();
        for open in counts[0] {
            race.told(0, Some(*open));
        }
        race.told(0, None);
        for (second, third) in counts[1].iter().zip(counts[2]).take(2) {
            assert_eq!(race.settle(&mut race.state.lock().unwrap()), None);
            race.told(1, Some(*second));
            race.told(2, Some(*third));
        }
        assert_eq!(race.settle(&mut race.state.lock().unwrap()), Some(true));
        assert!(race.stop[..GROUND].iter().all(|s| s.load(Ordering::Relaxed)), "the others are ended");
        assert!(!race.stop[GROUND].load(Ordering::Relaxed), "and not the way with the ground side kept");
        // And what they tell after that drops nothing.
        race.told(1, None);
        race.told(2, None);
        assert_eq!(race.dropped(), [false; WAYS.len()]);
    }

    #[test]
    fn the_first_way_whole_with_few_open_from_its_first_rounds_waits_for_nothing() {
        // No pours, so nothing told; and a few open at the first round.
        for counts in [&[][..], &[3, 0], &[40, 2, 0]] {
            let race = three();
            for open in counts {
                race.told(0, Some(*open));
            }
            race.told(0, None);
            assert_eq!(race.settle(&mut race.state.lock().unwrap()), Some(true), "{counts:?}");
        }
    }

    #[test]
    fn the_first_way_whole_that_never_had_few_open_waits_for_the_others_ends() {
        // Whole by what was done after the pours' rounds, with 6 open at the last of them:
        // another way that comes to 2 drops it, one that comes to 5 does not.
        for (last, kept) in [(2, false), (5, true)] {
            let counts: [&[usize]; 3] = [&[30, 20, 6], &[28, 22, 9, last], &[]];
            for order in ORDERS {
                assert_eq!(ran(counts, order).0, kept, "{last} {order:?}");
            }
        }
        // A way that panics is done with, and not waited for.
        let race = three();
        race.told(0, Some(30));
        race.told(0, None);
        race.told(2, None);
        assert_eq!(race.settle(&mut race.state.lock().unwrap()), None);
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| race.run(1, |_| panic!("a way's own fault")))).is_err());
        assert!(race.whole());
    }

    #[test]
    fn a_way_that_panics_is_left_out_and_the_others_kept() {
        let fault = || -> std::thread::Result<Option<u8>> { Err(Box::new("a way's own fault")) };
        let said = std::cell::RefCell::new(Vec::new());
        let crashed = |way: usize, why: &str| said.borrow_mut().push((way, why.to_string()));
        assert_eq!(outlived(vec![Ok(Some(1)), fault(), Ok(None)], &crashed), [Some(1), None, None]);
        assert_eq!(*said.borrow(), [(1, "a way's own fault".to_string())]);
        // The first way's fault does not cost the others' boards either.
        assert_eq!(outlived(vec![fault(), fault(), Ok(Some(3))], &crashed), [None, None, Some(3)]);
        // With no way left there is no board, and the panic is the run's.
        let all = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| outlived(vec![fault(), fault(), fault()], &crashed)));
        assert!(all.is_err());
    }
}

#[cfg(test)]
mod pieces {
    use super::*;

    /// easy2350's way with each fine-pitch pin's via at its tip, to its end: at no stage does
    /// a net lie in pieces that the plan does not know of. Its /GPIO26 used to, after the
    /// pours' first round: its connection ended in the far via of a stub
    /// that stepped down a layer, and moving the stub's near via for another net's sake took
    /// the stub up with nothing else; the connection was left ending on a via that joined
    /// nothing, and the plan, which said of none of the net's connections that it had no way,
    /// never laid it again. Slow (a minute or more): `cargo test --release -p wire -- --ignored`.
    #[test]
    #[ignore]
    fn no_net_is_left_in_pieces_the_plan_does_not_know_of() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/easy2350/hw/easy2350/a/easy2350.kicad_pcb");
        let (mut board, _) = Board::load(&path).unwrap();
        plan::strip(&mut board);
        let poured: Vec<u32> = board.zone_areas.iter().filter(|z| !z.kept && z.net != 0).map(|z| z.net).collect();
        let stop = AtomicBool::new(false);
        let found: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        let watch = |step: &Step| {
            for (net, pieces) in plan::apart(step.plan).into_iter().filter(|(net, _)| !poured.contains(net)) {
                found.lock().unwrap().push(format!("{} in {} pieces after {} at {:.0} s", board.net_name(net), pieces.len(), step.what, step.seconds));
                stop.store(true, Ordering::Relaxed);
            }
        };
        route_with(&board, Some(plan::Fan::Tight), false, &stop, &|_| (), &watch);
        let found = found.into_inner().unwrap();
        assert!(found.is_empty(), "{found:?}");
    }
}

#[cfg(test)]
mod rounds {
    use super::*;

    /// A ground pad on the front and one on the back, each joined by spokes to ground poured
    /// on its own layer over the given span of x: nothing joins the two pours.
    fn two_pours(front: (f64, f64), back: (f64, f64)) -> Board {
        let zone = |layer: &str, (x0, x1): (f64, f64)| {
            format!(
                "(zone (net 1) (net_name \"GND\") (layer \"{layer}\") (hatch edge 0.5) (connect_pads (clearance 0.2)) (min_thickness 0.25)
                   (fill yes (thermal_gap 0.5) (thermal_bridge_width 0.5))
                   (polygon (pts (xy {x0} 1) (xy {x1} 1) (xy {x1} 19) (xy {x0} 19))))"
            )
        };
        let text = format!(
            "(kicad_pcb (version 20240108) (generator \"pcbnew\") (general (thickness 1.6))
             (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user))
             (net 0 \"\") (net 1 \"GND\")
             (gr_rect (start 0 0) (end 20 20) (layer \"Edge.Cuts\") (width 0.1))
             (footprint \"P\" (layer \"F.Cu\") (at 4 10) (property \"Reference\" \"R1\") (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net 1 \"GND\")))
             (footprint \"P\" (layer \"B.Cu\") (at 16 10) (property \"Reference\" \"R2\") (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"B.Cu\") (net 1 \"GND\")))
             {} {})",
            zone("F.Cu", front),
            zone("B.Cu", back)
        );
        let rules = r#"{"board":{"design_settings":{"rules":{"min_clearance":0.2,"min_copper_edge_clearance":0.3}}}}"#;
        let (pcb, copper) = kicad::parse_board(&text).unwrap();
        Board::new(&pcb, &copper, kicad::Rules::parse(rules).unwrap())
    }

    #[test]
    fn pours_left_apart_are_joined_by_a_via_where_one_lies_over_the_other() {
        let board = two_pours((1.0, 19.0), (1.0, 19.0));
        let plan = plan::start(&board);
        assert_eq!(open(&board, &plan, &Drawing::default()), 1, "the front's pour and the back's");
        let drawing = stitched(&board, &plan, Drawing::default(), &[1]);
        assert_eq!(drawing.stitches.len(), 1, "{:?}", drawing.stitches);
        assert_eq!(open(&board, &plan, &drawing), 0);
        // Between the two pads, where the connection is.
        let at = drawing.stitches[0].at;
        assert!(at[0] > 4.0 && at[0] < 16.0 && (at[1] - 10.0).abs() < 3.0, "{at:?}");
        // Pours that lie over each other nowhere have no place for one.
        let board = two_pours((1.0, 9.0), (11.0, 19.0));
        let plan = plan::start(&board);
        let drawing = stitched(&board, &plan, Drawing::default(), &[1]);
        assert!(drawing.stitches.is_empty());
        assert_eq!(open(&board, &plan, &drawing), 1);
    }

    #[test]
    fn the_pours_rounds_go_on_while_a_connection_has_a_way_not_tried() {
        // Fewer found than the round before: on.
        assert!(!last_round(3, 2, &[]));
        // No fewer, and nothing laid again: the last.
        assert!(last_round(2, 2, &[]));
        // One open again after its first laying, and after its second: each time it is laid
        // another way, so the round is not the last though it found no fewer.
        assert!(!last_round(1, 0, &[1]));
        assert!(!last_round(1, 0, &[2]));
        // Open again after it was taken all the way to the pad: nothing more to try.
        assert!(last_round(1, 0, &[3]));
        // One with a way to try keeps the round going for the others.
        assert!(!last_round(2, 0, &[3, 1]));
    }
}
