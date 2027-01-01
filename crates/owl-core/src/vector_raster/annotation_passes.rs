//! The marks that work on the capture's own pixels, and the order everything is
//! drawn in: redactions, then highlights, then spotlight dimming, then the
//! rest as layered.
use super::rasterize_vector;
use crate::codec::{OutputFormat, RawImage, decode_still};
use crate::image_compose::{rgba, set_px};
use crate::vector_shapes::{RedactionMode, VectorShape, VectorShapeKind};

/// Largest text bitmap, in pixels and in bytes.
const MAX_BITMAP_PIXELS: u64 = 16_000_000;
const MAX_BITMAP_BYTES: usize = 8 * 1024 * 1024;

/// Draw `shapes`, bottom-most first, in the order the editor shows them.
pub fn draw_annotations(canvas: &mut RawImage, shapes: &[VectorShape]) -> Result<(), &'static str> {
    let stage = |shape: &VectorShape| match shape.kind {
        VectorShapeKind::Redaction { .. } => 0,
        VectorShapeKind::Highlight => 1,
        VectorShapeKind::Spotlight { .. } => 2,
        _ => 3,
    };
    for wanted in [0, 1] {
        for shape in shapes.iter().filter(|shape| stage(shape) == wanted) {
            rasterize_vector(canvas, shape)?;
        }
    }
    let spotlights: Vec<&VectorShape> = shapes.iter().filter(|shape| stage(shape) == 2).collect();
    spotlight(canvas, &spotlights)?;
    for shape in shapes.iter().filter(|shape| stage(shape) == 3) {
        rasterize_vector(canvas, shape)?;
    }
    Ok(())
}

/// Paint one of this module's marks. `false` means `shape` is not one of them.
pub(super) fn paint(canvas: &mut RawImage, shape: &VectorShape) -> Result<bool, &'static str> {
    match &shape.kind {
        VectorShapeKind::Redaction { mode, strength } => redact(canvas, shape, *mode, *strength),
        VectorShapeKind::Highlight => highlight(canvas, shape),
        VectorShapeKind::Spotlight { .. } => spotlight(canvas, &[shape])?,
        VectorShapeKind::Bitmap { png } => bitmap(canvas, shape, png)?,
        _ => return Ok(false),
    }
    Ok(true)
}

/// The columns and rows of the capture that `shape` covers.
fn covered(canvas: &RawImage, shape: &VectorShape) -> (u32, u32, u32, u32) {
    let b = shape.bounds;
    let limit = |value: i32, size: u32| i64::from(value).clamp(0, i64::from(size)) as u32;
    (
        limit(b.x, canvas.width()),
        limit(b.y, canvas.height()),
        limit(b.right(), canvas.width()),
        limit(b.bottom(), canvas.height()),
    )
}

/// The width of one mosaic cell. `src/lib/redaction.ts` draws the same cells.
fn cell_size(mode: RedactionMode, strength: u8) -> u32 {
    let cell = 6 + u32::from(strength) * 12 / 100;
    if mode == RedactionMode::Blur {
        cell * 2
    } else {
        cell
    }
}

/// The grey of one cell, from its place only: what is covered is never read.
/// The pattern repeats every 16 cells.
fn cell_grey(column: u32, row: u32) -> u8 {
    let mut hash = (column % 16).wrapping_mul(73_856_093) ^ (row % 16).wrapping_mul(19_349_663);
    hash = (hash ^ (hash >> 13)).wrapping_mul(1_274_126_177);
    hash ^= hash >> 16;
    105 + (hash % 128) as u8
}

fn redact(canvas: &mut RawImage, shape: &VectorShape, mode: RedactionMode, strength: u8) {
    let (x_from, y_from, x_to, y_to) = covered(canvas, shape);
    let cell = cell_size(mode, strength);
    // Cells are counted from the shape's own corner, even off the capture.
    let (left, top) = (shape.bounds.x, shape.bounds.y);
    for y in y_from..y_to {
        for x in x_from..x_to {
            let (dx, dy) = ((x as i32 - left) as u32, (y as i32 - top) as u32);
            let grey = match mode {
                RedactionMode::Solid => 0,
                RedactionMode::Pixelate => cell_grey(dx / cell, dy / cell),
                RedactionMode::Blur => smooth_grey(dx, dy, cell),
            };
            let at = ((y * canvas.width() + x) * 4) as usize;
            canvas.rgba_mut()[at..at + 4].copy_from_slice(&[grey, grey, grey, 255]);
        }
    }
}

/// Cell greys blended between neighbouring cell centres.
fn smooth_grey(dx: u32, dy: u32, cell: u32) -> u8 {
    let along = |d: u32| {
        let t = ((d as f32 + 0.5) / cell as f32 - 0.5).max(0.0);
        (t as u32, t.fract())
    };
    let ((column, fx), (row, fy)) = (along(dx), along(dy));
    let at = |c, r| f32::from(cell_grey(c, r));
    let upper = at(column, row) * (1.0 - fx) + at(column + 1, row) * fx;
    let lower = at(column, row + 1) * (1.0 - fx) + at(column + 1, row + 1) * fx;
    (upper * (1.0 - fy) + lower * fy).round() as u8
}

fn highlight(canvas: &mut RawImage, shape: &VectorShape) {
    let colour = rgba(shape.style.stroke);
    let strength = u32::from(colour[3]) * u32::from(shape.style.opacity) / 100;
    let (x_from, y_from, x_to, y_to) = covered(canvas, shape);
    let width = canvas.width();
    for y in y_from..y_to {
        for x in x_from..x_to {
            let at = ((y * width + x) * 4) as usize;
            for (channel, ink) in canvas.rgba_mut()[at..at + 3].iter_mut().zip(colour) {
                let under = u32::from(*channel);
                let multiplied = under * u32::from(ink) / 255;
                *channel = ((under * (255 - strength) + multiplied * strength) / 255) as u8;
            }
        }
    }
}

fn spotlight(canvas: &mut RawImage, spotlights: &[&VectorShape]) -> Result<(), &'static str> {
    let Some(last) = spotlights.last() else {
        return Ok(());
    };
    let VectorShapeKind::Spotlight { dim } = last.kind else {
        return Err("that is not a spotlight");
    };
    if dim > 95 {
        return Err("a spotlight can dim by at most 95 percent");
    }
    let keep = 100 - u32::from(dim);
    let areas: Vec<_> = spotlights.iter().map(|s| covered(canvas, s)).collect();
    let width = canvas.width() as usize;
    for (index, pixel) in canvas
        .rgba_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (x, y) = ((index % width) as u32, (index / width) as u32);
        let lit = areas
            .iter()
            .any(|&(left, top, right, bottom)| x >= left && x < right && y >= top && y < bottom);
        if !lit {
            for channel in &mut pixel[..3] {
                *channel = (u32::from(*channel) * keep / 100) as u8;
            }
        }
    }
    Ok(())
}

fn bitmap(canvas: &mut RawImage, shape: &VectorShape, png: &[u8]) -> Result<(), &'static str> {
    if png.len() > MAX_BITMAP_BYTES {
        return Err("the text is too large to draw");
    }
    let image = decode_still(png, OutputFormat::Png, MAX_BITMAP_PIXELS)
        .map_err(|_| "the text could not be drawn")?;
    let width = image.width as usize;
    for (index, pixel) in image.rgba.as_chunks::<4>().0.iter().enumerate() {
        let alpha = (u16::from(pixel[3]) * u16::from(shape.style.opacity) / 100) as u8;
        if alpha > 0 {
            let x = shape.bounds.x.saturating_add((index % width) as i32);
            let y = shape.bounds.y.saturating_add((index / width) as i32);
            set_px(canvas, x, y, &[pixel[0], pixel[1], pixel[2], alpha]);
        }
    }
    Ok(())
}
