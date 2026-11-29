//! Copper of ours that ends on nothing. Where one wire of a connection through a via is drawn
//! and the other is not, the via is left joining copper on one layer (KiCad's `via_dangling`)
//! and the wire to it leads nowhere. [`loose`] takes such vias out, and of a wire with an end
//! that touches nothing of its net the stretch from that end back to where other copper of
//! the net last joins it (all of it, where none does but at its other end), again and again
//! until nothing more goes: what is taken joins nothing, so nothing that was joined comes
//! apart. Other wires do join a wire along its length: a pad's short way to its via, once the
//! wires that left from the via have been cut back to where they meet that way
//! ([`crate::spare`]) and the via has gone for joining one layer only. A wire's end piece that
//! KiCad would call dangling though both its ends touch copper, all it touches being counted
//! for one end, goes too where another track holds all of that ([`idle`]).
//!
//! Joined is as KiCad has it ([`board::joined`]): a via joins a layer where copper of its net
//! there joins it, or its middle lies in its net's pour there; a wire's end touches its net's
//! copper where its end piece joins copper of the net that comes within the piece's width of
//! the end (two wide tracks join where they overlap, though neither's end lies in the other:
//! KiwiSDR's 1 mm tracks), or the end itself lies in its net's pour: a wire with one end in
//! the pour and the other on nothing still ends on nothing.

use std::collections::HashMap;

use board::{Board, ItemId, Kind, Point, Pours, Shape};
use plan::space::P;
use plan::Plan;

use crate::{onto, Drawing};

/// `plan`'s vias and `drawing`'s wires without those that join nothing (see the module): the
/// plan comes back with fewer vias and is for writing the board, not for planning again.
pub fn loose(board: &Board, plan: &Plan, drawing: &Drawing) -> (Plan, Drawing) {
    let (plan, drawing, _) = loose_counting(board, plan, drawing);
    (plan, drawing)
}

/// [`loose`], and how many connections are open with what it leaves on the board and the pours
/// filled round it ([`crate::open`] of it): the pours it has just filled to find that nothing
/// more is loose are the ones that count asks for, and filling them is most of its cost.
pub(crate) fn loose_counting(board: &Board, plan: &Plan, drawing: &Drawing) -> (Plan, Drawing, usize) {
    let mut plan = plan.clone();
    let mut drawing = drawing.clone();
    loop {
        let (routed, new) = onto(board, &plan, &drawing);
        let pours = Pours::of(&routed);
        // `onto` puts in each wire's pieces in order, then the vias, then the ties and stitches.
        let pieces: usize = drawing.wires.iter().map(|w| w.pts.len().saturating_sub(1)).sum();
        let (wire_ids, rest) = new.split_at(pieces.min(new.len()));
        let via_ids = &rest[..plan.vias.len().min(rest.len())];

        let lone: Vec<bool> = via_ids.iter().map(|&id| layers_joined(&routed, &pours, id) < 2).collect();
        let mut first = 0;
        // What is left of each wire: none where all of it goes.
        let mut left: Vec<Option<Vec<P>>> = drawing
            .wires
            .iter()
            .map(|w| {
                let n = w.pts.len().saturating_sub(1);
                let ids = &wire_ids[first..first + n];
                first += n;
                let (Some(&a), Some(&b)) = (ids.first(), ids.last()) else { return None };
                let at = |p: P| Point::new((p[0] * 1e6).round() as i64, (p[1] * 1e6).round() as i64);
                if !end_touches(&routed, &pours, ids, b, at(w.pts[w.pts.len() - 1]), w.layer) {
                    cut_back(&routed, &pours, ids, &w.pts, w.layer)
                } else if !end_touches(&routed, &pours, ids, a, at(w.pts[0]), w.layer) {
                    let (back, ids): (Vec<P>, Vec<ItemId>) = (w.pts.iter().rev().copied().collect(), ids.iter().rev().copied().collect());
                    cut_back(&routed, &pours, &ids, &back, w.layer).map(|pts| pts.into_iter().rev().collect())
                } else if ids.iter().map(|&id| things_joined(&routed, &pours, id, w.layer, ids)).sum::<usize>() < 2 {
                    // Both its ends in one thing, and nothing else on it.
                    None
                } else {
                    Some(w.pts.clone())
                }
            })
            .collect();
        // Of the wires left whole, an end piece that leads nowhere new ([`idle`]): the wire
        // that holds what it held stays as it is this time round, and no wire that changes
        // this time round holds one, so that of two wires each of which the other holds only
        // one goes.
        let mut wire_of: HashMap<ItemId, usize> = HashMap::new();
        let mut firsts = Vec::with_capacity(drawing.wires.len());
        let mut first = 0;
        for (k, w) in drawing.wires.iter().enumerate() {
            let n = w.pts.len().saturating_sub(1);
            firsts.push(first);
            wire_of.extend(wire_ids[first..first + n].iter().map(|&id| (id, k)));
            first += n;
        }
        let mut holds = vec![false; drawing.wires.len()];
        for (k, w) in drawing.wires.iter().enumerate() {
            let n = w.pts.len().saturating_sub(1);
            if n == 0 || holds[k] || left[k].as_ref() != Some(&w.pts) {
                continue;
            }
            let ids = &wire_ids[firsts[k]..firsts[k] + n];
            let free = |o: ItemId| wire_of.get(&o).is_none_or(|&j| left[j].as_ref() == Some(&drawing.wires[j].pts));
            let found = [(ids[n - 1], 0..n), (ids[0], 1..n + 1)].into_iter().find_map(|(piece, keep)| idle(&routed, &pours, piece, w.layer, &free).map(|from| (from, keep)));
            if let Some((from, keep)) = found {
                left[k] = (n > 1).then(|| w.pts[keep].to_vec());
                if let Some(&j) = wire_of.get(&from) {
                    holds[j] = true;
                }
            }
        }
        if !lone.contains(&true) && left.iter().zip(&drawing.wires).all(|(l, w)| l.as_ref() == Some(&w.pts)) {
            let open = board::connectivity_poured(&routed, &pours).airlines.len();
            return (plan, drawing, open);
        }
        let mut k = 0;
        plan.vias.retain(|_| {
            k += 1;
            !lone[k - 1]
        });
        let mut left = left.into_iter();
        drawing.wires.retain_mut(|w| match left.next().flatten() {
            Some(pts) => {
                w.pts = pts;
                true
            }
            None => false,
        });
    }
}

/// A wire's end that touches nothing of its net: the net, the layer and the end.
pub type LooseEnd = (u32, usize, P);
/// A via that joins fewer than two layers: its net and where it stands.
pub type LoneVia = (u32, P);

/// The wires of `drawing` with an end that touches nothing of its net, each as its net, its
/// layer and that end, and the vias of `plan` that join fewer than two layers: what [`loose`]
/// is there to take out, for a look at what a step leaves.
pub fn ends(board: &Board, plan: &Plan, drawing: &Drawing) -> (Vec<LooseEnd>, Vec<LoneVia>) {
    let (routed, new) = onto(board, plan, drawing);
    let pours = Pours::of(&routed);
    let pieces: usize = drawing.wires.iter().map(|w| w.pts.len().saturating_sub(1)).sum();
    let (wire_ids, rest) = new.split_at(pieces.min(new.len()));
    let via_ids = &rest[..plan.vias.len().min(rest.len())];
    let at = |p: P| Point::new((p[0] * 1e6).round() as i64, (p[1] * 1e6).round() as i64);
    let mut out = Vec::new();
    let mut first = 0;
    for w in &drawing.wires {
        let n = w.pts.len().saturating_sub(1);
        let ids = &wire_ids[first..first + n];
        first += n;
        let (Some(&a), Some(&b)) = (ids.first(), ids.last()) else { continue };
        for (piece, p) in [(a, w.pts[0]), (b, w.pts[w.pts.len() - 1])] {
            if !end_touches(&routed, &pours, ids, piece, at(p), w.layer) {
                out.push((w.net, w.layer, p));
            }
        }
    }
    let lone = via_ids.iter().zip(&plan.vias).filter(|&(&id, _)| layers_joined(&routed, &pours, id) < 2).map(|(_, v)| (v.net, v.at)).collect();
    (out, lone)
}

/// What [`trim`] made of a board.
pub struct Trimmed {
    /// The board with what was loose taken off.
    pub board: Board,
    /// The tracks and vias of the board given that are gone, or are there shorter: as that
    /// board numbers them.
    pub gone: Vec<ItemId>,
    /// What is left of the tracks that were cut back: as `board` numbers them.
    pub cut: Vec<ItemId>,
}

/// `board` without the copper on it already that ends on nothing: of the unlocked tracks and
/// vias `may` picks, a via that joins fewer than two layers goes, and a track with an end
/// that touches nothing of its net is cut back to where other copper of the net last joins it
/// (it goes whole where none does but at its other end), and a track joined to one thing
/// alone goes, or one KiCad counts all the copper on it for one end of ([`idle`]),
/// again and again until nothing more goes. It is [`loose`] for copper that is
/// no wire of ours: what the old router leaves of a track it laid another way, and what is
/// left as laid when its copper is drawn again.
pub fn trim(board: &Board, may: &dyn Fn(&board::Item) -> bool) -> Trimmed {
    let firsts = board.items().map(|(id, _)| id).max().map_or(0, |id| id + 1);
    let mut out = board.clone();
    let (mut gone, mut cut): (Vec<ItemId>, Vec<ItemId>) = (Vec::new(), Vec::new());
    let mm = |p: Point| [p.x as f64 / 1e6, p.y as f64 / 1e6];
    let nm = |p: P| Point::new((p[0] * 1e6).round() as i64, (p[1] * 1e6).round() as i64);
    loop {
        // The pours as they fill round the copper there is now: filled again once a round
        // with them has taken all it can.
        let pours = Pours::of(&out);
        let mut any = false;
        loop {
            let ids: Vec<ItemId> = out.items().filter(|(_, i)| matches!(i.kind, Kind::Track | Kind::Via) && !i.locked && i.net != 0 && may(i)).map(|(id, _)| id).collect();
            let mut changed = false;
            for id in ids {
                let Some(item) = out.item(id).cloned() else { continue };
                let left = match (&item.kind, &item.shape) {
                    (Kind::Via, _) if layers_joined(&out, &pours, id) < 2 => None,
                    (Kind::Track, Shape::Capsule { a, b, .. }) => {
                        let layer = item.layers.trailing_zeros() as usize;
                        let kept = if !end_touches(&out, &pours, &[id], id, *b, layer) {
                            cut_back(&out, &pours, &[id], &[mm(*a), mm(*b)], layer)
                        } else if !end_touches(&out, &pours, &[id], id, *a, layer) {
                            cut_back(&out, &pours, &[id], &[mm(*b), mm(*a)], layer)
                        } else if things_joined(&out, &pours, id, layer, &[id]) < 2 || idle(&out, &pours, id, layer, &|_| true).is_some() {
                            // Both its ends in one thing and nothing else on it, or all on it
                            // counted for one end and held by one track besides.
                            None
                        } else {
                            continue;
                        };
                        match kept {
                            // Joined at its far end after all, by copper that only grazes it.
                            Some(pts) if [nm(pts[0]), nm(pts[1])] == [*a, *b] || [nm(pts[0]), nm(pts[1])] == [*b, *a] => continue,
                            kept => kept,
                        }
                    }
                    _ => continue,
                };
                out.remove(id);
                match cut.iter().position(|&c| c == id) {
                    Some(k) => drop(cut.remove(k)),
                    None if id < firsts => gone.push(id),
                    None => (),
                }
                if let (Some(pts), Shape::Capsule { r, .. }) = (left, &item.shape) {
                    cut.push(out.insert(board::Item { shape: Shape::Capsule { a: nm(pts[0]), b: nm(pts[1]), r: *r }, span: None, ..item.clone() }));
                }
                changed = true;
            }
            if !changed {
                break;
            }
            any = true;
        }
        if !any {
            return Trimmed { board: out, gone, cut };
        }
    }
}

/// A wire through `pts`, its pieces `ids`, whose last end touches nothing: the wire from its
/// first end to where other copper of its net last joins it, or none where nothing joins it
/// but at its first end. Two things join at an anchor of one that lies in the other's copper
/// ([`board::joined`]), so the place is the other's anchor on the piece it joins, or the end
/// of that piece that lies in the other's copper. Copper the wire's first end lies in is what
/// it starts from, not something met along it: a wire whose first corner is still inside the
/// via it leaves would else keep that stump, and the stump the via. Nor is copper joined to
/// that copper: a stub that branches from the middle of one piece of a wire and grazes the
/// next would else keep the hair's breadth up to the graze.
fn cut_back(routed: &Board, pours: &Pours, ids: &[ItemId], pts: &[P], layer: usize) -> Option<Vec<P>> {
    let nm = |p: P| [p[0] * 1e6, p[1] * 1e6];
    let start = Point::new(nm(pts[0])[0].round() as i64, nm(pts[0])[1].round() as i64);
    let start = Shape::Capsule { a: start, b: start, r: 0 };
    // What the wire starts from: the copper of its net its first end lies in.
    let roots: Vec<ItemId> = routed
        .near(layer, start.bbox())
        .into_iter()
        .filter(|o| !ids.contains(o) && routed.item(*o).is_some_and(|it| routed.item(ids[0]).is_some_and(|w| it.net == w.net) && it.on(layer) && it.is_copper() && !matches!(it.kind, Kind::Pour { .. }) && it.shape.gap(&start) == 0.0))
        .collect();
    for k in (0..ids.len()).rev() {
        let piece = routed.item(ids[k])?;
        let Shape::Capsule { r, .. } = piece.shape else { return None };
        let (a, b) = (nm(pts[k]), nm(pts[k + 1]));
        let (d, len2) = ([b[0] - a[0], b[1] - a[1]], (b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2));
        // How far along the piece, as a share of it, the join farthest along it is.
        let mut far: Option<f64> = None;
        for o in routed.near(layer, piece.shape.bbox()) {
            let Some(it) = routed.item(o) else { continue };
            if ids.contains(&o) || it.net != piece.net || !it.on(layer) || !it.is_copper() || matches!(it.kind, Kind::Pour { .. }) || it.shape.gap(&start) == 0.0 || !board::joined(routed, ids[k], o) {
                continue;
            }
            // Copper joined to what the wire starts from is joined to it without the wire:
            // the next piece of the wire it branches from, grazed a little way along, or a
            // wire that leaves the same pad beside it. It holds nothing of this wire.
            if roots.iter().any(|&root| board::joined(routed, o, root)) {
                continue;
            }
            // The other's anchors, each with how far round it the anchor reaches: a track's
            // round end joins what it overlaps, as a via's disc does ([`board::joined`]), so
            // a track that only grazes this piece with its end joins it there.
            let anchors: Vec<(Point, i64)> = match (&it.kind, &it.shape) {
                (Kind::Track, Shape::Capsule { a, b, r }) => {
                    let reach = (*r - (board::MIN_OVERLAP as i64 + 1000)).max(0);
                    vec![(*a, reach), (*b, reach)]
                }
                (_, Shape::Capsule { a, b, r }) if a == b => vec![(*a, *r)],
                (_, shape) => {
                    let bbox = shape.bbox();
                    vec![(Point::new((bbox.min.x + bbox.max.x) / 2, (bbox.min.y + bbox.max.y) / 2), 0)]
                }
            };
            let mut here: Option<f64> = None;
            for (q, reach) in anchors {
                let q = [q.x as f64, q.y as f64];
                let t = if len2 > 0.0 { (((q[0] - a[0]) * d[0] + (q[1] - a[1]) * d[1]) / len2).clamp(0.0, 1.0) } else { 0.0 };
                let foot = [a[0] + t * d[0], a[1] + t * d[1]];
                if (q[0] - foot[0]).hypot(q[1] - foot[1]) <= (r + reach) as f64 + 1000.0 {
                    here = Some(here.map_or(t, |h: f64| h.max(t)));
                }
            }
            // Joined by an anchor of the piece's own: the end of it whose round end overlaps
            // the other, its middle inside the other or not.
            let within = |p: [f64; 2]| {
                let p = Point::new(p[0].round() as i64, p[1].round() as i64);
                let gap = it.shape.gap(&Shape::Capsule { a: p, b: p, r: 0 });
                gap == 0.0 || gap < r as f64 - board::MIN_OVERLAP
            };
            let t = here.unwrap_or(if !within(b) && within(a) { 0.0 } else { 1.0 });
            far = Some(far.map_or(t, |f| f.max(t)));
        }
        // A corner of the wire in its net's pour is joined to the pour there, as each piece
        // of track is by its ends.
        if k > 0 && pours.under(piece.net, layer, Point::new(a[0].round() as i64, a[1].round() as i64)).is_some() {
            far = Some(far.unwrap_or(0.0));
        }
        let Some(t) = far else { continue };
        let mut kept = pts[..=k].to_vec();
        if t * len2.sqrt() > 1000.0 {
            kept.push(if t >= 1.0 { pts[k + 1] } else { [pts[k][0] + t * (pts[k + 1][0] - pts[k][0]), pts[k][1] + t * (pts[k + 1][1] - pts[k][1])] });
        }
        return (kept.len() >= 2).then_some(kept);
    }
    None
}

/// On how many layers via `id` joins copper of its net: copper there that joins it, or its
/// net's pour there.
fn layers_joined(routed: &Board, pours: &Pours, id: ItemId) -> usize {
    let Some(via) = routed.item(id) else { return 0 };
    let bbox = via.shape.bbox();
    (0..routed.layers.len())
        .filter(|&l| via.on(l))
        .filter(|&l| {
            !pours.joined(routed, id, l).is_empty()
                || routed.near(l, bbox).into_iter().any(|o| o != id && routed.item(o).is_some_and(|it| it.net == via.net && it.on(l) && !matches!(it.kind, Kind::Pour { .. })) && board::joined(routed, id, o))
        })
        .count()
}

/// How many things of its net the track `id` on `layer` is joined to, the tracks `own` (the
/// wire it is a piece of) aside: tracks, vias and pads, and pieces of pour. A wire joined to
/// one thing alone joins nothing to anything, however its ends lie: the hair's breadth of
/// track left inside the end of the track that led to a via now gone has both its ends in
/// that track. (Summed over a wire's pieces a thing two pieces touch counts twice: such a
/// wire is left.)
fn things_joined(routed: &Board, pours: &Pours, id: ItemId, layer: usize, own: &[ItemId]) -> usize {
    let Some(item) = routed.item(id) else { return 0 };
    let others = routed.near(layer, item.shape.bbox()).into_iter().filter(|o| !own.contains(o) && routed.item(*o).is_some_and(|it| it.net == item.net && it.on(layer) && it.is_copper() && !matches!(it.kind, Kind::Pour { .. })) && board::joined(routed, id, *o)).count();
    others + pours.joined(routed, id, layer).len()
}

/// The track that holds what the track `id` on `layer` holds, where KiCad would call `id`
/// dangling though both its ends touch copper: `id` then leads nowhere new and may go.
///
/// KiCad counts each thing joined to a track for one of its ends: the end it lies within half
/// the track's width of, and where that is both ends, the end nearer one of the thing's own
/// ends (`CONNECTIVITY_DATA::TestTrackEndpointDangling`, KiCad 9: "be wary of short segments
/// which can be connected to the same other item on each end"). A track with nothing counted
/// for one end is dangling; one with both ends under one pad or via, or both in its net's
/// pour, never is. So a piece shorter than the widths about it is dangling wherever all it
/// touches is counted for one end: the last hair of a wire that ends just past the middle of
/// the wire it joins (earring-v2a, VLED_F at (165.35, 64.98), 2026-11-28: 94 um inside a
/// 0.3 mm track), a pad's short way to a via that stood inside another track from the pad,
/// left lying along that track once [`crate::hops`] has taken the via out (the same board,
/// at (154.85, 65.25)), the last 50 um of a track drawn on into the track it joins
/// (pendant-p1-66, +3V3 at (102.55, 109.2), closed by the grid search).
///
/// Such a piece goes only where nothing comes apart for it: one track of those it is joined
/// to (the one given back, which `holds` must allow) is joined to all the others itself, and
/// to each piece of pour the track lies in. Joined as a drawn joint is (to a via also by
/// running through it with its whole width in the via's land), and no narrower than
/// the net's copper may be where tracks join ([`Board::min_joint_of`]): a hair that widens a
/// joint the two tracks' round ends alone would leave a neck is what makes the joint, and
/// stays, whatever KiCad calls it. A wire's last piece inside its pad is not one: the pad has
/// both its ends.
fn idle(routed: &Board, pours: &Pours, id: ItemId, layer: usize, holds: &dyn Fn(ItemId) -> bool) -> Option<ItemId> {
    let item = routed.item(id)?;
    let Shape::Capsule { a, b, r } = item.shape else { return None };
    if a == b || !matches!(item.kind, Kind::Track) {
        return None;
    }
    let mut others: Vec<ItemId> = routed
        .near(layer, item.shape.bbox())
        .into_iter()
        .filter(|&o| o != id && routed.item(o).is_some_and(|it| it.net == item.net && it.on(layer) && it.is_copper() && !matches!(it.kind, Kind::Pour { .. })) && board::joined(routed, id, o))
        .collect();
    others.sort_unstable();
    others.dedup();
    // What is counted for each end, as KiCad counts it.
    let (mut first, mut last) = (0, 0);
    let dist = |p: Point, q: Point| ((p.x - q.x) as f64).hypot((p.y - q.y) as f64);
    for &o in &others {
        let it = routed.item(o)?;
        // Within half the width, not at it: KiCad's `Collide` asks less than the reach, and a
        // 50 um step at 45 degrees off a pad's edge has its far end at just that.
        let hit = |p: Point| it.shape.gap(&Shape::Capsule { a: p, b: p, r: 0 }) < r as f64;
        match (hit(a), hit(b), &it.kind, &it.shape) {
            (true, true, Kind::Track, Shape::Capsule { a: s, b: e, .. }) => {
                if dist(*s, a).min(dist(*e, a)) < dist(*s, b).min(dist(*e, b)) {
                    first += 1
                } else {
                    last += 1
                }
            }
            // Both ends under one pad or via: KiCad leaves such a track be.
            (true, true, ..) => return None,
            (true, false, ..) => first += 1,
            (false, true, ..) => last += 1,
            (false, false, ..) => (),
        }
    }
    // A track is joined to a pour where an end of it lies in the pour.
    let poured = [pours.under(item.net, layer, a), pours.under(item.net, layer, b)];
    match poured {
        [Some(_), Some(_)] => return None,
        [Some(_), None] => first += 1,
        [None, Some(_)] => last += 1,
        [None, None] => (),
    }
    if first > 0 && last > 0 {
        return None;
    }
    // How narrow the net's copper may be where two of its tracks join.
    let floor = routed.min_joint_of(item.net) as f64;
    let track = |o: ItemId| routed.item(o).is_some_and(|it| matches!(it.kind, Kind::Track));
    // A track that runs through a via with its whole width inside the via's land is joined to
    // it as well as one that ends there.
    let through = |from: ItemId, o: ItemId| match (routed.item(from).map(|it| (&it.kind, it.shape.clone())), routed.item(o).map(|it| (&it.kind, it.shape.clone()))) {
        (Some((Kind::Track, Shape::Capsule { a: q0, b: q1, r: r1 })), Some((Kind::Via, Shape::Capsule { a: c, r: r2, .. }))) => board::point_segment(c, q0, q1) + r1 as f64 <= r2 as f64,
        _ => false,
    };
    others.iter().copied().find(|&from| {
        track(from)
            && holds(from)
            && others.iter().all(|&o| {
                o == from
                    || if track(o) {
                        board::joined(routed, from, o) && board::joint_neck(routed, from, o).is_some_and(|neck| neck >= floor)
                    } else {
                        board::firmly_joined(routed, from, o) || through(from, o)
                    }
            })
            && {
                let theirs = pours.joined(routed, from, layer);
                pours.joined(routed, id, layer).iter().all(|k| theirs.contains(k))
            }
    })
}

/// Whether the end `p` of a wire, whose pieces are `own` and whose end piece is `piece`, on
/// `layer`, touches copper of its net that is not the wire itself (see the module).
fn end_touches(routed: &Board, pours: &Pours, own: &[ItemId], piece: ItemId, p: Point, layer: usize) -> bool {
    let Some(item) = routed.item(piece) else { return false };
    let reach = match item.shape {
        Shape::Capsule { r, .. } => r,
        _ => 0,
    };
    let about = Shape::Capsule { a: p, b: p, r: reach };
    routed.near(layer, about.bbox()).into_iter().any(|o| {
        !own.contains(&o)
            && routed.item(o).is_some_and(|it| it.net == item.net && it.on(layer) && it.is_copper() && !matches!(it.kind, Kind::Pour { .. }) && it.shape.gap(&about) == 0.0)
            && board::joined(routed, piece, o)
    }) || pours.under(item.net, layer, p).is_some()
}
