//! Zone fills as KiCad would pour them after routing, on a fine raster: each zone's outline
//! inside the board, less the clearance around other nets' copper, holes, the board edge, rule
//! areas and higher-priority pours, opened to the zone's minimum width, with islands that touch
//! none of the zone's own copper taken out. Edges are good to a raster step: the refill itself
//! is KiCad's.
//!
//! [`fill_zones`] is for showing the board: pads join their pour solidly, with no thermal
//! spokes. [`Pours`] is for telling what a pour joins once copper has been laid on the board
//! ([`crate::connectivity_poured`]): there a pad joined by thermal reliefs has its gap round it
//! and is joined only by the spokes kept for it whose land the pour still reaches. And for
//! telling which pads the copper laid leaves too few spokes ([`Pours::starved`]), as KiCad's
//! DRC counts them: a spoke into a piece of pour that joins nothing else is none.

use crate::geom::{nm, point_segment, BBox, Nm, Point, Shape};
use crate::model::{Board, Item, ItemId, Kind, ZoneArea};

/// Side of a raster cell: 25 µm, a sixth of the narrowest pour the boards here allow.
pub const STEP: Nm = 25_000;

/// How near another zone must come to one for its pour to shape that one's ([`Pours::likely_for`]):
/// more than any clearance a pour keeps.
const NEAR_ZONE: Nm = 2_000_000;

/// KiCad's arc error, by which its filler shrinks a pour less than half the minimum width.
const ARC_ERROR: Nm = 5_000;
/// A raster larger than this many cells a side is not filled, so a stray coordinate cannot ask
/// for gigabytes.
const SIDE_MAX: i64 = 20_000;

/// One zone's copper on one layer, as rectangles `[x0, y0, x1, y1]` in nanometres.
#[derive(Debug, Clone, PartialEq)]
pub struct Fill {
    pub zone: usize,
    pub net: u32,
    pub layer: usize,
    pub rects: Vec<[Nm; 4]>,
    /// Its separate pieces of copper: a plane a route cut in two has two.
    pub pieces: usize,
}

impl Fill {
    /// Its copper's area in square nanometres.
    pub fn area(&self) -> f64 {
        self.rects.iter().map(|r| (r[2] - r[0]) as f64 * (r[3] - r[1]) as f64).sum()
    }
}

/// Cells on a grid shared by every raster, so two rasters line up cell for cell.
#[derive(Clone)]
pub(crate) struct Raster {
    /// The first cell's column and row on the shared grid.
    pub(crate) i0: i64,
    pub(crate) j0: i64,
    pub(crate) w: usize,
    pub(crate) h: usize,
    pub(crate) cells: Vec<bool>,
}

impl Raster {
    fn over(b: BBox) -> Option<Raster> {
        let (i0, j0) = (b.min.x.div_euclid(STEP), b.min.y.div_euclid(STEP));
        let (i1, j1) = (b.max.x.div_euclid(STEP) + 1, b.max.y.div_euclid(STEP) + 1);
        if i1 - i0 > SIDE_MAX || j1 - j0 > SIDE_MAX || i1 <= i0 || j1 <= j0 {
            return None;
        }
        let (w, h) = ((i1 - i0) as usize, (j1 - j0) as usize);
        Some(Raster { i0, j0, w, h, cells: vec![false; w * h] })
    }

    pub(crate) fn center(&self, i: usize, j: usize) -> Point {
        Point::new((self.i0 + i as i64) * STEP + STEP / 2, (self.j0 + j as i64) * STEP + STEP / 2)
    }

    fn get(&self, i: i64, j: i64) -> bool {
        i >= 0 && j >= 0 && (i as usize) < self.w && (j as usize) < self.h && self.cells[j as usize * self.w + i as usize]
    }

    /// The cells whose centres may lie in `b`, as column and row ranges.
    fn span(&self, b: BBox) -> (std::ops::Range<usize>, std::ops::Range<usize>) {
        let clamp = |v: i64, n: usize| v.clamp(0, n as i64) as usize;
        let cols = clamp(b.min.x.div_euclid(STEP) - self.i0, self.w)..clamp(b.max.x.div_euclid(STEP) + 1 - self.i0, self.w);
        let rows = clamp(b.min.y.div_euclid(STEP) - self.j0, self.h)..clamp(b.max.y.div_euclid(STEP) + 1 - self.j0, self.h);
        (cols, rows)
    }

    /// Sets every cell whose centre is inside `polys`, taken together even-odd, to `value`.
    fn scan(&mut self, polys: &[&[Point]], value: bool) {
        let mut xs = Vec::new();
        for j in 0..self.h {
            let y = self.center(0, j).y;
            xs.clear();
            for poly in polys {
                for k in 0..poly.len() {
                    let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
                    if (a.y > y) != (b.y > y) {
                        xs.push(a.x as f64 + (y - a.y) as f64 * (b.x - a.x) as f64 / (b.y - a.y) as f64);
                    }
                }
            }
            xs.sort_by(f64::total_cmp);
            for pair in xs.chunks_exact(2) {
                let from = ((pair[0] - STEP as f64 / 2.0) / STEP as f64).ceil() as i64 - self.i0;
                let to = ((pair[1] - STEP as f64 / 2.0) / STEP as f64).ceil() as i64 - self.i0;
                for i in from.max(0)..to.min(self.w as i64) {
                    self.cells[j * self.w + i as usize] = value;
                }
            }
        }
    }

    /// Clears the cells within `b` whose centres `near` picks out.
    fn clear(&mut self, b: BBox, near: impl Fn(Point) -> bool) {
        let (cols, rows) = self.span(b);
        for j in rows {
            for i in cols.clone() {
                let k = j * self.w + i;
                if self.cells[k] && near(self.center(i, j)) {
                    self.cells[k] = false;
                }
            }
        }
    }

    /// The cells of row `j` whose centres may lie within `reach` of the segment `a`–`b`: none
    /// if the row is further than that from all of it.
    fn row_near(&self, j: usize, a: Point, b: Point, reach: f64) -> std::ops::Range<usize> {
        let y = self.center(0, j).y as f64;
        let (ay, by) = (a.y as f64, b.y as f64);
        // The part of the segment within `reach` of the row, as a span of its length.
        let (t0, t1) = if ay == by {
            if (ay - y).abs() > reach {
                return 0..0;
            }
            (0.0, 1.0)
        } else {
            let (u, v) = ((y - reach - ay) / (by - ay), (y + reach - ay) / (by - ay));
            (u.min(v).max(0.0), u.max(v).min(1.0))
        };
        if t0 > t1 {
            return 0..0;
        }
        let x = |t: f64| a.x as f64 + t * (b.x - a.x) as f64;
        let (lo, hi) = (x(t0).min(x(t1)) - reach, x(t0).max(x(t1)) + reach);
        let col = |v: f64| ((v / STEP as f64).floor() as i64 - self.i0).clamp(0, self.w as i64) as usize;
        col(lo)..(col(hi) + 1).min(self.w)
    }

    /// Clears every cell whose centre is nearer than `reach` to the segment `a`–`b`.
    fn clear_near(&mut self, a: Point, b: Point, reach: f64) {
        if reach <= 0.0 {
            return;
        }
        let (_, rows) = self.span(BBox::of([a, b]).grow(reach.ceil() as Nm));
        for j in rows {
            for i in self.row_near(j, a, b, reach) {
                let k = j * self.w + i;
                if self.cells[k] && point_segment(self.center(i, j), a, b) < reach {
                    self.cells[k] = false;
                }
            }
        }
    }

    /// Clears every cell whose centre is in `shape` or nearer than `by` to it.
    fn clear_round(&mut self, shape: &Shape, by: f64) {
        if by <= 0.0 {
            return;
        }
        match shape {
            Shape::Capsule { a, b, r } => self.clear_near(*a, *b, *r as f64 + by),
            Shape::Polygon(p) => {
                self.scan(&[p], false);
                for k in 0..p.len() {
                    self.clear_near(p[k], p[(k + 1) % p.len()], by);
                }
            }
        }
    }

    /// The cells whose centres are in `shape`.
    pub(crate) fn cells_in(&self, shape: &Shape) -> Vec<usize> {
        let mut out = Vec::new();
        let (_, rows) = self.span(shape.bbox());
        match shape {
            Shape::Capsule { a, b, r } => {
                for j in rows {
                    for i in self.row_near(j, *a, *b, *r as f64) {
                        if point_segment(self.center(i, j), *a, *b) <= *r as f64 {
                            out.push(j * self.w + i);
                        }
                    }
                }
            }
            Shape::Polygon(poly) => {
                let mut xs = Vec::new();
                for j in rows {
                    let y = self.center(0, j).y;
                    xs.clear();
                    for k in 0..poly.len() {
                        let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
                        if (a.y > y) != (b.y > y) {
                            xs.push(a.x as f64 + (y - a.y) as f64 * (b.x - a.x) as f64 / (b.y - a.y) as f64);
                        }
                    }
                    xs.sort_by(f64::total_cmp);
                    for pair in xs.chunks_exact(2) {
                        let from = ((pair[0] - STEP as f64 / 2.0) / STEP as f64).ceil() as i64 - self.i0;
                        let to = ((pair[1] - STEP as f64 / 2.0) / STEP as f64).ceil() as i64 - self.i0;
                        out.extend((from.max(0)..to.min(self.w as i64)).map(|i| j * self.w + i as usize));
                    }
                }
            }
        }
        out
    }

    /// Whether a cell differs from one of its four neighbours, the raster's edge counting as empty.
    fn edge(&self, i: usize, j: usize) -> bool {
        let v = self.cells[j * self.w + i];
        let (i, j) = (i as i64, j as i64);
        [(i - 1, j), (i + 1, j), (i, j - 1), (i, j + 1)].iter().any(|&(x, y)| self.get(x, y) != v)
    }

    /// Opens the copper by `r`: what a disc of radius `r` cannot reach by sliding inside it goes.
    fn open(&mut self, r: Nm) {
        let reach = r / STEP;
        if reach == 0 {
            return;
        }
        let disc: Vec<(i64, i64)> = (-reach..=reach)
            .flat_map(|di| (-reach..=reach).map(move |dj| (di, dj)))
            .filter(|(di, dj)| (di * di + dj * dj) * STEP * STEP <= r * r)
            .collect();
        self.open_with(&disc);
    }

    /// Opens the copper by a disc `across` cells across: a strip that many cells wide stays,
    /// one a cell narrower goes. (A disc about a cell's middle is an odd number of cells
    /// across; one of an even number is about a cell's corner.)
    fn open_across(&mut self, across: i64) {
        if across <= 1 {
            return;
        }
        // In half cells: the disc's middle, and each cell's.
        let c = if across % 2 == 0 { -1 } else { 0 };
        let reach = across / 2 + 1;
        let disc: Vec<(i64, i64)> = (-reach..=reach)
            .flat_map(|di| (-reach..=reach).map(move |dj| (di, dj)))
            .filter(|(di, dj)| (2 * di - c).pow(2) + (2 * dj - c).pow(2) <= across * across)
            .collect();
        self.open_with(&disc);
    }

    /// Opens the copper by `disc`, cells about its own: what the disc cannot reach by sliding
    /// inside the copper goes.
    fn open_with(&mut self, disc: &[(i64, i64)]) {
        let before = self.cells.clone();
        let mut eroded = self.cells.clone();
        let (w, h) = (self.w, self.h);
        let clear = |eroded: &mut Vec<bool>, i: usize, j: usize| {
            for &(di, dj) in disc {
                let (x, y) = (i as i64 - di, j as i64 - dj);
                if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                    eroded[y as usize * w + x as usize] = false;
                }
            }
        };
        for j in 0..self.h {
            for i in 0..self.w {
                // Copper on the raster's own edge borders nothing filled beyond it.
                let rim = before[j * self.w + i] && (i == 0 || j == 0 || i + 1 == self.w || j + 1 == self.h);
                if rim || (!before[j * self.w + i] && self.edge(i, j)) {
                    clear(&mut eroded, i, j);
                }
            }
        }
        self.cells = eroded;
        let eroded = self.clone();
        // Growing back from the edge of what is left reaches everything growing from all of it would.
        for j in 0..self.h {
            for i in 0..self.w {
                if eroded.cells[j * self.w + i] && eroded.edge(i, j) {
                    for &(di, dj) in disc {
                        let (x, y) = (i as i64 + di, j as i64 + dj);
                        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
                            let k = y as usize * self.w + x as usize;
                            self.cells[k] |= before[k];
                        }
                    }
                }
            }
        }
    }

    /// Keeps only the copper joined, side by side, to a seed cell.
    fn keep_seeded(&mut self, seeds: &[usize]) {
        let mut kept = vec![false; self.cells.len()];
        let mut stack: Vec<usize> = seeds.iter().copied().filter(|&k| self.cells[k]).collect();
        while let Some(k) = stack.pop() {
            if kept[k] || !self.cells[k] {
                continue;
            }
            kept[k] = true;
            let (i, j) = (k % self.w, k / self.w);
            if i > 0 {
                stack.push(k - 1);
            }
            if i + 1 < self.w {
                stack.push(k + 1);
            }
            if j > 0 {
                stack.push(k - self.w);
            }
            if j + 1 < self.h {
                stack.push(k + self.w);
            }
        }
        self.cells = kept;
    }

    /// How many pieces the copper is in, cells joined side to side.
    fn pieces(&self) -> usize {
        let mut seen = vec![false; self.cells.len()];
        let mut pieces = 0;
        for start in 0..self.cells.len() {
            if seen[start] || !self.cells[start] {
                continue;
            }
            pieces += 1;
            let mut stack = vec![start];
            while let Some(k) = stack.pop() {
                if seen[k] || !self.cells[k] {
                    continue;
                }
                seen[k] = true;
                let (i, j) = (k % self.w, k / self.w);
                if i > 0 {
                    stack.push(k - 1);
                }
                if i + 1 < self.w {
                    stack.push(k + 1);
                }
                if j > 0 {
                    stack.push(k - self.w);
                }
                if j + 1 < self.h {
                    stack.push(k + self.w);
                }
            }
        }
        pieces
    }

    /// The copper as rectangles: runs along each row, runs alike in successive rows merged.
    fn rects(&self) -> Vec<[Nm; 4]> {
        let mut done = Vec::new();
        // Open rectangles by (first column, end column): the row they started on.
        let mut open: Vec<(usize, usize, usize)> = Vec::new();
        for j in 0..=self.h {
            let mut runs = Vec::new();
            if j < self.h {
                let mut i = 0;
                while i < self.w {
                    if self.cells[j * self.w + i] {
                        let from = i;
                        while i < self.w && self.cells[j * self.w + i] {
                            i += 1;
                        }
                        runs.push((from, i));
                    }
                    i += 1;
                }
            }
            let mut still = Vec::with_capacity(runs.len());
            for (from, to, top) in open.drain(..) {
                if let Some(pos) = runs.iter().position(|&r| r == (from, to)) {
                    runs.swap_remove(pos);
                    still.push((from, to, top));
                } else {
                    let x = |i: usize| (self.i0 + i as i64) * STEP;
                    let y = |j: usize| (self.j0 + j as i64) * STEP;
                    done.push([x(from), y(top), x(to), y(j)]);
                }
            }
            still.extend(runs.into_iter().map(|(from, to)| (from, to, j)));
            open = still;
        }
        done
    }
}

/// Every zone that pours copper, filled, highest priority first.
pub fn fill_zones(board: &Board) -> Vec<Fill> {
    fill_zones_until(board, &|| false).unwrap_or_default()
}

/// The zones in the order they are poured, highest priority first.
fn order(board: &Board) -> Vec<&ZoneArea> {
    let mut order: Vec<&ZoneArea> = board.zone_areas.iter().collect();
    order.sort_by_key(|z| std::cmp::Reverse(z.priority));
    order
}

/// The fills of [`fill_zones`], or None once `stop` says so: a large board's pours take a
/// second or more, which a run's deadline must bound. `stop` is asked between zones and every
/// [`STOP_EVERY`] items or rows within one.
pub fn fill_zones_until(board: &Board, stop: &dyn Fn() -> bool) -> Option<Vec<Fill>> {
    let mut poured: Vec<(u32, usize, Raster)> = Vec::new();
    let mut fills = Vec::new();
    for zone in order(board) {
        for layer in (0..board.layers.len()).filter(|l| zone.layers & (1 << l) != 0) {
            if stop() {
                return None;
            }
            if let Some(r) = fill_one(board, zone, layer, &poured, false, false, &|_| false, false, stop)? {
                fills.push(Fill { zone: zone.zone, net: zone.net, layer, rects: r.rects(), pieces: r.pieces() });
                poured.push((zone.net, layer, r));
            }
        }
    }
    Some(fills)
}

/// How many items or raster rows a fill works through between asking whether to stop.
const STOP_EVERY: usize = 64;

/// One zone's fill on one layer: Some(None) when it pours nothing there, None when `stop` said so.
/// With `as_joined`, the pour is what joins: a block's kept pour is copper like any other, of
/// its net, and a pad joined by thermal spokes has its gap round it, the pour beyond held by
/// the lands of its spokes. Without, no pour on the board is looked at and every pad of the
/// net is poured over. A strip of pour stays where it is surely as wide as the zone's minimum
/// width; with `nearest`, where it is that wide to the nearest step.
/// What `gone` names is taken as not there, and not poured round.
#[allow(clippy::too_many_arguments)]
fn fill_one(board: &Board, zone: &ZoneArea, layer: usize, poured: &[(u32, usize, Raster)], as_joined: bool, nearest: bool, gone: &dyn Fn(&crate::model::Item) -> bool, islands: bool, stop: &dyn Fn() -> bool) -> Option<Option<Raster>> {
    let Shape::Polygon(outline) = &zone.outline else { return Some(None) };
    if outline.len() < 3 {
        return Some(None);
    }
    let mut b = BBox::of(outline.iter().copied());
    if !board.outline.is_empty() {
        let edge = BBox::of(board.outline.iter().flatten().copied());
        b = BBox { min: Point::new(b.min.x.max(edge.min.x), b.min.y.max(edge.min.y)), max: Point::new(b.max.x.min(edge.max.x), b.max.y.min(edge.max.y)) };
    }
    let Some(mut r) = Raster::over(b) else { return Some(None) };
    r.scan(&[outline], true);
    for cutout in &zone.cutouts {
        if let Shape::Polygon(c) = cutout {
            r.scan(&[c], false);
        }
    }
    if !board.outline.is_empty() {
        let mut board_area = r.clone();
        board_area.cells.fill(false);
        board_area.scan(&board.outline.iter().map(Vec::as_slice).collect::<Vec<_>>(), true);
        for (c, inside) in r.cells.iter_mut().zip(&board_area.cells) {
            *c &= inside;
        }
        for &(a, e, eb, edge) in &board.outline_edges {
            if eb.grow(edge).overlaps(b) {
                r.clear_near(a, e, edge as f64);
            }
        }
    }
    let own = zone.clearance;
    let net = zone.net;
    // How far the pour keeps from another net's copper: the zone's clearance or the nets',
    // the wider; but from a pad with a clearance of its own, that one, whatever the zone's
    // (KiCad's filler asks its rules for the clearance, and a pad's own answers before the
    // zone's is looked at: the induction hob sensor's solder jumpers, 0.05 mm, in a zone
    // that keeps 0.508 mm from everything else, 2026-11-20).
    let kept_from = |id: ItemId, item: &crate::model::Item| match board.pad_clearances.get(&id) {
        Some(&pad) if matches!(item.kind, Kind::Pad { .. }) => pad.max(board.min_clearance_nm),
        _ => own.max(board.clearance(net, item.net)),
    };
    let mut seeds = Vec::new();
    for (k, id) in board.near(layer, b).into_iter().enumerate() {
        if k % STOP_EVERY == 0 && stop() {
            return None;
        }
        let Some(item) = board.item(id) else { continue };
        if !item.on(layer) || gone(item) {
            continue;
        }
        match &item.kind {
            Kind::Keepout { forbids, .. } => {
                if let (true, Shape::Polygon(p)) = (forbids.copperpour, &item.shape) {
                    r.scan(&[p], false);
                }
            }
            // Room kept for a spoke is no copper; its land holds the pour it reaches.
            Kind::Spoke { zone: z, .. } => {
                if let (true, Some(p)) = (as_joined && *z == zone.zone, land(&item.shape, zone.min_thickness.max(STEP))) {
                    let (i, j) = (p.x.div_euclid(STEP) - r.i0, p.y.div_euclid(STEP) - r.j0);
                    if i >= 0 && j >= 0 && (i as usize) < r.w && (j as usize) < r.h {
                        seeds.push(j as usize * r.w + i as usize);
                    }
                }
            }
            Kind::Pour { kept, .. } if !(as_joined && *kept) => {}
            Kind::Pad { .. } if as_joined && item.net == net && board.relief_pads.contains_key(&(id, zone.zone)) => {
                r.clear_round(&item.shape, board.relief_pads[&(id, zone.zone)] as f64);
            }
            _ if net != 0 && item.net == net => seeds.extend(r.cells_in(&item.shape)),
            // An unplated hole with no copper round it (its pad no wider than the hole) is kept
            // from by the hole clearance alone, below: there is no copper there to keep the
            // zone's clearance from (KiCad's filler, `knockoutPadClearance`; drawduino's
            // mounting hole, 2026-11-20).
            Kind::Pad { plated: false, .. } if bare_hole(item) => {}
            _ => r.clear_round(&item.shape, kept_from(id, item) as f64),
        }
    }
    let holes = board.layers.len();
    let hole_gap = nm(board.rules.min_hole_clearance);
    for (k, id) in board.near(holes, b).into_iter().enumerate() {
        if k % STOP_EVERY == 0 && stop() {
            return None;
        }
        let Some(item) = board.item(id) else { continue };
        if gone(item) {
            continue;
        }
        let Some(Shape::Capsule { a, b: end, r: radius }) = board.hole_shape(id, item) else { continue };
        if net != 0 && item.net == net && item.on(layer) {
            continue;
        }
        let reach = radius + if bare_hole(item) { hole_gap } else { hole_gap.max(kept_from(id, item)) };
        // A slot: every point within reach of its centre line.
        r.clear_near(a, end, reach as f64);
    }
    for (other, l, done) in poured {
        if *l != layer || *other == net {
            continue;
        }
        let c = own.max(board.clearance(net, *other)) as f64;
        for j in 0..done.h {
            if j % STOP_EVERY == 0 && stop() {
                return None;
            }
            for i in 0..done.w {
                if !done.cells[j * done.w + i] {
                    continue;
                }
                let (x, y) = (done.i0 + i as i64 - r.i0, done.j0 + j as i64 - r.j0);
                if x >= 0 && y >= 0 && (x as usize) < r.w && (y as usize) < r.h {
                    r.cells[y as usize * r.w + x as usize] = false;
                }
                if done.edge(i, j) {
                    let p = done.center(i, j);
                    r.clear(BBox::of([p]).grow(c as Nm + STEP), |q| q.distance(p) < c + STEP as f64 / 2.0);
                }
            }
        }
    }
    if stop() {
        return None;
    }
    if nearest {
        // KiCad shrinks the pour by half the minimum width less its arc error and grows it back.
        r.open_across((zone.min_thickness - 2 * ARC_ERROR + STEP - 1).div_euclid(STEP));
    } else {
        r.open(zone.min_thickness / 2);
    }
    if net != 0 && !islands {
        r.keep_seeded(&seeds);
    }
    Some(r.cells.iter().any(|&c| c).then_some(r))
}

/// Whether `item` is an unplated hole with no copper round it: a pad that is not plated and
/// reaches no farther than its hole.
fn bare_hole(item: &crate::model::Item) -> bool {
    let (Kind::Pad { plated: false, .. }, Some((c, r))) = (&item.kind, item.hole) else { return false };
    let b = item.shape.bbox();
    [b.min, b.max].iter().all(|p| (p.x - c.x).abs() <= r + 1_000 && (p.y - c.y).abs() <= r + 1_000)
}

/// The middle of a spoke's land: half the land's depth in from the spoke's far end, on its
/// axis.
fn land(spoke: &Shape, depth: Nm) -> Option<Point> {
    let Shape::Polygon(c) = spoke else { return None };
    if c.len() != 4 {
        return None;
    }
    let (far, back) = (Point::new((c[1].x + c[2].x) / 2, (c[1].y + c[2].y) / 2), Point::new((c[0].x + c[3].x) / 2, (c[0].y + c[3].y) / 2));
    let t = (depth as f64 / 2.0) / far.distance(back).max(1.0);
    Some(Point::new(far.x + ((back.x - far.x) as f64 * t) as Nm, far.y + ((back.y - far.y) as f64 * t) as Nm))
}

/// One zone's pour on one layer, each cell with the piece of copper it is in.
pub(crate) struct Part {
    pub(crate) zone: usize,
    pub(crate) net: u32,
    pub(crate) layer: usize,
    /// How deep a spoke's land must be: the zone's minimum width.
    land: Nm,
    pub(crate) raster: Raster,
    /// Per cell, the piece it is in, counted from 1 over every part; 0 for none.
    pub(crate) piece: Vec<u32>,
}

/// A pad a refill leaves with too few thermal spokes on a layer ([`Pours::starved`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Starved {
    pub pad: ItemId,
    /// The zone, as numbered among the file's, and the layer of it the pad is short on.
    pub zone: usize,
    pub layer: usize,
    /// The pieces of pour its spokes end in that join nothing but the pad.
    pub pockets: Vec<usize>,
}

/// The pours as a refill would leave them round the copper on the board as it stands, to tell
/// what each piece of pour joins. A block's kept pours are copper already and are not poured.
/// Good to a raster step, as [`fill_zones`] is: the refill itself is KiCad's.
pub struct Pours {
    pub(crate) parts: Vec<Part>,
    pieces: usize,
    /// The spokes that meet another pad's, each with the piece the two are: where two pads of
    /// a net stand too near each other for pour between them, KiCad keeps the spokes they send
    /// towards each other if those meet, as a bridge from pad to pad, and that is a piece of
    /// copper of its own.
    bridges: std::collections::HashMap<ItemId, usize>,
}

impl Pours {
    pub fn of(board: &Board) -> Pours {
        Pours::with(board, false)
    }

    /// The pours as KiCad most likely leaves them. The fill is good to a step, and
    /// [`Pours::of`] drops a strip of pour that is within a step of the zone's minimum width,
    /// so that nothing is taken for joined that may not be; here such a strip stays where it
    /// is that wide to the nearest step, for telling which pour a spoke ends in
    /// ([`Pours::starved`]).
    pub fn likely(board: &Board) -> Pours {
        Pours::with(board, true)
    }

    /// [`Pours::likely`] for zone `zone` alone, and only what it is poured round: the zones
    /// poured before it on a layer of its that come near it. Quick enough to ask of every via
    /// a router tries there. Its pieces are not numbered as [`Pours::likely`]'s, and spokes that
    /// meet are not pieces of it.
    pub fn likely_for(board: &Board, zone: usize) -> Pours {
        Pours::likely_for_only(board, zone, None)
    }

    /// [`Pours::likely_for`] with the tracks and vias of the nets `only` names alone: the others
    /// taken as not there.
    pub fn likely_for_only(board: &Board, zone: usize, only: Option<&[u32]>) -> Pours {
        let Some(me) = board.zone_areas.iter().find(|z| z.zone == zone) else { return Pours { parts: Vec::new(), pieces: 0, bridges: Default::default() } };
        let near = me.outline.bbox().grow(NEAR_ZONE);
        let mut before = true;
        let zones: Vec<&ZoneArea> = order(board)
            .into_iter()
            .filter(|z| {
                let take = before && z.layers & me.layers != 0 && z.outline.bbox().overlaps(near);
                before &= z.zone != zone;
                take
            })
            .collect();
        Pours::over(board, true, zones, false, &|item| matches!(item.kind, Kind::Track | Kind::Via) && only.is_some_and(|nets| !nets.contains(&item.net)), false)
    }

    fn with(board: &Board, nearest: bool) -> Pours {
        Pours::over(board, nearest, order(board), true, &|_| false, false)
    }

    /// [`Pours::of`] with the islands that touch none of their net's copper kept: where a via
    /// would join a pour that nothing reaches yet, as a plane before any via goes down to it.
    pub fn with_islands(board: &Board) -> Pours {
        Pours::over(board, false, order(board), true, &|_| false, true)
    }

    /// The pours as KiCad most likely fills them before anything is routed: the tracks and
    /// vias that are the router's to take up as not there, no spoke's land holding anything,
    /// and every island kept. What KiCad's filler tests the end of a thermal spoke against
    /// ([`Pours::poured`]): the zone less its pads' gaps and other nets' clearances, as wide
    /// as its least width.
    /// Of zone `zone` alone, and only what it is poured round, as [`Pours::likely_for`].
    pub(crate) fn before_routing(board: &Board, zone: usize) -> Pours {
        let Some(me) = board.zone_areas.iter().find(|z| z.zone == zone) else { return Pours { parts: Vec::new(), pieces: 0, bridges: Default::default() } };
        let near = me.outline.bbox().grow(NEAR_ZONE);
        let mut before = true;
        let zones: Vec<&ZoneArea> = order(board)
            .into_iter()
            .filter(|z| {
                let take = before && z.layers & me.layers != 0 && z.outline.bbox().overlaps(near);
                before &= z.zone != zone;
                take
            })
            .collect();
        Pours::over(board, true, zones, false, &|item| matches!(item.kind, Kind::Track | Kind::Via) && !item.locked, true)
    }

    /// Whether zone `zone` pours `p` on `layer`.
    pub(crate) fn poured(&self, zone: usize, layer: usize, p: Point) -> bool {
        self.parts.iter().any(|part| part.zone == zone && part.layer == layer && Pours::at(part, p).is_some())
    }

    fn over(board: &Board, nearest: bool, zones: Vec<&ZoneArea>, spokes: bool, gone: &dyn Fn(&crate::model::Item) -> bool, islands: bool) -> Pours {
        let mut poured: Vec<(u32, usize, Raster)> = Vec::new();
        let mut parts = Vec::new();
        let mut pieces = 0u32;
        for zone in zones.into_iter().filter(|z| !z.kept) {
            for layer in (0..board.layers.len()).filter(|l| zone.layers & (1 << l) != 0) {
                let Some(Some(r)) = fill_one(board, zone, layer, &poured, true, nearest, gone, islands, &|| false) else { continue };
                poured.push((zone.net, layer, r.clone()));
                if zone.net == 0 {
                    continue;
                }
                let mut piece = vec![0u32; r.cells.len()];
                for start in 0..r.cells.len() {
                    if piece[start] != 0 || !r.cells[start] {
                        continue;
                    }
                    pieces += 1;
                    let mut stack = vec![start];
                    while let Some(k) = stack.pop() {
                        if piece[k] != 0 || !r.cells[k] {
                            continue;
                        }
                        piece[k] = pieces;
                        let (i, j) = (k % r.w, k / r.w);
                        if i > 0 {
                            stack.push(k - 1);
                        }
                        if i + 1 < r.w {
                            stack.push(k + 1);
                        }
                        if j > 0 {
                            stack.push(k - r.w);
                        }
                        if j + 1 < r.h {
                            stack.push(k + r.w);
                        }
                    }
                }
                parts.push(Part { zone: zone.zone, net: zone.net, layer, land: zone.min_thickness.max(STEP), raster: r, piece });
            }
        }
        // Spokes that meet, uncut: each one's end in the other.
        let mut bridges = std::collections::HashMap::new();
        for (s, spoke) in board.items().filter(|_| spokes) {
            let layer = spoke.layers.trailing_zeros() as usize;
            if bridges.contains_key(&s) {
                continue;
            }
            if let Some(o) = crate::check::met(board, spoke, layer).filter(|_| !crate::check::cut(board, s, spoke, layer, None)) {
                bridges.insert(s, pieces as usize);
                bridges.insert(o, pieces as usize);
                pieces += 1;
            }
        }
        Pours { parts, pieces: pieces as usize, bridges }
    }

    /// How many pieces of pour there are; each is numbered below this.
    pub fn pieces(&self) -> usize {
        self.pieces
    }

    /// Whether any net is poured.
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    /// The nets that are poured.
    pub fn nets(&self) -> Vec<u32> {
        let mut nets: Vec<u32> = self.parts.iter().map(|p| p.net).collect();
        nets.sort_unstable();
        nets.dedup();
        nets
    }

    fn at(part: &Part, p: Point) -> Option<usize> {
        let r = &part.raster;
        let (i, j) = (p.x.div_euclid(STEP) - r.i0, p.y.div_euclid(STEP) - r.j0);
        if i < 0 || j < 0 || i as usize >= r.w || j as usize >= r.h {
            return None;
        }
        match part.piece[j as usize * r.w + i as usize] {
            0 => None,
            k => Some(k as usize - 1),
        }
    }

    /// The piece of `net`'s pour on `layer` that `p` lies in: where a track's end or a via's
    /// middle there is joined to the pour.
    pub fn under(&self, net: u32, layer: usize, p: Point) -> Option<usize> {
        self.parts.iter().filter(|part| part.net == net && part.layer == layer).find_map(|part| Pours::at(part, p))
    }

    /// The piece of `net`'s pour on `layer` that covers everything within `r` of `p`: where a
    /// via of that radius stands wholly in the pour.
    pub fn piece(&self, net: u32, layer: usize, p: Point, r: Nm) -> Option<usize> {
        self.parts.iter().filter(|part| part.net == net && part.layer == layer).find_map(|part| {
            let piece = Pours::at(part, p)?;
            let n = r / STEP + 1;
            for dj in -n..=n {
                for di in -n..=n {
                    let q = Point::new(p.x + di * STEP, p.y + dj * STEP);
                    if (di * di + dj * dj) * STEP * STEP <= (r + STEP) * (r + STEP) && Pours::at(part, q) != Some(piece) {
                        return None;
                    }
                }
            }
            Some(piece)
        })
    }

    /// The places in piece `piece`, `apart` from one another, where a via of radius `r` stands
    /// wholly in it.
    pub fn room(&self, piece: usize, r: Nm, apart: Nm) -> Vec<Point> {
        let stride = (apart / STEP).max(1) as usize;
        let mut out = Vec::new();
        for part in &self.parts {
            let raster = &part.raster;
            for j in (0..raster.h).step_by(stride) {
                for i in (0..raster.w).step_by(stride) {
                    if part.piece[j * raster.w + i] as usize != piece + 1 {
                        continue;
                    }
                    let p = Point::new((raster.i0 + i as i64) * STEP + STEP / 2, (raster.j0 + j as i64) * STEP + STEP / 2);
                    if self.piece(part.net, part.layer, p, r) == Some(piece) {
                        out.push(p);
                    }
                }
            }
        }
        out
    }

    /// The pads that pad `id` is joined to on `layer` by spokes that meet, its own and theirs
    /// (a bridge from pad to pad, with no pour between the two).
    pub fn bridged(&self, board: &Board, id: ItemId, layer: usize) -> Vec<ItemId> {
        let Some(item) = board.item(id) else { return Vec::new() };
        let mut out = Vec::new();
        for s in board.near(layer, item.shape.bbox().grow(STEP)) {
            let Some(spoke) = board.item(s) else { continue };
            if !matches!(spoke.kind, Kind::Spoke { pad, .. } if pad == id) || !spoke.on(layer) || !self.bridges.contains_key(&s) {
                continue;
            }
            if let Some(Kind::Spoke { pad: other, .. }) = crate::check::met(board, spoke, layer).and_then(|o| board.item(o)).map(|o| &o.kind) {
                if !out.contains(other) {
                    out.push(*other);
                }
            }
        }
        out
    }

    /// The pieces of pour that copper item `id` is joined to on `layer`. A track is joined where
    /// an end of it lies in the pour, a via where its middle does, a pad the pour joins solidly
    /// where any of it does. A pad joined by thermal spokes is joined by each spoke whose land,
    /// past the gap round the pad, is still pour, and by each that meets another pad's.
    pub fn joined(&self, board: &Board, id: ItemId, layer: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let Some(item) = board.item(id) else { return out };
        if !item.on(layer) || !item.is_copper() {
            return out;
        }
        for part in self.parts.iter().filter(|part| part.net == item.net && part.layer == layer) {
            let mut add = |piece: Option<usize>| {
                if let Some(k) = piece.filter(|k| !out.contains(k)) {
                    out.push(k);
                }
            };
            match item.kind {
                Kind::Pad { .. } => {
                    let joins = match board.pad_zone_connect.get(&id) {
                        Some(&c) => c != 0,
                        None => !board.zones_without_pads.contains(&part.zone),
                    };
                    if !joins {
                        continue;
                    }
                    if board.relief_pads.contains_key(&(id, part.zone)) {
                        let near = item.shape.bbox().grow(STEP);
                        for s in board.near(layer, near) {
                            let Some(spoke) = board.item(s) else { continue };
                            if matches!(spoke.kind, Kind::Spoke { pad, zone, .. } if pad == id && zone == part.zone) && spoke.on(layer) {
                                add(land(&spoke.shape, part.land).and_then(|p| Pours::at(part, p)).or_else(|| self.bridges.get(&s).copied()));
                            }
                        }
                    } else {
                        for cell in part.raster.cells_in(&item.shape) {
                            add((part.piece[cell] != 0).then(|| part.piece[cell] as usize - 1));
                        }
                    }
                }
                Kind::Pour { .. } => {
                    for cell in part.raster.cells_in(&item.shape) {
                        add((part.piece[cell] != 0).then(|| part.piece[cell] as usize - 1));
                    }
                }
                _ => {
                    let (pts, len) = crate::connect::anchors(board, id);
                    for p in &pts[..len] {
                        add(Pours::at(part, *p));
                    }
                }
            }
        }
        out
    }

    /// The pads a refill leaves with too few thermal spokes, as KiCad's DRC counts them
    /// (`starved_thermal`, its `drc_test_provider_zone_connections`, 9.0.8). A spoke counts
    /// where its land is pour that joins something besides the pad: a piece of pour that only
    /// the pad's own spokes reach leads nowhere. A track of the pad's net that leaves the pad, on
    /// any layer, counts as a spoke where its far end lies over the zone's pour on this one. A
    /// pad with nothing that counts is let be if its spokes all end in such pieces (it is the
    /// connections that are then open, not the reliefs that are starved), and so is one no
    /// spoke reaches at all.
    pub fn starved(&self, board: &Board) -> Vec<Starved> {
        // What each piece of pour joins: one item, or more.
        let mut one: Vec<Option<ItemId>> = vec![None; self.pieces];
        let mut more = vec![false; self.pieces];
        for (id, item) in board.items().filter(|(_, it)| matches!(it.kind, Kind::Pad { .. } | Kind::Track | Kind::Via)) {
            for part in self.parts.iter().filter(|part| part.net == item.net && item.on(part.layer)) {
                let pieces: Vec<usize> = match item.kind {
                    Kind::Pad { .. } => self.joined(board, id, part.layer),
                    _ => part.raster.cells_in(&item.shape).into_iter().filter(|&c| part.piece[c] != 0).map(|c| part.piece[c] as usize - 1).collect(),
                };
                for k in pieces {
                    match one[k] {
                        None => one[k] = Some(id),
                        Some(o) if o != id => more[k] = true,
                        Some(_) => {}
                    }
                }
            }
        }
        // Each relief pad's uncut spokes on each layer of its zone, with the piece each ends
        // in. An uncut spoke with no pour at its end by this fill is one that meets another
        // pad's (a bridge from pad to pad), or one whose land the fill, good to a step, has
        // just lost: KiCad has it, and it is taken to lead on.
        struct Relief<'a> {
            pad: ItemId,
            item: &'a Item,
            part: &'a Part,
            gap: Nm,
            need: usize,
            ends: Vec<Option<usize>>,
        }
        // The pieces that are one copper through a pad: its spokes all start at its middle, so
        // two of them are one piece of copper unless its hole parts them (KiCad takes a relief
        // pad's hole out of the pour last of all): two a quarter turn apart where the corner
        // they share lies outside the hole, two opposite where they are wider than it.
        let mut same: Vec<usize> = (0..self.pieces).collect();
        fn root(same: &mut [usize], mut k: usize) -> usize {
            while same[k] != k {
                same[k] = same[same[k]];
                k = same[k];
            }
            k
        }
        let mut reliefs = Vec::new();
        for (&(pad, zone), &gap) in &board.relief_pads {
            let Some(item) = board.item(pad) else { continue };
            for part in self.parts.iter().filter(|part| part.zone == zone && item.on(part.layer)) {
                let layer = part.layer;
                let spokes: Vec<(ItemId, &Item)> = board
                    .near(layer, item.shape.bbox().grow(STEP))
                    .into_iter()
                    .filter_map(|s| board.item(s).map(|it| (s, it)))
                    .filter(|(_, it)| matches!(it.kind, Kind::Spoke { pad: p, zone: z, .. } if p == pad && z == zone) && it.on(layer))
                    .collect();
                let Some(need) = spokes.iter().find_map(|(_, it)| match it.kind {
                    Kind::Spoke { need, .. } => Some(need as usize),
                    _ => None,
                }) else {
                    continue;
                };
                // Each uncut spoke: its piece, the way it runs and half its width.
                let whole: Vec<(Option<usize>, [f64; 2], f64)> = spokes
                    .iter()
                    .filter(|&&(s, spoke)| !crate::check::cut(board, s, spoke, layer, None))
                    .filter_map(|&(_, spoke)| {
                        let Shape::Polygon(c) = &spoke.shape else { return None };
                        let along = [((c[1].x + c[2].x) - (c[0].x + c[3].x)) as f64, ((c[1].y + c[2].y) - (c[0].y + c[3].y)) as f64];
                        let len = along[0].hypot(along[1]).max(1.0);
                        Some((land(&spoke.shape, part.land).and_then(|p| Pours::at(part, p)), [along[0] / len, along[1] / len], c[0].distance(c[3]) / 2.0))
                    })
                    .collect();
                let hole = item.hole.map_or(0.0, |(_, r)| r as f64);
                for i in 0..whole.len() {
                    for j in 0..i {
                        let (a, b) = (&whole[i], &whole[j]);
                        let turn = a.1[0] * b.1[0] + a.1[1] * b.1[1];
                        let half = a.2.min(b.2);
                        let through = if turn < -0.7 { half > hole } else { turn < 0.7 && half * std::f64::consts::SQRT_2 > hole };
                        if !through {
                            continue;
                        }
                        match (a.0, b.0) {
                            (Some(x), Some(y)) => {
                                let (x, y) = (root(&mut same, x), root(&mut same, y));
                                same[x] = y;
                            }
                            // One of them taken to lead on: so does the other.
                            (Some(x), None) | (None, Some(x)) => more[x] = true,
                            (None, None) => {}
                        }
                    }
                }
                reliefs.push(Relief { pad, item, part, gap, need, ends: whole.iter().map(|w| w.0).collect() });
            }
        }
        // What every piece of one copper joins, taken together.
        for k in 0..self.pieces {
            let r = root(&mut same, k);
            if r == k {
                continue;
            }
            more[r] |= more[k] || matches!((one[r], one[k]), (Some(x), Some(y)) if x != y);
            one[r] = one[r].or(one[k]);
        }
        let mut out = Vec::new();
        for Relief { pad, item, part, gap, need, ends } in reliefs {
            let (mut whole, mut pockets) = (0, Vec::new());
            for end in ends {
                match end {
                    Some(k) if !more[root(&mut same, k)] => pockets.push(k),
                    _ => whole += 1,
                }
            }
            if (whole == 0 && pockets.is_empty()) || whole >= need {
                continue;
            }
            let half = gap as f64 / 2.0;
            let on_pad = |p: Point| item.shape.gap_within(&Shape::Capsule { a: p, b: p, r: 0 }, half) < half;
            for l in 0..board.layers.len() {
                for t in board.near(l, item.shape.bbox().grow(gap)).into_iter().filter_map(|t| board.item(t)) {
                    let (Kind::Track, Shape::Capsule { a, b, .. }) = (&t.kind, &t.shape) else { continue };
                    if t.net != item.net || !t.on(l) {
                        continue;
                    }
                    let far = if on_pad(*a) {
                        *b
                    } else if on_pad(*b) {
                        *a
                    } else {
                        continue;
                    };
                    // The zone's copper is its pour and its spokes, less the pad's hole. (A pad's
                    // spokes meet at its middle, where a track to it ends: on the edge of each.)
                    let in_a_spoke = || {
                        board.near(part.layer, BBox::of([far]).grow(STEP)).into_iter().any(|s| {
                            board.item(s).is_some_and(|it| matches!(it.kind, Kind::Spoke { zone, .. } if zone == part.zone) && it.on(part.layer) && it.shape.gap_within(&Shape::Capsule { a: far, b: far, r: 0 }, STEP as f64) < STEP as f64 && !item.hole.is_some_and(|(c, r)| far.distance(c) <= r as f64) && !crate::check::cut(board, s, it, part.layer, None))
                        })
                    };
                    whole += usize::from(Pours::at(part, far).is_some() || in_a_spoke());
                }
            }
            // With nothing else that counts, the spokes into such pieces do.
            if whole == 0 {
                whole = pockets.len();
            }
            if whole < need {
                pockets.sort_unstable();
                pockets.dedup();
                out.push(Starved { pad, zone: part.zone, layer: part.layer, pockets });
            }
        }
        out.sort_by_key(|s| (s.layer, s.pad, s.zone));
        out
    }

    /// Whether piece `piece` ends at copper item `id` of another net: some of it lies as near
    /// the item as its pour keeps from it, to a step or two.
    pub fn beside(&self, board: &Board, piece: usize, id: ItemId) -> bool {
        let Some(item) = board.item(id) else { return false };
        self.parts.iter().filter(|part| item.on(part.layer) && part.net != item.net).any(|part| {
            let own = board.zone_areas.iter().find(|z| z.zone == part.zone).map_or(0, |z| z.clearance);
            let reach = own.max(board.clearance(part.net, item.net)) + 2 * STEP;
            let r = &part.raster;
            let (cols, rows) = r.span(item.shape.bbox().grow(reach));
            rows.into_iter().any(|j| {
                cols.clone().any(|i| {
                    let c = r.center(i, j);
                    part.piece[j * r.w + i] as usize == piece + 1 && item.shape.gap_within(&Shape::Capsule { a: c, b: c, r: 0 }, reach as f64) < reach as f64
                })
            })
        })
    }

    /// The pour of every net on `layer` as rectangles `[x0, y0, x1, y1]`, with each one's net.
    pub fn rects(&self, layer: usize) -> Vec<(u32, [Nm; 4])> {
        self.parts.iter().filter(|p| p.layer == layer).flat_map(|p| p.raster.rects().into_iter().map(move |r| (p.net, r))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Item;

    fn board(text: &str) -> Board {
        let (pcb, copper) = kicad::parse_board(text).unwrap();
        Board::new(&pcb, &copper, kicad::Rules::parse("{}").unwrap())
    }

    const ZONE: &str = r#"(kicad_pcb (version 20240101) (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (31 "B.Cu" signal)) (net 0 "") (net 1 "GND") (net 2 "SIG")
        (zone (net 1) (net_name "GND") (layer "F.Cu") (uuid "z") (connect_pads yes (clearance 0.2))
          (min_thickness 0.2) (polygon (pts (xy 0 0) (xy 10 0) (xy 10 10) (xy 0 10)))))"#;

    fn track(net: u32, a: Point, b: Point) -> Item {
        Item { kind: Kind::Track, net, layers: 1, shape: Shape::Capsule { a, b, r: 100_000 }, hole: None, locked: false, span: None }
    }

    fn covered(fills: &[Fill], p: Point) -> bool {
        fills.iter().any(|f| f.rects.iter().any(|r| p.x >= r[0] && p.x < r[2] && p.y >= r[1] && p.y < r[3]))
    }

    #[test]
    fn a_pour_keeps_clear_of_other_nets_and_drops_islands_without_its_own_copper() {
        let mut b = board(ZONE);
        assert!(fill_zones(&b).is_empty(), "a pour touching none of its net's copper is one island, removed");
        b.insert(track(1, Point::new(1_000_000, 1_000_000), Point::new(2_000_000, 1_000_000)));
        // A wall of another net from top to bottom cuts off the right side.
        b.insert(track(2, Point::new(5_000_000, -1_000_000), Point::new(5_000_000, 11_000_000)));
        let fills = fill_zones(&b);
        assert_eq!(fills.len(), 1);
        assert!(covered(&fills, Point::new(3_000_000, 5_000_000)));
        assert!(!covered(&fills, Point::new(8_000_000, 5_000_000)), "the island right of the wall has no GND copper");
        // 0.1 mm half-width plus 0.2 mm clearance: nothing within 0.3 mm of the wall's centre.
        assert!(!covered(&fills, Point::new(4_750_000, 5_000_000)));
        assert!(covered(&fills, Point::new(4_650_000, 5_000_000)));
        assert_eq!(fills[0].pieces, 1);
    }

    /// Whether a strip `cells` wide down the middle of a raster is still there once opened.
    fn strip_stays(cells: i64, open: impl Fn(&mut Raster)) -> bool {
        let mut r = Raster::over(BBox::of([Point::new(0, 0), Point::new(60 * STEP, 60 * STEP)])).unwrap();
        let strip = [Point::new(20 * STEP, 5 * STEP), Point::new((20 + cells) * STEP, 5 * STEP), Point::new((20 + cells) * STEP, 55 * STEP), Point::new(20 * STEP, 55 * STEP)];
        r.scan(&[&strip], true);
        assert_eq!(r.cells.iter().filter(|&&c| c).count() as i64, cells * 50);
        open(&mut r);
        r.cells.iter().any(|&c| c)
    }

    #[test]
    fn a_strip_stays_where_a_disc_that_many_cells_across_fits_in_it() {
        assert!(strip_stays(10, |r| r.open_across(10)), "an even number of cells");
        assert!(!strip_stays(9, |r| r.open_across(10)));
        assert!(strip_stays(11, |r| r.open_across(11)), "an odd number");
        assert!(!strip_stays(10, |r| r.open_across(11)));
        // Opening by half of 0.254 mm, as the pours that tell what is joined are, drops a
        // strip of ten cells, which may be 0.25 mm or 0.27.
        assert!(!strip_stays(10, |r| r.open(127_000)));
        assert!(strip_stays(11, |r| r.open(127_000)));
    }

    #[test]
    fn a_pour_cut_in_two_with_its_own_copper_on_both_sides_is_two_pieces() {
        let mut b = board(ZONE);
        b.insert(track(1, Point::new(1_000_000, 1_000_000), Point::new(2_000_000, 1_000_000)));
        let whole = fill_zones(&b);
        assert_eq!(whole[0].pieces, 1);
        b.insert(track(1, Point::new(8_000_000, 1_000_000), Point::new(9_000_000, 1_000_000)));
        b.insert(track(2, Point::new(5_000_000, -1_000_000), Point::new(5_000_000, 11_000_000)));
        let cut = fill_zones(&b);
        assert_eq!(cut[0].pieces, 2);
        // The wall takes its own width and a clearance each side, 0.6 mm by 10 mm.
        let lost = (whole[0].area() - cut[0].area()) / 1e12;
        assert!((lost - 6.0).abs() < 0.5, "{lost} mm²");
    }
}
