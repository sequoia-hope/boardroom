//! A wire drawn in rings and spokes: on a round board whose parts are turned to face its
//! middle, "straight on" is round the middle at one distance from it, and "across" is along a
//! spoke. A person routes such a board in arcs about its middle, each joined to its pad by a
//! short piece along a spoke or at 45 degrees to one, and so does this.
//!
//! The course is unrolled about the middle: a place `rho` out at the angle `theta` goes to
//! `(r0 * theta, -rho)`, so a ring is a line across and a spoke a line up. There the wire is
//! searched for as any other is ([`chain`]), in the same eight directions, and the path found
//! is rolled back: a piece across is an arc about the middle, a piece up is a piece of a
//! spoke, and a piece at 45 degrees is the straight line between its ends. `r0` is the least
//! distance from the middle of anything the course holds, so nothing unrolled is further from
//! anything else than it is on the board, and a wire that keeps its distance there keeps it
//! here. What that leaves out (the sides of things are straight on the board and not quite
//! straight unrolled) the checker finds, as for every wire, and a wire it faults is drawn the
//! plain way instead.
//!
//! An arc is held as chords, [`SAG`] inside it at most, which is how the board model holds an
//! arc track; the chords are written to the board file as one arc ([`pieces`]).

use crate::chain::{Corner, Course, Front, Gap, Path, Stage, Wall};
use crate::convex::{add, cross, dot, left, len, scale, sub, P};
use board::Board;

/// How far a chord of an arc lies inside it at most, mm: the board model's own for an arc
/// track.
const SAG: f64 = 0.2e-3;
/// How near a ring or a spoke a pad's side must lie for the pad to be one turned to face the
/// middle, radians.
const FACING: f64 = 0.06;
/// The outline is round where every point of it is this near one circle, as a share of the
/// circle's radius.
const ROUND: f64 = 0.01;
/// No course is unrolled that comes nearer the middle than this, mm, or goes further round it
/// than [`SPAN`], radians.
const NEAR: f64 = 2.0;
const SPAN: f64 = 4.5;
/// How far apart two ends may be in their distance from the middle and be joined by one ring,
/// mm.
const SNAP: f64 = 0.01;
/// A side of an obstacle is unrolled in pieces short enough that none strays more than this
/// from the straight line between its unrolled ends, mm.
const STRAY: f64 = 2e-3;

/// The middle of a round board, mm: of one whose outline is a circle. None for any other.
pub fn middle(board: &Board) -> Option<P> {
    let outer: Vec<P> = board.outline.first()?.iter().map(|p| [p.x as f64 / 1e6, p.y as f64 / 1e6]).collect();
    if outer.len() < 8 {
        return None;
    }
    // The circle through three corners well apart: the corners of a circle drawn as one lie
    // on it, and the middle of the box round them need not be its middle.
    let n = outer.len();
    let c = circle(outer[0], outer[n / 3], outer[2 * n / 3])?;
    let r = len(sub(outer[0], c));
    // Every corner on the circle, and every side's middle: a square's corners are on one too.
    let on = |p: P| (len(sub(p, c)) - r).abs() <= ROUND * r;
    let round = (0..outer.len()).all(|i| on(outer[i]) && on(scale(add(outer[i], outer[(i + 1) % outer.len()]), 0.5)));
    (r > 0.0 && round).then_some(c)
}

/// How a pad lies to the board's axes and to the rings round its middle.
#[derive(Clone, Copy, PartialEq)]
enum Lies {
    /// Square to the rings and spokes where it stands, and not to the board's axes.
    Facing,
    /// Square to the board's axes (or at 45 degrees to them), and not to the rings.
    Square,
    /// Either, or neither: it says nothing.
    Any,
}

fn lies(at: P, side: Option<P>, c: P) -> Lies {
    let Some(d) = side else { return Lies::Any };
    let quarter = std::f64::consts::FRAC_PI_2;
    let off = |a: f64, step: f64| (a - (a / step).round() * step).abs();
    let own = sub(at, c);
    let square = off(d[1].atan2(d[0]), quarter / 2.0) < 1e-6;
    let facing = len(own) > 0.0 && off(cross(own, d).atan2(dot(own, d)), quarter) < FACING;
    match (facing, square) {
        (true, false) => Lies::Facing,
        (false, true) => Lies::Square,
        _ => Lies::Any,
    }
}

/// Whether the wire of `course` is one to draw in rings and spokes about `c`: an end of it is
/// a pad turned to face the middle, and neither end is a pad square to the board's axes.
pub fn turned(course: &Course, c: P) -> bool {
    let ends = [lies(course.a, course.sides[0].map(|s| s.0), c), lies(course.b, course.sides[1].map(|s| s.0), c)];
    ends.contains(&Lies::Facing) && !ends.contains(&Lies::Square)
}

/// A course unrolled about a middle, and the way back.
pub struct Unrolled {
    pub course: Course,
    c: P,
    r0: f64,
    /// The angle unrolled to nought.
    mid: f64,
}

fn wrap(a: f64) -> f64 {
    let t = a.rem_euclid(std::f64::consts::TAU);
    if t > std::f64::consts::PI { t - std::f64::consts::TAU } else { t }
}

impl Unrolled {
    fn to(&self, p: P) -> P {
        let d = sub(p, self.c);
        [self.r0 * wrap(d[1].atan2(d[0]) - self.mid), -len(d)]
    }

    fn back(&self, q: P) -> P {
        let (t, rho) = (q[0] / self.r0 + self.mid, -q[1]);
        add(self.c, [rho * t.cos(), rho * t.sin()])
    }

    /// A direction at `at`, unrolled: a unit.
    fn turn(&self, at: P, d: P) -> P {
        let own = sub(at, self.c);
        let rho = len(own).max(1e-9);
        let out = scale(own, 1.0 / rho);
        let v = [dot(d, left(out)) * self.r0 / rho, -dot(d, out)];
        scale(v, 1.0 / len(v).max(1e-12))
    }

    /// A straight piece from `a` to `b`, unrolled, as the pieces it is taken in: none where
    /// it lies across the place the unrolling is cut at.
    fn side(&self, a: P, b: P) -> Vec<(P, P)> {
        let (ua, ub) = (self.to(a), self.to(b));
        if (ua[0] - ub[0]).abs() > self.r0 * std::f64::consts::FRAC_PI_2 {
            return Vec::new();
        }
        let rho = (-ua[1]).min(-ub[1]).max(1e-6);
        let n = (len(sub(b, a)) / (8.0 * rho * STRAY).sqrt()).ceil().max(1.0) as usize;
        let at = |k: usize| self.to(add(a, scale(sub(b, a), k as f64 / n as f64)));
        (0..n).map(|k| (at(k), at(k + 1))).collect()
    }

    /// The path found for the unrolled course, on the board: each piece across as the chords
    /// of its arc, every other piece as the straight line between its ends.
    pub fn roll(&self, path: &Path) -> Vec<P> {
        let mut pts = vec![self.back(path.pts[0])];
        for w in path.pts.windows(2) {
            let (p, q) = (w[0], w[1]);
            let rho = -p[1];
            if (p[1] - q[1]).abs() < 1e-9 && rho > SAG {
                let sweep = (q[0] - p[0]) / self.r0;
                let per = 2.0 * (1.0 - SAG / rho).acos();
                let n = (sweep.abs() / per.max(1e-6)).ceil().max(1.0) as usize;
                pts.extend((1..n).map(|k| self.back([p[0] + (q[0] - p[0]) * k as f64 / n as f64, p[1]])));
            }
            pts.push(self.back(q));
        }
        pts
    }
}

/// `course` unrolled about `c`: none where it comes too near the middle or goes too far round
/// it to be.
pub fn unroll(course: &Course, c: P) -> Option<Unrolled> {
    // The angles the course passes through, each told from the one before so that they run
    // on round the middle and do not jump.
    let along: Vec<P> = std::iter::once(course.a).chain(course.gaps.iter().map(|g| g.mid)).chain([course.b]).collect();
    let angle = |p: P| (p[1] - c[1]).atan2(p[0] - c[0]);
    let mut at = angle(course.a);
    let (mut lo, mut hi) = (at, at);
    for p in &along[1..] {
        at += wrap(angle(*p) - at);
        lo = lo.min(at);
        hi = hi.max(at);
    }
    let held = along.iter().copied().chain(course.gaps.iter().flat_map(|g| g.ends));
    let r0 = held.map(|p| len(sub(p, c))).fold(f64::MAX, f64::min);
    if hi - lo > SPAN || r0 < NEAR {
        return None;
    }
    let mut u = Unrolled { course: Course::default(), c, r0: r0 * 0.999, mid: (lo + hi) / 2.0 };
    let corner = |u: &Unrolled, k: &Corner| Corner { at: u.to(k.at), r: k.r, left: k.left };
    let walls = |u: &Unrolled, walls: &[Wall]| -> Vec<Wall> { walls.iter().flat_map(|w| u.side(w.a, w.b).into_iter().map(|(a, b)| Wall { a, b, r: w.r })).collect() };
    let mut gaps = Vec::with_capacity(course.gaps.len());
    for g in &course.gaps {
        let ends = g.ends.map(|p| u.to(p));
        if (ends[0][0] - ends[1][0]).abs() > u.r0 * std::f64::consts::FRAC_PI_2 {
            return None;
        }
        let mut forward = left(sub(ends[1], ends[0]));
        if dot(forward, u.turn(scale(add(g.ends[0], g.ends[1]), 0.5), g.forward)) < 0.0 {
            forward = [-forward[0], -forward[1]];
        }
        gaps.push(Gap { ends, lo: g.lo, hi: g.hi, forward, mid: u.to(g.mid) });
    }
    let stages: Vec<Stage> = course.stages.iter().map(|s| Stage { corners: s.corners.iter().map(|k| corner(&u, k)).collect(), walls: walls(&u, &s.walls) }).collect();
    let fronts: Vec<Front> = course.fronts.iter().map(|f| Front { at: u.to(f.at), r: f.r, along: u.turn(f.at, f.along) }).collect();
    // A neighbour's piece is one line, as it is on the board: only its direction is asked of it.
    let quarter = u.r0 * std::f64::consts::FRAC_PI_2;
    let beside: Vec<(P, P, f64, bool)> = course.beside.iter().map(|&(a, b, r, side)| (u.to(a), u.to(b), r, side)).filter(|x| (x.0[0] - x.1[0]).abs() < quarter).collect();
    // The directions a long pad is left in: along its length, where that is along a ring or a
    // spoke.
    let eighth = std::f64::consts::FRAC_PI_4;
    let ways = |at: P, side: Option<(P, bool)>| -> Vec<usize> {
        let Some((d, true)) = side else { return Vec::new() };
        let d = u.turn(at, d);
        let turn = d[1].atan2(d[0]) / eighth;
        if (turn - turn.round()).abs() * eighth > FACING || turn.round().rem_euclid(2.0) != 0.0 {
            return Vec::new();
        }
        let k = turn.round().rem_euclid(8.0) as usize;
        vec![k, (k + 4) % 8]
    };
    // Two ends as good as one distance out are joined by one ring: the far end is taken on
    // the near end's ring, a hair off its pad's middle, where a step that small could only be
    // made by a detour. (Parts set round a middle by hand or by a script are out by microns.)
    let (a, mut b) = (u.to(course.a), u.to(course.b));
    if (a[1] - b[1]).abs() < SNAP {
        b[1] = a[1];
    }
    let unrolled_walls = walls(&u, &course.walls);
    // Where a bend may be: as far out and as far in as the box the wire was given on the
    // board reaches, and as far round as the course goes and a little more.
    let (mut box_lo, mut box_hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in course.within.iter().flatten() {
        for i in 0..2 {
            box_lo[i] = box_lo[i].min(p[i]);
            box_hi[i] = box_hi[i].max(p[i]);
        }
    }
    let nearest = [c[0].clamp(box_lo[0], box_hi[0]), c[1].clamp(box_lo[1], box_hi[1])];
    let far = [box_lo, box_hi, [box_lo[0], box_hi[1]], [box_hi[0], box_lo[1]]].iter().map(|&p| len(sub(p, c))).fold(0.0, f64::max);
    let reach = u.r0 * ((hi - lo) / 2.0 + 0.2);
    let (blo, bhi) = if course.within.is_empty() { ([-reach, -f64::MAX], [reach, 0.0]) } else { ([-reach, -far], [reach, -len(sub(nearest, c))]) };
    u.course = Course {
        a,
        b,
        gaps,
        stages,
        corners: course.corners.iter().map(|k| corner(&u, k)).collect(),
        holds: course.holds.iter().map(|k| corner(&u, k)).collect(),
        fronts,
        beside,
        walls: unrolled_walls,
        within: vec![[blo, [bhi[0], blo[1]], bhi], [blo, bhi, [blo[0], bhi[1]]]],
        out: ways(course.a, course.sides[0]),
        into: ways(course.b, course.sides[1]),
        stub: course.stub,
        least: course.least,
        frame: 0.0,
        along: Vec::new(),
        turned: Vec::new(),
        sides: [None, None],
    };
    Some(u)
}

/// A piece of a wire as it is written to a board file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Piece {
    Line(P, P),
    /// From the first through the second to the third.
    Arc(P, P, P),
}

/// The least pieces that are one arc, and the most each may turn from the one before, radians:
/// a corner cut at 45 degrees is three pieces on one circle too, and is no arc.
const CHORDS: usize = 4;
const TURN: f64 = 0.09;

/// A wire through `pts` as the pieces it is written in: a run of chords of one circle
/// ([`Unrolled::roll`] makes them) as one arc, every other piece as it is.
pub fn pieces(pts: &[P]) -> Vec<Piece> {
    let mut out = Vec::new();
    let turn = |i: usize| {
        let (d, e) = (sub(pts[i], pts[i - 1]), sub(pts[i + 1], pts[i]));
        cross(d, e).atan2(dot(d, e))
    };
    let mut i = 0;
    while i + 1 < pts.len() {
        // As far as the chords go on round one circle, each as long as the first and turned
        // from the one before as the second is from the first.
        let mut j = i + 1;
        if i + 2 < pts.len() {
            let (first, chord) = (turn(i + 1), len(sub(pts[i + 1], pts[i])));
            let same = |k: usize| (turn(k) - first).abs() < 1e-6 && (len(sub(pts[k + 1], pts[k])) - chord).abs() < 1e-6 * chord.max(1.0);
            if first.abs() > 1e-9 && first.abs() < TURN {
                j = i + 2;
                while j + 1 < pts.len() && same(j) {
                    j += 1;
                }
            }
        }
        if j - i >= CHORDS
            && let Some(c) = circle(pts[i], pts[(i + j) / 2], pts[j])
        {
            // The middle of the arc, on the circle itself: halfway round from its start.
            let (r, a0) = (len(sub(pts[i], c)), (pts[i][1] - c[1]).atan2(pts[i][0] - c[0]));
            let sweep = (i + 1..=j).map(|k| turn_about(c, pts[k - 1], pts[k])).sum::<f64>();
            let mid = add(c, [r * (a0 + sweep / 2.0).cos(), r * (a0 + sweep / 2.0).sin()]);
            out.push(Piece::Arc(pts[i], mid, pts[j]));
            i = j;
        } else {
            out.push(Piece::Line(pts[i], pts[i + 1]));
            i += 1;
        }
    }
    out
}

/// The angle from `p` to `q` as seen from `c`.
fn turn_about(c: P, p: P, q: P) -> f64 {
    let (d, e) = (sub(p, c), sub(q, c));
    cross(d, e).atan2(dot(d, e))
}

/// The middle of the circle through three points: none where they lie on a line.
fn circle(a: P, b: P, c: P) -> Option<P> {
    let d = 2.0 * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]));
    if d.abs() < 1e-12 {
        return None;
    }
    let s = |p: P| dot(p, p);
    Some([(s(a) * (b[1] - c[1]) + s(b) * (c[1] - a[1]) + s(c) * (a[1] - b[1])) / d, (s(a) * (c[0] - b[0]) + s(b) * (a[0] - c[0]) + s(c) * (b[0] - a[0])) / d])
}
