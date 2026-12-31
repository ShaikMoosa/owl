//! Pixel composition for backgrounds, vector marks and collage cells.
use crate::background_style::{BackgroundPaint, BackgroundStyle};
use crate::codec::RawImage;
use crate::collage::CollageLayout;
use crate::color_style::RgbaColor;
use crate::geometry::RectI;
use crate::vector_shapes::{VectorShape, VectorShapeKind};

fn rgba(c: RgbaColor) -> [u8; 4] {
    [c.r, c.g, c.b, c.a]
}
fn mix(a: RgbaColor, b: RgbaColor, t: f32) -> [u8; 4] {
    let t = t.clamp(0.0, 1.0);
    [
        (a.r as f32 + (b.r as f32 - a.r as f32) * t) as u8,
        (a.g as f32 + (b.g as f32 - a.g as f32) * t) as u8,
        (a.b as f32 + (b.b as f32 - a.b as f32) * t) as u8,
        (a.a as f32 + (b.a as f32 - a.a as f32) * t) as u8,
    ]
}
fn blend_over(dst: &mut [u8], src: &[u8; 4]) {
    let sa = f32::from(src[3]) / 255.0;
    let da = f32::from(dst[3]) / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= f32::EPSILON {
        dst.fill(0);
        return;
    }
    for channel in 0..3 {
        let value =
            (f32::from(src[channel]) * sa + f32::from(dst[channel]) * da * (1.0 - sa)) / out_a;
        dst[channel] = value.round().clamp(0.0, 255.0) as u8;
    }
    dst[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}
fn rounded_contains(px: f32, py: f32, width: i32, height: i32, radius: i32) -> bool {
    if px < 0.0 || py < 0.0 || px >= width as f32 || py >= height as f32 {
        return false;
    }
    let radius = radius.max(0).min(width / 2).min(height / 2) as f32;
    if radius <= 0.0 {
        return true;
    }
    let w = width as f32;
    let h = height as f32;
    let center = if px < radius && py < radius {
        Some((radius, radius))
    } else if px > w - radius && py < radius {
        Some((w - radius, radius))
    } else if px < radius && py > h - radius {
        Some((radius, h - radius))
    } else if px > w - radius && py > h - radius {
        Some((w - radius, h - radius))
    } else {
        None
    };
    match center {
        Some((cx, cy)) => (px - cx).powi(2) + (py - cy).powi(2) <= radius * radius,
        None => true,
    }
}
fn blur_mask(mask: Vec<u8>, width: usize, height: usize, radius: usize) -> Vec<u8> {
    let radius = radius.clamp(1, 32);
    let denominator = (radius * 2 + 1) as u64;
    let mut horizontal = vec![0u8; mask.len()];
    let mut prefix = vec![0u64; width + 1];
    for y in 0..height {
        prefix[0] = 0;
        for x in 0..width {
            prefix[x + 1] = prefix[x] + u64::from(mask[y * width + x]);
        }
        for x in 0..width {
            let lo = x.saturating_sub(radius);
            let hi = (x + radius + 1).min(width);
            horizontal[y * width + x] = ((prefix[hi] - prefix[lo]) / denominator) as u8;
        }
    }
    let mut blurred = mask;
    let mut column = vec![0u64; height + 1];
    for x in 0..width {
        column[0] = 0;
        for y in 0..height {
            column[y + 1] = column[y] + u64::from(horizontal[y * width + x]);
        }
        for y in 0..height {
            let lo = y.saturating_sub(radius);
            let hi = (y + radius + 1).min(height);
            blurred[y * width + x] = ((column[hi] - column[lo]) / denominator) as u8;
        }
    }
    blurred
}
fn shadow_mask(width: usize, height: usize, rect: RectI, corner_radius: i32) -> Vec<u8> {
    let mut mask = vec![0u8; width * height];
    let x0 = rect.x;
    let y0 = rect.y + 12;
    if rect.width <= 0 || rect.height <= 0 {
        return mask;
    }
    let start_y = y0.max(0);
    let end_y = y0.saturating_add(rect.height).min(height as i32);
    let start_x = x0.max(0);
    let end_x = x0.saturating_add(rect.width).min(width as i32);
    for y in start_y..end_y {
        for x in start_x..end_x {
            if rounded_contains(
                (x - x0) as f32 + 0.5,
                (y - y0) as f32 + 0.5,
                rect.width,
                rect.height,
                corner_radius,
            ) {
                mask[y as usize * width + x as usize] = 255;
            }
        }
    }
    blur_mask(mask, width, height, 10)
}

struct BlurredBackdrop {
    width: usize,
    height: usize,
    /// Area-averaged premultiplied RGB (0..=255) and alpha (0..=1).
    pixels: Vec<[f32; 4]>,
}
fn blurred_backdrop(
    source: &RawImage,
    width: usize,
    height: usize,
    radius: u32,
) -> BlurredBackdrop {
    let src_w = source.width() as usize;
    let src_h = source.height() as usize;
    let factor = radius.clamp(4, 64) as usize;
    let reduced_w = (width / factor).max(1).min(src_w);
    let reduced_h = (height / factor).max(1).min(src_h);
    let mut pixels = Vec::with_capacity(reduced_w * reduced_h);
    let rgba = source.rgba();
    for reduced_y in 0..reduced_h {
        let y0 = reduced_y * src_h / reduced_h;
        let y1 = ((reduced_y + 1) * src_h)
            .div_ceil(reduced_h)
            .min(src_h)
            .max(y0 + 1);
        for reduced_x in 0..reduced_w {
            let x0 = reduced_x * src_w / reduced_w;
            let x1 = ((reduced_x + 1) * src_w)
                .div_ceil(reduced_w)
                .min(src_w)
                .max(x0 + 1);
            let mut sums = [0f32; 4];
            for y in y0..y1 {
                for x in x0..x1 {
                    let index = (y * src_w + x) * 4;
                    let alpha = f32::from(rgba[index + 3]) / 255.0;
                    sums[0] += f32::from(rgba[index]) * alpha;
                    sums[1] += f32::from(rgba[index + 1]) * alpha;
                    sums[2] += f32::from(rgba[index + 2]) * alpha;
                    sums[3] += alpha;
                }
            }
            let count = ((x1 - x0) * (y1 - y0)) as f32;
            pixels.push([
                sums[0] / count,
                sums[1] / count,
                sums[2] / count,
                sums[3] / count,
            ]);
        }
    }
    BlurredBackdrop {
        width: reduced_w,
        height: reduced_h,
        pixels,
    }
}
fn sample_blurred(
    backdrop: &BlurredBackdrop,
    x: usize,
    y: usize,
    width: usize,
    height: usize,
) -> [u8; 4] {
    let u = (((x as f32 + 0.5) / width as f32) * backdrop.width as f32 - 0.5)
        .clamp(0.0, (backdrop.width - 1) as f32);
    let v = (((y as f32 + 0.5) / height as f32) * backdrop.height as f32 - 0.5)
        .clamp(0.0, (backdrop.height - 1) as f32);
    let (x0, y0) = (u.floor() as usize, v.floor() as usize);
    let (x1, y1) = (
        (x0 + 1).min(backdrop.width - 1),
        (y0 + 1).min(backdrop.height - 1),
    );
    let (fx, fy) = (u - x0 as f32, v - y0 as f32);
    let mut sample = [0f32; 4];
    for channel in 0..4 {
        let top = backdrop.pixels[y0 * backdrop.width + x0][channel] * (1.0 - fx)
            + backdrop.pixels[y0 * backdrop.width + x1][channel] * fx;
        let bottom = backdrop.pixels[y1 * backdrop.width + x0][channel] * (1.0 - fx)
            + backdrop.pixels[y1 * backdrop.width + x1][channel] * fx;
        sample[channel] = top * (1.0 - fy) + bottom * fy;
    }
    let alpha = sample[3].clamp(0.0, 1.0);
    if alpha <= f32::EPSILON {
        return [0, 0, 0, 0];
    }
    [
        (sample[0] / alpha).round().clamp(0.0, 255.0) as u8,
        (sample[1] / alpha).round().clamp(0.0, 255.0) as u8,
        (sample[2] / alpha).round().clamp(0.0, 255.0) as u8,
        (alpha * 255.0).round() as u8,
    ]
}
fn sample_uploaded(image: &RawImage, x: usize, y: usize, width: usize, height: usize) -> [u8; 4] {
    let image_width = image.width() as f32;
    let image_height = image.height() as f32;
    let u = (((x as f32 + 0.5) / width as f32) * image_width - 0.5)
        .clamp(0.0, (image_width - 1.0).max(0.0));
    let v = (((y as f32 + 0.5) / height as f32) * image_height - 0.5)
        .clamp(0.0, (image_height - 1.0).max(0.0));
    let (x0, y0) = (
        (u.floor() as usize).min(image.width() as usize - 1),
        (v.floor() as usize).min(image.height() as usize - 1),
    );
    let (x1, y1) = (
        (x0 + 1).min(image.width() as usize - 1),
        (y0 + 1).min(image.height() as usize - 1),
    );
    let (fx, fy) = (u - x0 as f32, v - y0 as f32);
    let pixel = |px: usize, py: usize| -> [f32; 4] {
        let index = (py * image.width() as usize + px) * 4;
        let alpha = f32::from(image.rgba()[index + 3]) / 255.0;
        [
            f32::from(image.rgba()[index]) * alpha,
            f32::from(image.rgba()[index + 1]) * alpha,
            f32::from(image.rgba()[index + 2]) * alpha,
            alpha,
        ]
    };
    let top_left = pixel(x0, y0);
    let top_right = pixel(x1, y0);
    let bottom_left = pixel(x0, y1);
    let bottom_right = pixel(x1, y1);
    let mut sample = [0f32; 4];
    for channel in 0..4 {
        let top = top_left[channel] * (1.0 - fx) + top_right[channel] * fx;
        let bottom = bottom_left[channel] * (1.0 - fx) + bottom_right[channel] * fx;
        sample[channel] = top * (1.0 - fy) + bottom * fy;
    }
    let alpha = sample[3].clamp(0.0, 1.0);
    if alpha <= f32::EPSILON {
        return [0, 0, 0, 0];
    }
    [
        (sample[0] / alpha).round().clamp(0.0, 255.0) as u8,
        (sample[1] / alpha).round().clamp(0.0, 255.0) as u8,
        (sample[2] / alpha).round().clamp(0.0, 255.0) as u8,
        (alpha * 255.0).round() as u8,
    ]
}

pub fn render_background(
    source: &RawImage,
    style: &BackgroundStyle,
) -> Result<RawImage, &'static str> {
    render_background_with_uploaded(source, style, None)
}
pub fn render_background_with_uploaded(
    source: &RawImage,
    style: &BackgroundStyle,
    uploaded: Option<&RawImage>,
) -> Result<RawImage, &'static str> {
    if matches!(&style.paint, BackgroundPaint::Wallpaper { .. }) {
        return Err("wallpaper preset rasterization is not implemented");
    }
    if matches!(&style.paint, BackgroundPaint::UploadedBackground) && uploaded.is_none() {
        return Err("an uploaded background image is required for this paint");
    }
    let layout = style.layout(source.width(), source.height())?;
    let (cw, ch) = (layout.canvas_width as usize, layout.canvas_height as usize);
    let blurred = if let BackgroundPaint::BlurredSource { radius } = &style.paint {
        Some(blurred_backdrop(source, cw, ch, *radius))
    } else {
        None
    };
    let mut canvas = vec![0u8; cw * ch * 4];
    for y in 0..ch {
        for x in 0..cw {
            let color = match &style.paint {
                BackgroundPaint::Solid(c) => rgba(*c),
                BackgroundPaint::Gradient {
                    start,
                    end,
                    angle_degrees,
                } => {
                    let radians = f32::from(*angle_degrees).to_radians();
                    let (s, c) = radians.sin_cos();
                    let u = (x as f32 + 0.5) / cw as f32 - 0.5;
                    let v = (y as f32 + 0.5) / ch as f32 - 0.5;
                    let denominator = c.abs() + s.abs();
                    let t = if denominator > f32::EPSILON {
                        0.5 + (u * c + v * s) / denominator
                    } else {
                        0.5
                    };
                    mix(*start, *end, t)
                }
                BackgroundPaint::Wallpaper { .. } => unreachable!("validated above"),
                BackgroundPaint::BlurredSource { .. } => sample_blurred(
                    blurred.as_ref().expect("blurred backdrop prepared"),
                    x,
                    y,
                    cw,
                    ch,
                ),
                BackgroundPaint::UploadedBackground => {
                    sample_uploaded(uploaded.expect("uploaded background checked"), x, y, cw, ch)
                }
            };
            canvas[(y * cw + x) * 4..(y * cw + x) * 4 + 4].copy_from_slice(&color);
        }
    }
    if style.shadow {
        let mask = shadow_mask(cw, ch, layout.source_rect, style.corner_radius as i32);
        for (index, value) in mask.iter().enumerate() {
            if *value == 0 {
                continue;
            }
            let shadow = [0u8, 0, 0, ((u16::from(*value) * 100) / 255) as u8];
            blend_over(&mut canvas[index * 4..index * 4 + 4], &shadow);
        }
    }
    let origin_x = layout.source_rect.x.max(0) as usize;
    let origin_y = layout.source_rect.y.max(0) as usize;
    for sy in 0..source.height() as usize {
        for sx in 0..source.width() as usize {
            if style.corner_radius > 0
                && !rounded_contains(
                    sx as f32 + 0.5,
                    sy as f32 + 0.5,
                    source.width() as i32,
                    source.height() as i32,
                    style.corner_radius as i32,
                )
            {
                continue;
            }
            let (dx, dy) = (origin_x + sx, origin_y + sy);
            if dx >= cw || dy >= ch {
                continue;
            }
            let si = (sy * source.width() as usize + sx) * 4;
            let di = (dy * cw + dx) * 4;
            let src = source.rgba()[si..si + 4]
                .try_into()
                .map_err(|_| "invalid source pixel")?;
            blend_over(&mut canvas[di..di + 4], src);
        }
    }
    RawImage::new(cw as u32, ch as u32, canvas).map_err(|_| "invalid canvas")
}
fn set_px(canvas: &mut RawImage, x: i32, y: i32, color: &[u8; 4]) {
    let (w, h) = (canvas.width() as i32, canvas.height() as i32);
    if x < 0 || y < 0 || x >= w || y >= h {
        return;
    }
    let idx = ((y * w + x) * 4) as usize;
    let data = &mut canvas.rgba_mut()[idx..idx + 4];
    blend_over(data, color);
}
/// Largest coordinate or size a shape may carry, so geometry stays exact.
const MAX_SHAPE_EXTENT: i32 = 100_000;

type Point = (f32, f32);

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

/// Draw a box, ellipse, line or straight arrow with smoothed edges. Each pixel
/// is blended once, so a see-through stroke has one shade where it overlaps.
pub fn rasterize_vector(canvas: &mut RawImage, shape: &VectorShape) -> Result<(), &'static str> {
    if shape.rotation_degrees != 0 {
        return Err("rotated rasterization is not yet supported");
    }
    shape
        .style
        .validate()
        .map_err(|_| "invalid stroke/opacity")?;
    let b = shape.bounds;
    let (start, end) = line_endpoints(shape);
    let extent = -MAX_SHAPE_EXTENT..=MAX_SHAPE_EXTENT;
    if b.width <= 0
        || b.height <= 0
        || ![b.x, b.y, b.width, b.height, start.0, start.1, end.0, end.1]
            .iter()
            .all(|value| extent.contains(value))
    {
        return Err("shape is outside the supported range");
    }
    if matches!(shape.kind, VectorShapeKind::Arrow { curved: true, .. }) {
        return Err("curved arrow rasterization is not implemented");
    }
    let mut stroke = rgba(shape.style.stroke);
    stroke[3] = ((u16::from(stroke[3]) * u16::from(shape.style.opacity)) / 100) as u8;
    let fill = shape.style.fill.map(|color| {
        let mut color = rgba(color);
        color[3] = ((u16::from(color[3]) * u16::from(shape.style.opacity)) / 100) as u8;
        color
    });
    let half = f32::from(shape.style.stroke_width) / 2.0;

    // Pixel (x, y) is the point (x, y); the box spans its first and last pixel.
    let (left, top) = (b.x as f32, b.y as f32);
    let (right, bottom) = ((b.right() - 1) as f32, (b.bottom() - 1) as f32);
    let centre = ((left + right) / 2.0, (top + bottom) / 2.0);
    let radii = (
        ((right - left) / 2.0).max(1.0),
        ((bottom - top) / 2.0).max(1.0),
    );
    let tail = (start.0 as f32, start.1 as f32);
    let tip = (end.0 as f32, end.1 as f32);
    let mut segments: Vec<(Point, Point)> = Vec::new();
    let mut reach = half + 1.0;
    match shape.kind {
        VectorShapeKind::Line => segments.push((tail, tip)),
        VectorShapeKind::Arrow { head_size, .. } => {
            let (dx, dy) = (tip.0 - tail.0, tip.1 - tail.1);
            let length = dx.hypot(dy).max(1.0);
            let (ux, uy) = (dx / length, dy / length);
            let head = f32::from(head_size.max(4));
            let (back_x, back_y) = (tip.0 - ux * head, tip.1 - uy * head);
            let wing = head * 0.8;
            segments.push((tail, tip));
            segments.push((tip, (back_x - uy * wing, back_y + ux * wing)));
            segments.push((tip, (back_x + uy * wing, back_y - ux * wing)));
            reach += head * 1.3;
        }
        _ => {}
    }

    let limit = |value: f32, size: u32| (value as i64).clamp(0, i64::from(size)) as i32;
    let x_from = limit(
        (left.min(tail.0).min(tip.0) - reach).floor(),
        canvas.width(),
    );
    let x_to = limit(
        (right.max(tail.0).max(tip.0) + reach).ceil() + 1.0,
        canvas.width(),
    );
    let y_from = limit(
        (top.min(tail.1).min(tip.1) - reach).floor(),
        canvas.height(),
    );
    let y_to = limit(
        (bottom.max(tail.1).max(tip.1) + reach).ceil() + 1.0,
        canvas.height(),
    );

    for y in y_from..y_to {
        for x in x_from..x_to {
            let p = (x as f32, y as f32);
            let (inside, edge) = match shape.kind {
                VectorShapeKind::Rectangle { corner_radius } => {
                    let (width, height) = ((right - left) / 2.0, (bottom - top) / 2.0);
                    let radius = f32::from(corner_radius).min(width).min(height);
                    let dx = (p.0 - centre.0).abs() - (width - radius);
                    let dy = (p.1 - centre.1).abs() - (height - radius);
                    // Square corners stay sharp: the larger axis distance.
                    let signed = if radius > 0.0 {
                        dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius
                    } else {
                        dx.max(dy)
                    };
                    // A fill takes in the box's first and last pixels whole.
                    (1.0 - signed, signed.abs())
                }
                VectorShapeKind::Ellipse => {
                    let signed = ellipse_distance(p, centre, radii);
                    (0.5 - signed, signed.abs())
                }
                _ => (
                    0.0,
                    segments
                        .iter()
                        .map(|&(a, z)| segment_distance(p, a, z))
                        .fold(f32::MAX, f32::min),
                ),
            };
            if let Some(color) = fill {
                cover(canvas, x, y, color, inside);
            }
            cover(canvas, x, y, stroke, half + 0.5 - edge);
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
pub fn render_collage(
    images: &[RawImage],
    layout: &CollageLayout,
    background: RgbaColor,
    _gap: i32,
) -> Result<RawImage, &'static str> {
    if images.len() != layout.cells.len() {
        return Err("image count must match layout cells");
    }
    if layout.width <= 0 || layout.height <= 0 {
        return Err("invalid collage canvas dimensions");
    }
    let (w, h) = (layout.width as u32, layout.height as u32);
    if u64::from(w) * u64::from(h) > crate::background_style::MAX_COMPOSITE_PIXELS {
        return Err("collage exceeds the output pixel budget");
    }
    let mut canvas =
        RawImage::new(w, h, vec![0; w as usize * h as usize * 4]).map_err(|_| "invalid canvas")?;
    for px in canvas.rgba_mut().chunks_exact_mut(4) {
        px.copy_from_slice(&rgba(background));
    }
    for (image, cell) in images.iter().zip(&layout.cells) {
        if cell.width <= 0 || cell.height <= 0 {
            return Err("invalid collage cell");
        }
        let resized = image::imageops::resize(
            &image::RgbaImage::from_raw(image.width(), image.height(), image.rgba().to_vec())
                .ok_or("invalid source")?,
            cell.width as u32,
            cell.height as u32,
            image::imageops::FilterType::Lanczos3,
        );
        for y in 0..cell.height {
            for x in 0..cell.width {
                let i = ((y * cell.width + x) * 4) as usize;
                set_px(
                    &mut canvas,
                    cell.x + x,
                    cell.y + y,
                    &[
                        resized.as_raw()[i],
                        resized.as_raw()[i + 1],
                        resized.as_raw()[i + 2],
                        resized.as_raw()[i + 3],
                    ],
                );
            }
        }
    }
    Ok(canvas)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::color_style::AnnotationStyle;
    use crate::geometry::{PointI, RectI};
    use crate::vector_shapes::from_drag;
    fn raw(w: u32, h: u32, c: [u8; 4]) -> RawImage {
        RawImage::new(
            w,
            h,
            c.iter()
                .copied()
                .cycle()
                .take((w * h * 4) as usize)
                .collect(),
        )
        .unwrap()
    }
    #[test]
    fn solid_background_centers_source_and_keeps_pixels() {
        let src = raw(2, 1, [255, 0, 0, 255]);
        let style = BackgroundStyle {
            paint: BackgroundPaint::Solid(RgbaColor {
                r: 10,
                g: 20,
                b: 30,
                a: 255,
            }),
            padding: 1,
            ..Default::default()
        };
        let out = render_background(&src, &style).unwrap();
        assert_eq!((out.width(), out.height()), (4, 3));
        assert_eq!(&out.rgba()[0..4], &[10, 20, 30, 255]);
        assert_eq!(&out.rgba()[20..24], &[255, 0, 0, 255]);
        let mut grad = style.clone();
        grad.paint = BackgroundPaint::Gradient {
            start: RgbaColor {
                r: 0,
                g: 0,
                b: 0,
                a: 255,
            },
            end: RgbaColor {
                r: 100,
                g: 100,
                b: 100,
                a: 255,
            },
            angle_degrees: 90,
        };
        grad.padding = 2;
        let g = render_background(&src, &grad).unwrap();
        assert_ne!(g.rgba()[0], g.rgba()[g.rgba().len() - 4]);
    }
    #[test]
    fn rectangle_rasterizes_fill_and_stroke_and_rotated_rejected() {
        let mut canvas = raw(24, 20, [0, 0, 0, 255]);
        let style = AnnotationStyle {
            stroke: RgbaColor {
                r: 255,
                g: 255,
                b: 255,
                a: 255,
            },
            fill: Some(RgbaColor {
                r: 255,
                g: 0,
                b: 0,
                a: 255,
            }),
            stroke_width: 1,
            opacity: 100,
        };
        let shape = from_drag(
            "r",
            VectorShapeKind::Rectangle { corner_radius: 0 },
            PointI::new(2, 2),
            PointI::new(11, 9),
            style.clone(),
        )
        .unwrap();
        rasterize_vector(&mut canvas, &shape).unwrap();
        let px = |x: usize, y: usize, c: &RawImage| {
            let i = (y * 24 + x) * 4;
            [c.rgba()[i], c.rgba()[i + 1], c.rgba()[i + 2]]
        };
        assert_eq!(px(2, 2, &canvas), [255, 255, 255]);
        assert_eq!(px(5, 5, &canvas), [255, 0, 0]);
        assert_eq!(px(0, 0, &canvas), [0, 0, 0]);
        let line = from_drag(
            "l",
            VectorShapeKind::Line,
            PointI::new(1, 1),
            PointI::new(10, 1),
            style,
        )
        .unwrap();
        let mut c2 = raw(12, 3, [0, 0, 0, 255]);
        rasterize_vector(&mut c2, &line).unwrap();
        assert!(c2.rgba().chunks_exact(4).any(|p| p[0] == 255));
        let rot = VectorShape {
            rotation_degrees: 30,
            ..shape
        };
        assert!(rasterize_vector(&mut canvas, &rot).is_err());
        let _ = RectI::new(0, 0, 1, 1);
    }
    fn white_stroke(width: u16, opacity: u8) -> AnnotationStyle {
        AnnotationStyle {
            stroke: RgbaColor {
                r: 255,
                g: 255,
                b: 255,
                a: 255,
            },
            fill: None,
            stroke_width: width,
            opacity,
        }
    }
    fn red_at(img: &RawImage, x: usize, y: usize) -> u8 {
        img.rgba()[(y * img.width() as usize + x) * 4]
    }
    fn drawn(kind: VectorShapeKind, to: (i32, i32), style: AnnotationStyle) -> RawImage {
        let shape = from_drag(
            "s",
            kind,
            PointI::new(10, 10),
            PointI::new(to.0, to.1),
            style,
        )
        .unwrap();
        let mut canvas = raw(64, 64, [0, 0, 0, 255]);
        rasterize_vector(&mut canvas, &shape).unwrap();
        canvas
    }
    #[test]
    fn slanted_edges_are_smoothed() {
        let canvas = drawn(VectorShapeKind::Line, (50, 27), white_stroke(3, 100));
        assert!(
            canvas
                .rgba()
                .chunks_exact(4)
                .any(|p| p[0] > 0 && p[0] < 255)
        );
    }
    #[test]
    fn a_see_through_arrow_is_the_same_shade_where_its_strokes_overlap() {
        let arrow = VectorShapeKind::Arrow {
            head_size: 12,
            curved: false,
        };
        let canvas = drawn(arrow, (50, 40), white_stroke(6, 50));
        assert_eq!(canvas.rgba().chunks_exact(4).map(|p| p[0]).max(), Some(127));
    }
    #[test]
    fn strokes_wider_than_sixteen_pixels_keep_their_width() {
        let canvas = drawn(VectorShapeKind::Line, (50, 10), white_stroke(40, 100));
        assert_eq!(red_at(&canvas, 30, 28), 255);
    }
    #[test]
    fn a_shape_from_outside_the_app_is_checked_before_drawing() {
        let shape = from_drag(
            "s",
            VectorShapeKind::Line,
            PointI::new(0, 0),
            PointI::new(5, 5),
            white_stroke(2, 100),
        )
        .unwrap();
        let mut canvas = raw(8, 8, [0, 0, 0, 255]);
        let huge = VectorShape {
            bounds: RectI::new(0, 0, i32::MAX, i32::MAX),
            ..shape.clone()
        };
        assert!(rasterize_vector(&mut canvas, &huge).is_err());
        let no_width = VectorShape {
            style: white_stroke(0, 100),
            ..shape
        };
        assert!(rasterize_vector(&mut canvas, &no_width).is_err());
    }
    #[test]
    fn a_rounded_box_leaves_its_corners_clear() {
        let canvas = drawn(
            VectorShapeKind::Rectangle { corner_radius: 12 },
            (50, 50),
            white_stroke(2, 100),
        );
        assert_eq!(red_at(&canvas, 10, 10), 0);
        assert_eq!(red_at(&canvas, 30, 10), 255);
        assert_eq!(red_at(&canvas, 10, 30), 255);
    }
    #[test]
    fn a_filled_box_covers_exactly_its_pixels_in_one_shade() {
        let mut style = white_stroke(1, 50);
        style.fill = Some(style.stroke);
        style.stroke.a = 0;
        let canvas = drawn(
            VectorShapeKind::Rectangle { corner_radius: 0 },
            (19, 14),
            style,
        );
        let shades: Vec<u8> = canvas
            .rgba()
            .chunks_exact(4)
            .map(|p| p[0])
            .filter(|&red| red > 0)
            .collect();
        assert_eq!(shades, vec![127; 10 * 5]);
    }
    #[test]
    fn arrow_head_wings_are_broad() {
        let arrow = VectorShapeKind::Arrow {
            head_size: 20,
            curved: false,
        };
        let canvas = drawn(arrow, (50, 10), white_stroke(2, 100));
        assert_eq!(red_at(&canvas, 30, 26), 255);
        assert_eq!(red_at(&canvas, 30, 4), 0);
    }
    #[test]
    fn collage_fills_each_cell_with_its_image() {
        let layout = crate::collage::grid_layout(2, 50, 20, 2, 2).unwrap();
        let a = raw(4, 4, [255, 0, 0, 255]);
        let b = raw(4, 4, [0, 0, 255, 255]);
        let out = render_collage(
            &[a, b],
            &layout,
            RgbaColor {
                r: 0,
                g: 0,
                b: 0,
                a: 255,
            },
            2,
        )
        .unwrap();
        assert_eq!((out.width(), out.height()), (50, 20));
        let cell = &layout.cells[0];
        let idx = ((cell.y as u32 * out.width() + cell.x as u32) * 4) as usize;
        assert_eq!(&out.rgba()[idx..idx + 3], &[255, 0, 0]);
        let c2 = &layout.cells[1];
        let idx2 = ((c2.y as u32 * out.width() + c2.x as u32) * 4) as usize;
        assert_eq!(&out.rgba()[idx2..idx2 + 3], &[0, 0, 255]);
    }
    #[test]
    fn alpha_blending_uses_source_over_and_never_forces_destination_opaque() {
        let background = RgbaColor {
            r: 10,
            g: 20,
            b: 30,
            a: 128,
        };
        let transparent = RawImage::new(1, 1, vec![0, 0, 0, 0]).unwrap();
        let style = BackgroundStyle {
            paint: BackgroundPaint::Solid(background),
            padding: 1,
            ..Default::default()
        };
        let out = render_background(&transparent, &style).unwrap();
        assert_eq!(out.rgba(), &[10, 20, 30, 128].repeat(9));
        let half_red = RawImage::new(1, 1, vec![255, 0, 0, 128]).unwrap();
        let blended = render_background(&half_red, &style).unwrap();
        let center = &blended.rgba()[16..20];
        assert_eq!(center[3], 192);
        assert!(center[0] > 170 && center[1] < 30 && center[2] > 5);
    }
    #[test]
    fn gradients_work_in_all_quadrants_and_unsupported_paint_is_rejected() {
        let src = raw(1, 1, [1, 2, 3, 255]);
        let style = BackgroundStyle {
            paint: BackgroundPaint::Gradient {
                start: RgbaColor {
                    r: 0,
                    g: 0,
                    b: 0,
                    a: 255,
                },
                end: RgbaColor {
                    r: 200,
                    g: 200,
                    b: 200,
                    a: 255,
                },
                angle_degrees: 180,
            },
            padding: 1,
            ..Default::default()
        };
        let out = render_background(&src, &style).unwrap();
        assert!(out.rgba()[0] > out.rgba()[8]);
        let mut wallpaper = style.clone();
        wallpaper.paint = BackgroundPaint::Wallpaper {
            preset: "paper".into(),
        };
        assert!(render_background(&src, &wallpaper).is_err());
        assert!(
            render_background(
                &src,
                &BackgroundStyle {
                    shadow: true,
                    ..style.clone()
                }
            )
            .is_ok()
        );
    }
    #[test]
    fn shadow_and_rounded_corners_render_without_touching_the_source() {
        let source = raw(8, 8, [255, 0, 0, 255]);
        let baseline = BackgroundStyle {
            paint: BackgroundPaint::Solid(RgbaColor {
                r: 255,
                g: 255,
                b: 255,
                a: 255,
            }),
            padding: 10,
            ..Default::default()
        };
        let rounded = BackgroundStyle {
            corner_radius: 4,
            ..baseline.clone()
        };
        let out = render_background(&source, &rounded).unwrap();
        let pixel = |image: &RawImage, x: usize, y: usize| {
            let index = (y * image.width() as usize + x) * 4;
            [
                image.rgba()[index],
                image.rgba()[index + 1],
                image.rgba()[index + 2],
            ]
        };
        assert_eq!(pixel(&out, 10, 10), [255, 255, 255]);
        assert_eq!(pixel(&out, 14, 14), [255, 0, 0]);
        let without_shadow = render_background(&source, &baseline).unwrap();
        let shadowed = render_background(
            &source,
            &BackgroundStyle {
                shadow: true,
                corner_radius: 4,
                ..baseline
            },
        )
        .unwrap();
        assert_eq!(pixel(&without_shadow, 14, 21), [255, 255, 255]);
        assert!(pixel(&shadowed, 14, 21)[0] < 255);
        assert_eq!(source.rgba(), raw(8, 8, [255, 0, 0, 255]).rgba());
    }
    #[test]
    fn blurred_source_backdrop_fills_padding_and_keeps_center_source_sharp() {
        let mut pixels = Vec::new();
        for _y in 0..8 {
            for x in 0..16 {
                let value = if x < 8 { 0 } else { 255 };
                pixels.extend_from_slice(&[value, value, value, 255]);
            }
        }
        let source = RawImage::new(16, 8, pixels.clone()).unwrap();
        let style = BackgroundStyle {
            paint: BackgroundPaint::BlurredSource { radius: 8 },
            padding: 8,
            ..Default::default()
        };
        let out = render_background(&source, &style).unwrap();
        assert_eq!((out.width(), out.height()), (32, 24));
        let left = (12 * 32) * 4;
        let right = (12 * 32 + 31) * 4;
        assert!(out.rgba()[left] < out.rgba()[right]);
        assert_eq!(out.rgba()[left + 3], 255);
        assert_eq!(out.rgba()[right + 3], 255);
        let center = (8 * 32 + 16) * 4;
        assert_eq!(&out.rgba()[center..center + 4], &[255, 255, 255, 255]);
        assert_eq!(source.rgba(), pixels.as_slice());
    }
    #[test]
    fn blurred_backdrop_premultiplies_alpha_so_hidden_rgb_cannot_bleed() {
        let mut pixels = Vec::new();
        for _y in 0..4 {
            for x in 0..4 {
                if x < 2 {
                    pixels.extend_from_slice(&[255, 0, 0, 0]);
                } else {
                    pixels.extend_from_slice(&[0, 0, 255, 255]);
                }
            }
        }
        let source = RawImage::new(4, 4, pixels).unwrap();
        let style = BackgroundStyle {
            paint: BackgroundPaint::BlurredSource { radius: 4 },
            padding: 8,
            ..Default::default()
        };
        let out = render_background(&source, &style).unwrap();
        let left_padding = (10 * out.width() as usize) * 4;
        assert_eq!(
            out.rgba()[left_padding],
            0,
            "hidden transparent red must not bleed"
        );
        assert_eq!(out.rgba()[left_padding + 3], 0);
        let right_padding = (10 * out.width() as usize + out.width() as usize - 1) * 4;
        assert_eq!(
            out.rgba()[right_padding],
            0,
            "no red halo around opaque blue"
        );
        assert!(out.rgba()[right_padding + 2] > 0);
        assert!(out.rgba()[right_padding + 3] > 0);
    }
    #[test]
    fn uploaded_background_fills_canvas_and_source_stays_on_top() {
        let source = raw(2, 2, [255, 0, 0, 255]);
        let uploaded = raw(2, 2, [0, 0, 255, 255]);
        let style = BackgroundStyle {
            paint: BackgroundPaint::UploadedBackground,
            padding: 1,
            ..Default::default()
        };
        assert!(render_background(&source, &style).is_err());
        let out = render_background_with_uploaded(&source, &style, Some(&uploaded)).unwrap();
        assert_eq!((out.width(), out.height()), (4, 4));
        assert_eq!(&out.rgba()[0..4], &[0, 0, 255, 255]);
        assert_eq!(&out.rgba()[(5 * 4)..(5 * 4 + 4)], &[255, 0, 0, 255]);
        assert_eq!(uploaded.rgba(), raw(2, 2, [0, 0, 255, 255]).rgba());
    }
    #[test]
    fn arrow_preserves_drag_direction_ellipse_strokes_and_opacity_is_honored() {
        let mut style = AnnotationStyle {
            stroke: RgbaColor {
                r: 255,
                g: 255,
                b: 255,
                a: 255,
            },
            fill: None,
            stroke_width: 1,
            opacity: 100,
        };
        let arrow = from_drag(
            "arrow",
            VectorShapeKind::Arrow {
                head_size: 5,
                curved: false,
            },
            PointI::new(2, 2),
            PointI::new(15, 8),
            style.clone(),
        )
        .unwrap();
        let mut canvas = raw(20, 12, [0, 0, 0, 255]);
        rasterize_vector(&mut canvas, &arrow).unwrap();
        let at =
            |img: &RawImage, x: usize, y: usize| img.rgba()[(y * img.width() as usize + x) * 4];
        assert_eq!(at(&canvas, 2, 2), 255);
        assert_eq!(at(&canvas, 2, 9), 0);
        style.stroke_width = 2;
        let ellipse = from_drag(
            "oval",
            VectorShapeKind::Ellipse,
            PointI::new(2, 1),
            PointI::new(19, 10),
            style.clone(),
        )
        .unwrap();
        let mut canvas = raw(22, 12, [0, 0, 0, 255]);
        rasterize_vector(&mut canvas, &ellipse).unwrap();
        assert!(canvas.rgba().chunks_exact(4).any(|p| p[0] == 255));
        assert_eq!(at(&canvas, 2, 1), 0);
        style.opacity = 0;
        let invisible = from_drag(
            "invisible",
            VectorShapeKind::Rectangle { corner_radius: 0 },
            PointI::new(2, 2),
            PointI::new(10, 9),
            style,
        )
        .unwrap();
        let before = canvas.rgba().to_vec();
        rasterize_vector(&mut canvas, &invisible).unwrap();
        assert_eq!(canvas.rgba(), before.as_slice());
    }
}
