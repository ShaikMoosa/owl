//! Pixel composition for backgrounds, vector marks and collage cells.
use crate::background_style::{BackgroundPaint, BackgroundStyle};
use crate::codec::RawImage;
use crate::collage::CollageLayout;
use crate::color_style::RgbaColor;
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

pub fn render_background(
    source: &RawImage,
    style: &BackgroundStyle,
) -> Result<RawImage, &'static str> {
    if style.shadow || style.corner_radius > 0 {
        return Err("shadow and rounded-corner rasterization are not implemented");
    }
    if matches!(&style.paint, BackgroundPaint::Wallpaper { .. }) {
        return Err("wallpaper preset rasterization is not implemented");
    }
    let layout = style.layout(source.width(), source.height())?;
    let (cw, ch) = (layout.canvas_width as usize, layout.canvas_height as usize);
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
            };
            canvas[(y * cw + x) * 4..(y * cw + x) * 4 + 4].copy_from_slice(&color);
        }
    }
    let origin_x = layout.source_rect.x.max(0) as usize;
    let origin_y = layout.source_rect.y.max(0) as usize;
    for sy in 0..source.height() as usize {
        for sx in 0..source.width() as usize {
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
fn line(canvas: &mut RawImage, x0: i32, y0: i32, x1: i32, y1: i32, color: &[u8; 4], width: u16) {
    let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
    let (mut x, mut y) = (x0, y0);
    let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
    let mut err = dx + dy;
    let r = width.clamp(1, 16) as i32;
    loop {
        for oy in -(r / 2)..=r / 2 {
            for ox in -(r / 2)..=r / 2 {
                set_px(canvas, x + ox, y + oy, color);
            }
        }
        if x == x1 && y == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}
pub fn rasterize_vector(canvas: &mut RawImage, shape: &VectorShape) -> Result<(), &'static str> {
    if shape.rotation_degrees != 0 {
        return Err("rotated rasterization is not yet supported");
    }
    let b = shape.bounds;
    let mut stroke = rgba(shape.style.stroke);
    stroke[3] = ((u16::from(stroke[3]) * u16::from(shape.style.opacity)) / 100) as u8;
    let mut fill = shape.style.fill.map(rgba);
    if let Some(color) = &mut fill {
        color[3] = ((u16::from(color[3]) * u16::from(shape.style.opacity)) / 100) as u8;
    }
    match &shape.kind {
        VectorShapeKind::Rectangle { corner_radius: 0 } => {
            if let Some(c) = &fill {
                for y in b.y..b.bottom() {
                    for x in b.x..b.right() {
                        set_px(canvas, x, y, c);
                    }
                }
            }
            line(
                canvas,
                b.x,
                b.y,
                b.right() - 1,
                b.y,
                &stroke,
                shape.style.stroke_width,
            );
            line(
                canvas,
                b.x,
                b.bottom() - 1,
                b.right() - 1,
                b.bottom() - 1,
                &stroke,
                shape.style.stroke_width,
            );
            line(
                canvas,
                b.x,
                b.y,
                b.x,
                b.bottom() - 1,
                &stroke,
                shape.style.stroke_width,
            );
            line(
                canvas,
                b.right() - 1,
                b.y,
                b.right() - 1,
                b.bottom() - 1,
                &stroke,
                shape.style.stroke_width,
            );
        }
        VectorShapeKind::Ellipse => {
            let (cx, cy) = (
                b.x as f32 + b.width as f32 / 2.0,
                b.y as f32 + b.height as f32 / 2.0,
            );
            let (rx, ry) = (
                (b.width as f32 / 2.0).max(1.0),
                (b.height as f32 / 2.0).max(1.0),
            );
            let band = (shape.style.stroke_width as f32 / (rx.min(ry).max(1.0))).max(0.05);
            let band = band.min(0.2);
            for y in b.y..b.bottom() {
                for x in b.x..b.right() {
                    let d =
                        ((x as f32 + 0.5 - cx) / rx).powi(2) + ((y as f32 + 0.5 - cy) / ry).powi(2);
                    if d > 1.0 + band {
                        continue;
                    }
                    if let Some(c) = &fill {
                        if d < 1.0 - band {
                            set_px(canvas, x, y, c);
                        }
                    }
                    if d >= 1.0 - band {
                        set_px(canvas, x, y, &stroke);
                    }
                }
            }
        }
        VectorShapeKind::Line => {
            let (start, end) = line_endpoints(shape);
            line(
                canvas,
                start.0,
                start.1,
                end.0,
                end.1,
                &stroke,
                shape.style.stroke_width,
            );
        }
        VectorShapeKind::Arrow { head_size, curved } => {
            if *curved {
                return Err("curved arrow rasterization is not implemented");
            }
            let (start, end) = line_endpoints(shape);
            line(
                canvas,
                start.0,
                start.1,
                end.0,
                end.1,
                &stroke,
                shape.style.stroke_width,
            );
            let dx = f64::from(end.0 - start.0);
            let dy = f64::from(end.1 - start.1);
            let length = (dx * dx + dy * dy).sqrt().max(1.0);
            let (ux, uy) = (dx / length, dy / length);
            let h = f64::from((*head_size).max(4));
            let (back_x, back_y) = (f64::from(end.0) - ux * h, f64::from(end.1) - uy * h);
            let wing = h * 0.55;
            let tip_a = (
                (back_x - uy * wing).round() as i32,
                (back_y + ux * wing).round() as i32,
            );
            let tip_b = (
                (back_x + uy * wing).round() as i32,
                (back_y - ux * wing).round() as i32,
            );
            line(
                canvas,
                end.0,
                end.1,
                tip_a.0,
                tip_a.1,
                &stroke,
                shape.style.stroke_width,
            );
            line(
                canvas,
                end.0,
                end.1,
                tip_b.0,
                tip_b.1,
                &stroke,
                shape.style.stroke_width,
            );
        }
        VectorShapeKind::Rectangle { .. } => {
            return Err("rounded rectangle rasterization is not implemented");
        }
    }
    Ok(())
}
fn line_endpoints(shape: &VectorShape) -> ((i32, i32), (i32, i32)) {
    match (shape.drag_start, shape.drag_end) {
        (Some(start), Some(end)) => ((start.x, start.y), (end.x, end.y)),
        _ => {
            let b = shape.bounds;
            ((b.x, b.bottom() - 1), (b.right() - 1, b.y))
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
            .is_err()
        );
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
