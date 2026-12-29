//! Cached path correspondence. A move-to starts a new contour, never a connecting edge.
use super::*;

const MORPH_SAMPLES: usize = 96;

#[derive(Debug)]
pub(super) struct MorphPair {
    pub(super) kinds: (CursorKind, CursorKind),
    pub(super) layers: Vec<MorphLayer>,
}

#[derive(Debug)]
pub(super) struct MorphLayer {
    pub(super) shape: usize,
    paths: Vec<ContourPair>,
    pub(super) from: Style,
    pub(super) to: Style,
}

#[derive(Debug)]
struct ContourPair {
    from: Vec<Vec2>,
    to: Vec<Vec2>,
    closed: bool,
}

#[derive(Debug)]
struct Contour {
    points: Vec<Vec2>,
    closed: bool,
    length: f32,
}

fn contours(shape: Option<&PackShape>) -> Vec<Contour> {
    let Some(shape) = shape else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    let mut cmds = shape.cmds.as_slice();
    while !cmds.is_empty() {
        let end = cmds
            .iter()
            .enumerate()
            .skip(1)
            .find(|(_, cmd)| matches!(cmd, PackCmd::MoveTo { .. }))
            .map_or(cmds.len(), |(index, _)| index);
        let (part, rest) = cmds.split_at(end);
        cmds = rest;
        let points = flatten_shape_cmds(part);
        let length = polyline_length(&points);
        if length.is_finite() && length > 1e-4 {
            paths.push(Contour {
                points,
                length,
                closed: matches!(part.last(), Some(PackCmd::Close)),
            });
        }
    }
    // Pair the outer silhouette first, with stable ties for equal-length strokes.
    paths.sort_by(|a, b| b.length.total_cmp(&a.length));
    paths
}

fn pair_contours(left: &[Contour], right: &[Contour]) -> Vec<ContourPair> {
    let mut pairs = Vec::with_capacity(left.len().max(right.len()));
    // Reverse a compound path as a unit so winding holes stay holes.
    let mut reverse_closed = None;
    for i in 0..left.len().max(right.len()) {
        let a = left.get(i);
        let b = right.get(i);
        let closed = a.is_some_and(|p| p.closed) || b.is_some_and(|p| p.closed);
        let sample = |path: &Contour| {
            if closed && !path.closed {
                // Retrace an open stroke instead of closing it with a chord.
                let mut points = path.points.clone();
                points.extend(path.points.iter().rev().skip(1));
                resample(&points, true)
            } else {
                resample(&path.points, closed)
            }
        };
        let collapsed = |points: &[Vec2]| {
            vec![points.iter().sum::<Vec2>() / MORPH_SAMPLES as f32; MORPH_SAMPLES]
        };
        let (from, mut to) = match (a, b) {
            (Some(a), Some(b)) => (sample(a), sample(b)),
            (Some(a), None) => {
                let pts = sample(a);
                let center = collapsed(&pts);
                (pts, center)
            }
            (None, Some(b)) => {
                let pts = sample(b);
                (collapsed(&pts), pts)
            }
            (None, None) => continue,
        };
        if closed {
            let area = |points: &[Vec2]| {
                points
                    .iter()
                    .enumerate()
                    .map(|(i, p)| p.perp_dot(points[(i + 1) % MORPH_SAMPLES]))
                    .sum::<f32>()
            };
            if a.is_some_and(|p| p.closed) && b.is_some_and(|p| p.closed) {
                reverse_closed.get_or_insert_with(|| area(&from) * area(&to) < 0.0);
            }
            if reverse_closed == Some(true) {
                to.reverse();
            }
            if a.is_some() && b.is_some() {
                align_cyclic(&from, &mut to);
            }
        } else {
            let end = MORPH_SAMPLES - 1;
            let cost = |i: usize| {
                from[0].distance_squared(to[i]) + from[end].distance_squared(to[end - i])
            };
            if cost(end) < cost(0) {
                to.reverse();
            }
        }
        pairs.push(ContourPair { from, to, closed });
    }
    pairs
}

fn align_cyclic(reference: &[Vec2], target: &mut [Vec2]) {
    let mut best_cost = f32::INFINITY;
    let mut best_shift = 0;
    for shift in 0..target.len() {
        let mut cost = 0.0;
        for (i, point) in reference.iter().enumerate() {
            cost += point.distance_squared(target[(i + shift) % target.len()]);
            if cost >= best_cost {
                break;
            }
        }
        if cost < best_cost {
            best_cost = cost;
            best_shift = shift;
        }
    }
    target.rotate_left(best_shift);
}

/// Fit a circle with the same winding and least-squares phase as the deformed outline.
fn morph_to_dot(contour: &mut [Vec2; MORPH_SAMPLES], hotspot: Vec2, radius: f32, amount: f32) {
    let area: f32 = contour
        .iter()
        .enumerate()
        .map(|(i, p)| p.perp_dot(contour[(i + 1) % MORPH_SAMPLES]))
        .sum();
    let step = Vec2::from_angle(area.signum() * std::f32::consts::TAU / MORPH_SAMPLES as f32);
    let mut unit = Vec2::X;
    let mut phase = Vec2::ZERO;
    for &point in contour.iter() {
        phase += Vec2::new(unit.dot(point - hotspot), unit.perp_dot(point - hotspot));
        unit = unit.rotate(step);
    }
    let mut offset = phase.try_normalize().unwrap_or(Vec2::X) * radius;
    for point in contour {
        *point = point.lerp(hotspot + offset, amount);
        offset = offset.rotate(step);
    }
}

pub(super) fn flatten_shape_cmds(cmds: &[PackCmd]) -> Vec<Vec2> {
    let mut pts = Vec::new();
    let mut cur = Vec2::ZERO;
    let mut start = Vec2::ZERO;
    for &cmd in cmds {
        match cmd {
            PackCmd::MoveTo { p: [x, y] } => {
                cur = Vec2::new(x, y);
                start = cur;
                pts.push(cur);
            }
            PackCmd::LineTo { p: [x, y] } => {
                cur = Vec2::new(x, y);
                pts.push(cur);
            }
            PackCmd::QuadTo {
                c: [qx, qy],
                p: [x, y],
            } => {
                let p0 = cur;
                let p1 = Vec2::new(qx, qy);
                let p2 = Vec2::new(x, y);
                let steps = curve_steps(p0 - 2.0 * p1 + p2);
                for s in 1..=steps {
                    let t = s as f32 / steps as f32;
                    let mt = 1.0 - t;
                    pts.push(p0 * (mt * mt) + p1 * (2.0 * mt * t) + p2 * (t * t));
                }
                cur = p2;
            }
            PackCmd::CubicTo {
                c1: [c1x, c1y],
                c2: [c2x, c2y],
                p: [x, y],
            } => {
                let p0 = cur;
                let p1 = Vec2::new(c1x, c1y);
                let p2 = Vec2::new(c2x, c2y);
                let p3 = Vec2::new(x, y);
                let steps = curve_steps(p0 - 2.0 * p1 + p2).max(curve_steps(p1 - 2.0 * p2 + p3));
                for s in 1..=steps {
                    let t = s as f32 / steps as f32;
                    let mt = 1.0 - t;
                    pts.push(
                        p0 * (mt * mt * mt)
                            + p1 * (3.0 * mt * mt * t)
                            + p2 * (3.0 * mt * t * t)
                            + p3 * (t * t * t),
                    );
                }
                cur = p3;
            }
            PackCmd::Close => {
                pts.push(start);
                cur = start;
            }
        }
    }
    pts
}

pub(super) fn polyline_length(pts: &[Vec2]) -> f32 {
    pts.windows(2).map(|w| w[0].distance(w[1])).sum()
}

// Bound the chord error using the largest second control-point difference.
fn curve_steps(second_difference: Vec2) -> usize {
    (second_difference.length() * 24.0)
        .sqrt()
        .ceil()
        .clamp(2.0, 64.0) as usize
}

fn resample(pts: &[Vec2], closed: bool) -> Vec<Vec2> {
    let n = MORPH_SAMPLES;
    let total = polyline_length(pts);
    if total < 1e-4 {
        return vec![pts[0]; n];
    }
    let step = total / if closed { n } else { n - 1 } as f32;
    let mut out = Vec::with_capacity(n);
    out.push(pts[0]);
    let mut seg = 0usize;
    let mut acc = 0.0f32;
    for i in 1..n {
        let target = i as f32 * step;
        while seg + 1 < pts.len() {
            let d = pts[seg].distance(pts[seg + 1]);
            if acc + d >= target || seg + 2 >= pts.len() {
                let frac = if d > 1e-5 {
                    ((target - acc) / d).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                out.push(pts[seg].lerp(pts[seg + 1], frac));
                break;
            }
            acc += d;
            seg += 1;
        }
    }
    if !closed {
        out[n - 1] = pts[pts.len() - 1];
    }
    out
}

impl MorphPair {
    pub(super) fn new(
        renderer: &RigVectorRenderer,
        kinds: (CursorKind, CursorKind),
        from: &PackCursor,
        from_palette: &PackPalette,
        to: &PackCursor,
        to_palette: &PackPalette,
    ) -> Self {
        let mut layers = Vec::new();
        // Match paint layers in document order, retaining the z order at both ends.
        for i in 0..from.shapes.len().max(to.shapes.len()) {
            let a = from.shapes.get(i);
            let b = to.shapes.get(i);
            let left = contours(a);
            let right = contours(b);
            // Keep the dashed side's direction and origin so its sweep phase matches
            // the exact endpoint. Cyclic alignment may freely rotate the solid side.
            let paths = if a.and_then(|s| s.dash).is_none() && b.and_then(|s| s.dash).is_some() {
                let mut paths = pair_contours(&right, &left);
                for pair in &mut paths {
                    std::mem::swap(&mut pair.from, &mut pair.to);
                }
                paths
            } else {
                pair_contours(&left, &right)
            };
            let mut layer = MorphLayer {
                shape: i,
                paths,
                from: a
                    .map(|s| Style::resolve(renderer, s, from_palette))
                    .unwrap_or_default(),
                to: b
                    .map(|s| Style::resolve(renderer, s, to_palette))
                    .unwrap_or_default(),
            };
            // A round line cap keeps its full diameter even at zero length. Fade
            // surplus stroke-only contours with their geometry, keeping compound
            // fills together so winding holes work throughout the transition.
            if layer.from.fill.alpha == 0.0 && layer.to.fill.alpha == 0.0 {
                let matched = left.len().min(right.len());
                if matched > 0 && matched < layer.paths.len() {
                    let surplus = layer.paths.split_off(matched);
                    let (from, to) = if left.len() < right.len() {
                        (Style::default(), layer.to)
                    } else {
                        (layer.from, Style::default())
                    };
                    layers.push(layer);
                    layer = MorphLayer {
                        shape: i,
                        paths: surplus,
                        from,
                        to,
                    };
                }
            }
            layers.push(layer);
        }
        Self { kinds, layers }
    }
}

impl MorphLayer {
    pub(super) fn path(
        &self,
        point: impl Fn(Vec2, Vec2) -> Vec2,
        hotspot: Vec2,
        sample: cursor_core::MotionSample,
        primary: bool,
    ) -> Option<tiny_skia::Path> {
        let mut pb = PathBuilder::new();
        for (index, pair) in self.paths.iter().enumerate() {
            let mut contour = std::array::from_fn(|i| point(pair.from[i], pair.to[i]));
            if sample.dot_morph > 0.0 {
                if primary && index == 0 {
                    morph_to_dot(&mut contour, hotspot, sample.dot_radius, sample.dot_morph);
                } else {
                    for p in &mut contour {
                        *p = p.lerp(hotspot, sample.dot_morph);
                    }
                }
            }
            pb.move_to(contour[0].x, contour[0].y);
            for p in &contour[1..] {
                pb.line_to(p.x, p.y);
            }
            if pair.closed || (primary && index == 0 && sample.dot_morph > 0.0) {
                pb.close();
            }
        }
        pb.finish()
    }
}
