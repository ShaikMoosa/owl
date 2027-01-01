//! Draws one vector annotation into an image, with smoothed edges.
use crate::codec::RawImage;
use crate::geometry::PointI;
use crate::image_compose::{blur_mask, rgba, set_px};
use crate::vector_shapes::{ArrowStyle, VectorShape, VectorShapeKind};

pub(crate) mod annotation_passes;
pub use annotation_passes::draw_annotations;

/// Most points one freehand stroke may carry.
const MAX_PENCIL_POINTS: usize = 20_000;
/// Largest coordinate or size a shape may carry, so geometry stays exact.
const MAX_SHAPE_EXTENT: i32 = 100_000;
/// Straight pieces a curved arrow is drawn with.
const CURVE_STEPS: u16 = 64;
/// How dark a shadow is, in percent of the shape's own cover.
const SHADOW_STRENGTH: u16 = 35;

type Point = (f32, f32);

enum Body {
    Box {
        radius: f32,
    },
    Oval,
    /// Round-ended strokes: lines and arrows.
    Strokes(Vec<(Point, Point)>),
    /// A filled outline: the tapered arrow.
    Wedge(Vec<Point>),
}

struct Geometry {
    body: Body,
    centre: Point,
    /// Half the width and height of a box or ellipse.
    half: Point,
    /// Sine and cosine of the clockwise turn of a box or ellipse.
    turn: (f32, f32),
    /// Left, top, right and bottom of everything that gets painted.
    painted: (f32, f32, f32, f32),
}

/// Draw a box, ellipse, line or arrow with smoothed edges. Each pixel is
/// blended once, so a see-through stroke has one shade where it overlaps.
pub fn rasterize_vector(canvas: &mut RawImage, shape: &VectorShape) -> Result<(), &'static str> {
    check(shape)?;
    if annotation_passes::paint(canvas, shape)? {
        return Ok(());
    }
    let geometry = geometry(shape);
    if shape.shadow {
        paint_with_shadow(canvas, shape, &geometry)?;
    } else {
        paint(canvas, shape, &geometry, (0, 0));
    }
    Ok(())
}

fn check(shape: &VectorShape) -> Result<(), &'static str> {
    shape
        .style
        .validate()
        .map_err(|_| "invalid stroke/opacity")?;
    let turns = matches!(
        shape.kind,
        VectorShapeKind::Rectangle { .. } | VectorShapeKind::Ellipse
    );
    if shape.rotation_degrees != 0 && !turns {
        return Err("only boxes and ellipses can be rotated");
    }
    if matches!(shape.kind, VectorShapeKind::Arrow { curved: true, .. }) && shape.control.is_none()
    {
        return Err("a curved arrow needs a control point");
    }
    match &shape.kind {
        VectorShapeKind::Pencil { points } => {
            let extent = -MAX_SHAPE_EXTENT..=MAX_SHAPE_EXTENT;
            if points.is_empty() || points.len() > MAX_PENCIL_POINTS {
                return Err("a pencil stroke needs between 1 and 20000 points");
            }
            if points
                .iter()
                .any(|p| !extent.contains(&p.x) || !extent.contains(&p.y))
            {
                return Err("shape is outside the supported range");
            }
        }
        VectorShapeKind::Redaction { strength, .. } if !(1..=100).contains(strength) => {
            return Err("redaction strength must be 1 to 100");
        }
        VectorShapeKind::Spotlight { dim } if *dim > 95 => {
            return Err("a spotlight can dim by at most 95 percent");
        }
        _ => {}
    }
    let b = shape.bounds;
    let (start, end) = line_endpoints(shape);
    let control = shape.control.map_or(start, |point| (point.x, point.y));
    let extent = -MAX_SHAPE_EXTENT..=MAX_SHAPE_EXTENT;
    let values = [
        b.x, b.y, b.width, b.height, start.0, start.1, end.0, end.1, control.0, control.1,
    ];
    if b.width <= 0 || b.height <= 0 || !values.iter().all(|value| extent.contains(value)) {
        return Err("shape is outside the supported range");
    }
    Ok(())
}

fn geometry(shape: &VectorShape) -> Geometry {
    let b = shape.bounds;
    let half_stroke = f32::from(shape.style.stroke_width) / 2.0;
    // Pixel (x, y) is the point (x, y); the box spans its first and last pixel.
    let (left, top) = (b.x as f32, b.y as f32);
    let (right, bottom) = ((b.right() - 1) as f32, (b.bottom() - 1) as f32);
    let centre = ((left + right) / 2.0, (top + bottom) / 2.0);
    let mut half = ((right - left) / 2.0, (bottom - top) / 2.0);
    let radians = f32::from(shape.rotation_degrees).to_radians();
    let turn = if shape.rotation_degrees == 0 {
        (0.0, 1.0)
    } else {
        radians.sin_cos()
    };
    let body = match shape.kind {
        VectorShapeKind::Rectangle { corner_radius } => Body::Box {
            radius: f32::from(corner_radius).min(half.0).min(half.1),
        },
        VectorShapeKind::Ellipse => {
            half = (half.0.max(1.0), half.1.max(1.0));
            Body::Oval
        }
        VectorShapeKind::Line => {
            let (start, end) = ends(shape);
            Body::Strokes(vec![(start, end)])
        }
        VectorShapeKind::Arrow { head_size, curved } => arrow(shape, head_size, curved),
        VectorShapeKind::Pencil { ref points } => Body::Strokes(pencil(points)),
        // Painted by `annotation_passes` before this is reached.
        VectorShapeKind::Redaction { .. }
        | VectorShapeKind::Highlight
        | VectorShapeKind::Spotlight { .. }
        | VectorShapeKind::Bitmap { .. } => Body::Strokes(Vec::new()),
    };
    let reach = half_stroke + 1.0;
    let painted = match &body {
        Body::Box { .. } | Body::Oval => {
            let (sin, cos) = turn;
            let x = (half.0 * cos).abs() + (half.1 * sin).abs() + reach;
            let y = (half.0 * sin).abs() + (half.1 * cos).abs() + reach;
            (centre.0 - x, centre.1 - y, centre.0 + x, centre.1 + y)
        }
        Body::Strokes(segments) => around(segments.iter().flat_map(|&(a, z)| [a, z]), reach),
        Body::Wedge(points) => around(points.iter().copied(), 1.0),
    };
    Geometry {
        body,
        centre,
        half,
        turn,
        painted,
    }
}

/// The pieces of a freehand stroke; a single point is a dot.
fn pencil(points: &[PointI]) -> Vec<(Point, Point)> {
    let at = |p: &PointI| (p.x as f32, p.y as f32);
    if let [only] = points {
        return vec![(at(only), at(only))];
    }
    points
        .windows(2)
        .map(|pair| (at(&pair[0]), at(&pair[1])))
        .collect()
}

fn around(points: impl Iterator<Item = Point>, reach: f32) -> (f32, f32, f32, f32) {
    points.fold(
        (f32::MAX, f32::MAX, f32::MIN, f32::MIN),
        |(left, top, right, bottom), (x, y)| {
            (
                left.min(x - reach),
                top.min(y - reach),
                right.max(x + reach),
                bottom.max(y + reach),
            )
        },
    )
}

fn ends(shape: &VectorShape) -> (Point, Point) {
    let (start, end) = line_endpoints(shape);
    (
        (start.0 as f32, start.1 as f32),
        (end.0 as f32, end.1 as f32),
    )
}

/// The unit vector from `from` towards `to`, and the distance between them.
fn heading(from: Point, to: Point) -> (Point, f32) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = dx.hypot(dy).max(1.0);
    ((dx / length, dy / length), length)
}

fn arrow(shape: &VectorShape, head_size: u16, curved: bool) -> Body {
    let (tail, tip) = ends(shape);
    let head = f32::from(head_size.max(4));
    let bend = shape
        .control
        .filter(|_| curved)
        .map(|point| (point.x as f32, point.y as f32));
    if shape.arrow_style == ArrowStyle::Tapered && bend.is_none() {
        let ((ux, uy), length) = heading(tail, tip);
        let head = head.min(length);
        let width = f32::from(shape.style.stroke_width);
        let (thin, neck) = ((width / 4.0).max(0.5), width * 0.75);
        let wing = (head * 0.7).max(neck * 1.5);
        let back = (tip.0 - ux * head, tip.1 - uy * head);
        let side = |at: Point, by: f32| (at.0 - uy * by, at.1 + ux * by);
        return Body::Wedge(vec![
            side(tail, thin),
            side(back, neck),
            side(back, wing),
            tip,
            side(back, -wing),
            side(back, -neck),
            side(tail, -thin),
        ]);
    }
    let mut segments = Vec::new();
    match bend {
        Some(control) => {
            let mut last = tail;
            for step in 1..=CURVE_STEPS {
                let t = f32::from(step) / f32::from(CURVE_STEPS);
                let u = 1.0 - t;
                let next = (
                    u * u * tail.0 + 2.0 * u * t * control.0 + t * t * tip.0,
                    u * u * tail.1 + 2.0 * u * t * control.1 + t * t * tip.1,
                );
                segments.push((last, next));
                last = next;
            }
        }
        None => segments.push((tail, tip)),
    }
    // A head points the way the line arrives at it.
    let wings = |segments: &mut Vec<(Point, Point)>, from: Point, at: Point| {
        let ((ux, uy), _) = heading(from, at);
        let (back_x, back_y) = (at.0 - ux * head, at.1 - uy * head);
        let wing = head * 0.8;
        segments.push((at, (back_x - uy * wing, back_y + ux * wing)));
        segments.push((at, (back_x + uy * wing, back_y - ux * wing)));
    };
    wings(
        &mut segments,
        bend.filter(|&c| c != tip).unwrap_or(tail),
        tip,
    );
    if shape.arrow_style == ArrowStyle::Double {
        wings(
            &mut segments,
            bend.filter(|&c| c != tail).unwrap_or(tip),
            tail,
        );
    }
    Body::Strokes(segments)
}

fn segment_distance(p: Point, a: Point, b: Point) -> f32 {
    let (abx, aby) = (b.0 - a.0, b.1 - a.1);
    let length = abx * abx + aby * aby;
    let t = if length > 0.0 {
        (((p.0 - a.0) * abx + (p.1 - a.1) * aby) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.0 - a.0 - abx * t).hypot(p.1 - a.1 - aby * t)
}

/// Signed distance from a closed outline, negative inside.
fn polygon_distance(p: Point, points: &[Point]) -> f32 {
    let mut distance = f32::MAX;
    let mut inside = false;
    for (index, &a) in points.iter().enumerate() {
        let b = points[(index + 1) % points.len()];
        distance = distance.min(segment_distance(p, a, b));
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0) {
            inside = !inside;
        }
    }
    if inside { -distance } else { distance }
}

/// Signed distance from the ellipse edge, negative inside (close approximation).
fn ellipse_distance(p: Point, centre: Point, radii: Point) -> f32 {
    let (x, y) = (p.0 - centre.0, p.1 - centre.1);
    let k0 = (x / radii.0).hypot(y / radii.1);
    let k1 = (x / (radii.0 * radii.0)).hypot(y / (radii.1 * radii.1));
    if k1 < 1e-6 {
        return -radii.0.min(radii.1);
    }
    k0 * (k0 - 1.0) / k1
}

/// Blend `color` over one pixel in proportion to how much of it is covered.
fn cover(canvas: &mut RawImage, x: i32, y: i32, color: [u8; 4], coverage: f32) {
    let alpha = (f32::from(color[3]) * coverage.clamp(0.0, 1.0)) as u8;
    if alpha > 0 {
        set_px(canvas, x, y, &[color[0], color[1], color[2], alpha]);
    }
}

/// The pixel columns and rows of `painted` that lie on a canvas of this size.
fn pixels(painted: (f32, f32, f32, f32), width: u32, height: u32) -> (i32, i32, i32, i32) {
    let limit = |value: f32, size: u32| (value as i64).clamp(0, i64::from(size)) as i32;
    (
        limit(painted.0.floor(), width),
        limit(painted.1.floor(), height),
        limit(painted.2.ceil() + 1.0, width),
        limit(painted.3.ceil() + 1.0, height),
    )
}

/// How far each pixel of `area` is from the closest of `segments`, for the
/// pixels within `reach` of one. Each piece is measured only around itself, so
/// a long curve does not cost all of its pieces at every pixel.
fn distances(
    segments: &[(Point, Point)],
    reach: f32,
    (x_from, y_from, x_to, y_to): (i32, i32, i32, i32),
    origin: (i32, i32),
) -> Vec<f32> {
    let across = (x_to - x_from).max(0) as usize;
    let mut nearest = vec![f32::MAX; across * (y_to - y_from).max(0) as usize];
    let (ox, oy) = (origin.0 as f32, origin.1 as f32);
    for &(a, z) in segments {
        let (left, top, right, bottom) = around([a, z].into_iter(), reach);
        let own = (left - ox, top - oy, right - ox, bottom - oy);
        let (left, top, right, bottom) = pixels(own, x_to as u32, y_to as u32);
        for y in top.max(y_from)..bottom {
            for x in left.max(x_from)..right {
                let p = ((x + origin.0) as f32, (y + origin.1) as f32);
                let index = (y - y_from) as usize * across + (x - x_from) as usize;
                nearest[index] = nearest[index].min(segment_distance(p, a, z));
            }
        }
    }
    nearest
}

/// Paint onto a canvas whose first pixel is `origin` in the shape's own space.
fn paint(canvas: &mut RawImage, shape: &VectorShape, geometry: &Geometry, origin: (i32, i32)) {
    let faded = |color| {
        let mut color = rgba(color);
        color[3] = ((u16::from(color[3]) * u16::from(shape.style.opacity)) / 100) as u8;
        color
    };
    let stroke = faded(shape.style.stroke);
    let fill = shape.style.fill.map(faded);
    let half_stroke = f32::from(shape.style.stroke_width) / 2.0;
    let (left, top, right, bottom) = geometry.painted;
    let painted = (
        left - origin.0 as f32,
        top - origin.1 as f32,
        right - origin.0 as f32,
        bottom - origin.1 as f32,
    );
    let (x_from, y_from, x_to, y_to) = pixels(painted, canvas.width(), canvas.height());
    let (centre, half, (sin, cos)) = (geometry.centre, geometry.half, geometry.turn);
    let area = (x_from, y_from, x_to, y_to);
    let nearest = match &geometry.body {
        Body::Strokes(segments) => distances(segments, half_stroke + 0.5, area, origin),
        _ => Vec::new(),
    };
    let across = (x_to - x_from).max(0) as usize;

    for y in y_from..y_to {
        for x in x_from..x_to {
            let p = ((x + origin.0) as f32, (y + origin.1) as f32);
            // Turn the pixel back, so a box or ellipse is measured upright.
            let (dx, dy) = (p.0 - centre.0, p.1 - centre.1);
            let upright = (
                centre.0 + dx * cos + dy * sin,
                centre.1 - dx * sin + dy * cos,
            );
            let (inside, outline) = match &geometry.body {
                &Body::Box { radius } => {
                    let dx = (upright.0 - centre.0).abs() - (half.0 - radius);
                    let dy = (upright.1 - centre.1).abs() - (half.1 - radius);
                    // Square corners stay sharp: the larger axis distance.
                    let signed = if radius > 0.0 {
                        dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius
                    } else {
                        dx.max(dy)
                    };
                    // A fill takes in the box's first and last pixels whole.
                    (1.0 - signed, half_stroke + 0.5 - signed.abs())
                }
                Body::Oval => {
                    let signed = ellipse_distance(upright, centre, half);
                    (0.5 - signed, half_stroke + 0.5 - signed.abs())
                }
                Body::Strokes(_) => {
                    let index = (y - y_from) as usize * across + (x - x_from) as usize;
                    (0.0, half_stroke + 0.5 - nearest[index])
                }
                Body::Wedge(points) => (0.0, 0.5 - polygon_distance(p, points)),
            };
            if let Some(color) = fill {
                cover(canvas, x, y, color, inside);
            }
            cover(canvas, x, y, stroke, outline);
        }
    }
}

/// Paint the shape on its own layer, so its shadow can be cast from exactly
/// what it covers.
fn paint_with_shadow(
    canvas: &mut RawImage,
    shape: &VectorShape,
    geometry: &Geometry,
) -> Result<(), &'static str> {
    let width = f32::from(shape.style.stroke_width);
    let drop = (width * 0.75).round().max(2.0) as i32;
    let blur = usize::from(shape.style.stroke_width.clamp(2, 32));
    let pad = (blur as i32 + drop) as f32;
    let (left, top, right, bottom) = geometry.painted;
    let (x0, y0, x1, y1) = pixels(
        (left - pad, top - pad, right + pad, bottom + pad),
        canvas.width(),
        canvas.height(),
    );
    if x1 <= x0 || y1 <= y0 {
        return Ok(());
    }
    let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let mut layer = RawImage::new(w as u32, h as u32, vec![0; w * h * 4])
        .map_err(|_| "shape is outside the supported range")?;
    paint(&mut layer, shape, geometry, (x0, y0));
    let cast = blur_mask(
        layer
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[3])
            .collect(),
        w,
        h,
        blur,
    );
    for y in drop.max(0) as usize..h {
        for x in 0..w {
            let strength = u16::from(cast[(y - drop as usize) * w + x]) * SHADOW_STRENGTH / 100;
            if strength > 0 {
                set_px(
                    canvas,
                    x0 + x as i32,
                    y0 + y as i32,
                    &[0, 0, 0, strength as u8],
                );
            }
        }
    }
    for (index, pixel) in layer.rgba().as_chunks::<4>().0.iter().enumerate() {
        if pixel[3] > 0 {
            let (x, y) = ((index % w) as i32, (index / w) as i32);
            set_px(
                canvas,
                x0 + x,
                y0 + y,
                &[pixel[0], pixel[1], pixel[2], pixel[3]],
            );
        }
    }
    Ok(())
}

fn line_endpoints(shape: &VectorShape) -> ((i32, i32), (i32, i32)) {
    match (shape.drag_start, shape.drag_end) {
        (Some(start), Some(end)) => ((start.x, start.y), (end.x, end.y)),
        _ => {
            let b = shape.bounds;
            (
                (b.x, b.y.saturating_add(b.height).saturating_sub(1)),
                (b.x.saturating_add(b.width).saturating_sub(1), b.y),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::{EncodeOptions, OutputFormat, decode_still, encode_still};
    use crate::color_style::{AnnotationStyle, RgbaColor};
    use crate::geometry::PointI;
    use crate::vector_shapes::{ArrowStyle, from_drag};

    const PINK: RgbaColor = RgbaColor {
        r: 245,
        g: 36,
        b: 95,
        a: 255,
    };

    fn outline(width: u16) -> AnnotationStyle {
        AnnotationStyle {
            stroke: PINK,
            fill: None,
            stroke_width: width,
            opacity: 100,
        }
    }
    fn solid() -> AnnotationStyle {
        AnnotationStyle {
            stroke: RgbaColor { a: 0, ..PINK },
            fill: Some(PINK),
            stroke_width: 4,
            opacity: 100,
        }
    }
    fn shape(
        kind: VectorShapeKind,
        from: (i32, i32),
        to: (i32, i32),
        style: AnnotationStyle,
    ) -> VectorShape {
        from_drag(
            "s",
            kind,
            PointI::new(from.0, from.1),
            PointI::new(to.0, to.1),
            style,
        )
        .unwrap()
    }
    fn draw(shape: &VectorShape) -> RawImage {
        let mut canvas = RawImage::new(96, 72, [255, 255, 255, 255].repeat(96 * 72)).unwrap();
        rasterize_vector(&mut canvas, shape).unwrap();
        canvas
    }
    fn pink(image: &RawImage, x: usize, y: usize) -> bool {
        image.rgba()[(y * 96 + x) * 4 + 1] < 150
    }
    fn arrow() -> VectorShapeKind {
        VectorShapeKind::Arrow {
            head_size: 14,
            curved: false,
        }
    }
    fn rectangle() -> VectorShapeKind {
        VectorShapeKind::Rectangle { corner_radius: 0 }
    }
    fn bent() -> VectorShape {
        // `from_drag` makes straight shapes; the bend is added afterwards.
        VectorShape {
            kind: VectorShapeKind::Arrow {
                head_size: 14,
                curved: true,
            },
            control: Some(PointI::new(48, 4)),
            ..shape(arrow(), (12, 56), (84, 56), outline(4))
        }
    }

    #[test]
    fn a_curve_that_runs_off_the_image_draws_the_part_that_is_on_it() {
        let whole = draw(&bent());
        // The same arrow on a canvas that starts 40 right and 20 down.
        let shift = |point: Option<PointI>| point.map(|p| PointI::new(p.x - 40, p.y - 20));
        let original = bent();
        let moved = VectorShape {
            bounds: crate::geometry::RectI {
                x: original.bounds.x - 40,
                y: original.bounds.y - 20,
                ..original.bounds
            },
            control: shift(original.control),
            drag_start: shift(original.drag_start),
            drag_end: shift(original.drag_end),
            ..original
        };
        let mut part = RawImage::new(56, 52, [255, 255, 255, 255].repeat(56 * 52)).unwrap();
        rasterize_vector(&mut part, &moved).unwrap();
        for y in 0..52 {
            let seen = &part.rgba()[y * 56 * 4..(y + 1) * 56 * 4];
            let expected = &whole.rgba()[((y + 20) * 96 + 40) * 4..(y + 21) * 96 * 4];
            assert_eq!(seen, expected, "row {y}");
        }
    }

    #[test]
    fn a_box_turns_about_its_middle() {
        let mut bar = shape(rectangle(), (18, 30), (78, 42), solid());
        bar.rotation_degrees = 90;
        let image = draw(&bar);
        assert!(pink(&image, 48, 10) && pink(&image, 48, 62));
        assert!(!pink(&image, 22, 36) && !pink(&image, 74, 36));
    }

    #[test]
    fn an_ellipse_turns_clockwise() {
        let mut oval = shape(VectorShapeKind::Ellipse, (18, 30), (78, 42), outline(3));
        oval.rotation_degrees = 45;
        let image = draw(&oval);
        // The long axis now runs from top left to bottom right.
        assert!(pink(&image, 69, 57) && pink(&image, 27, 15));
        assert!(!pink(&image, 69, 15) && !pink(&image, 27, 57));
    }

    #[test]
    fn only_boxes_and_ellipses_carry_a_rotation() {
        let mut line = shape(VectorShapeKind::Line, (10, 10), (60, 10), outline(3));
        line.rotation_degrees = 30;
        let mut canvas = RawImage::new(96, 72, vec![0; 96 * 72 * 4]).unwrap();
        assert!(rasterize_vector(&mut canvas, &line).is_err());
    }

    #[test]
    fn a_curved_arrow_bends_towards_its_control_point() {
        let image = draw(&bent());
        // Half way along, the curve is half way to the control point.
        assert!(pink(&image, 48, 30));
        assert!(!pink(&image, 48, 56));
    }

    #[test]
    fn a_curved_arrow_needs_its_control_point() {
        let mut lost = bent();
        lost.control = None;
        let mut canvas = RawImage::new(96, 72, vec![0; 96 * 72 * 4]).unwrap();
        assert!(rasterize_vector(&mut canvas, &lost).is_err());
    }

    #[test]
    fn a_double_arrow_has_a_head_at_each_end() {
        let mut both = shape(arrow(), (20, 36), (76, 36), outline(3));
        assert!(!pink(&draw(&both), 34, 25));
        both.arrow_style = ArrowStyle::Double;
        let image = draw(&both);
        assert!(pink(&image, 34, 25) && pink(&image, 62, 25));
    }

    #[test]
    fn a_tapered_arrow_widens_towards_its_head() {
        let mut wedge = shape(arrow(), (10, 36), (86, 36), outline(12));
        wedge.arrow_style = ArrowStyle::Tapered;
        let image = draw(&wedge);
        let thick = |x: usize| (0..72).filter(|&y| pink(&image, x, y)).count();
        assert!(thick(14) < thick(60), "{} {}", thick(14), thick(60));
        assert!(pink(&image, 80, 36));
    }

    #[test]
    fn a_shadow_darkens_below_the_shape_and_leaves_the_shape_alone() {
        let plain = shape(rectangle(), (20, 16), (70, 44), solid());
        let shadowed = VectorShape {
            shadow: true,
            ..plain.clone()
        };
        let (before, after) = (draw(&plain), draw(&shadowed));
        let below = (47 * 96 + 45) * 4;
        assert_eq!(before.rgba()[below], 255);
        assert!(after.rgba()[below] < 245);
        let middle = (30 * 96 + 45) * 4;
        assert_eq!(
            before.rgba()[middle..middle + 4],
            after.rgba()[middle..middle + 4]
        );
    }

    /// Every shape and style, against a committed picture of it. Set
    /// `OWL_BLESS=1` to record them again, then look at each one.
    #[test]
    fn golden_images_of_each_shape_and_style() {
        let turned = |mut shape: VectorShape| {
            shape.rotation_degrees = 30;
            shape
        };
        let styled = |style: ArrowStyle| VectorShape {
            arrow_style: style,
            ..shape(arrow(), (12, 58), (84, 14), outline(6))
        };
        let cases = [
            ("box", shape(rectangle(), (12, 12), (84, 60), outline(4))),
            (
                "box_rounded",
                shape(
                    VectorShapeKind::Rectangle { corner_radius: 8 },
                    (12, 12),
                    (84, 60),
                    outline(4),
                ),
            ),
            (
                "box_rotated",
                turned(shape(rectangle(), (20, 22), (76, 50), outline(4))),
            ),
            (
                "box_filled",
                shape(rectangle(), (12, 12), (84, 60), solid()),
            ),
            (
                "box_shadow",
                VectorShape {
                    shadow: true,
                    ..shape(rectangle(), (14, 12), (80, 54), outline(6))
                },
            ),
            (
                "box_half_opacity",
                shape(
                    rectangle(),
                    (12, 12),
                    (84, 60),
                    AnnotationStyle {
                        opacity: 50,
                        ..outline(8)
                    },
                ),
            ),
            (
                "ellipse",
                shape(VectorShapeKind::Ellipse, (12, 12), (84, 60), outline(4)),
            ),
            (
                "ellipse_rotated",
                turned(shape(
                    VectorShapeKind::Ellipse,
                    (16, 22),
                    (80, 50),
                    outline(4),
                )),
            ),
            (
                "line",
                shape(VectorShapeKind::Line, (12, 58), (84, 14), outline(4)),
            ),
            ("arrow", styled(ArrowStyle::Single)),
            ("arrow_double", styled(ArrowStyle::Double)),
            ("arrow_tapered", styled(ArrowStyle::Tapered)),
            ("arrow_curved", bent()),
            (
                "arrow_shadow",
                VectorShape {
                    shadow: true,
                    ..styled(ArrowStyle::Single)
                },
            ),
        ];
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
        let bless = std::env::var_os("OWL_BLESS").is_some();
        for (name, shape) in cases {
            let image = draw(&shape);
            let path = folder.join(format!("{name}.png"));
            if bless {
                let mut options = EncodeOptions::new(OutputFormat::Png);
                options.max_thumbnail_edge = 0;
                std::fs::create_dir_all(&folder).unwrap();
                std::fs::write(&path, encode_still(&image, &options).unwrap().bytes).unwrap();
                continue;
            }
            let bytes =
                std::fs::read(&path).unwrap_or_else(|_| panic!("no golden image for {name}"));
            let golden = decode_still(&bytes, OutputFormat::Png, 96 * 72).unwrap();
            // A step or two of rounding may differ between machines.
            let off = golden
                .rgba
                .iter()
                .zip(image.rgba())
                .filter(|(a, b)| a.abs_diff(**b) > 2)
                .count();
            assert_eq!(off, 0, "{name} no longer matches its golden image");
        }
    }
}
