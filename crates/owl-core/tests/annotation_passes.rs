//! Redaction (SMO-390), highlighter, spotlight, pencil and text (SMO-384).
use owl_core::codec::{EncodeOptions, OutputFormat, RawImage, encode_still};
use owl_core::image_compose::draw_annotations;
use owl_core::vector_shapes::VectorShape;
use serde_json::{Value, json};

const RED: [u8; 4] = [245, 36, 95, 255];

fn filled(width: u32, height: u32, colour: [u8; 4]) -> RawImage {
    let rgba = colour.repeat((width * height) as usize);
    RawImage::new(width, height, rgba).unwrap()
}

/// White, with a stripe pattern of "secret" pixels inside `x, y, w, h`.
fn with_secret(x: u32, y: u32, w: u32, h: u32, ink: u8) -> RawImage {
    let mut rgba = vec![255u8; 100 * 60 * 4];
    for row in y..y + h {
        for column in x..x + w {
            if (column + row) % 3 == 0 {
                let at = ((row * 100 + column) * 4) as usize;
                rgba[at..at + 3].copy_from_slice(&[ink, ink / 2, 0]);
            }
        }
    }
    RawImage::new(100, 60, rgba).unwrap()
}

fn pixel(image: &RawImage, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * image.width() + x) * 4) as usize;
    image.rgba()[at..at + 4].try_into().unwrap()
}

fn colour(c: [u8; 4]) -> Value {
    json!({ "r": c[0], "g": c[1], "b": c[2], "a": c[3] })
}

/// A shape over the pixels `x, y` to `x + w - 1, y + h - 1`.
fn shape(kind: Value, x: i32, y: i32, w: i32, h: i32) -> Value {
    json!({
        "id": "s", "kind": kind,
        "bounds": { "x": x, "y": y, "width": w, "height": h },
        "style": { "stroke": colour(RED), "fill": null, "stroke_width": 4, "opacity": 100 },
        "rotation_degrees": 0
    })
}

fn draw(canvas: &mut RawImage, shapes: &[Value]) -> Result<(), String> {
    let shapes: Vec<VectorShape> = serde_json::from_value(json!(shapes)).unwrap();
    draw_annotations(canvas, &shapes).map_err(String::from)
}

fn redaction(mode: &str, x: i32, y: i32, w: i32, h: i32) -> Value {
    shape(
        json!({ "Redaction": { "mode": mode, "strength": 70 } }),
        x,
        y,
        w,
        h,
    )
}

#[test]
fn nothing_under_a_redaction_reaches_the_export() {
    for mode in ["pixelate", "blur", "solid"] {
        let export = |ink| {
            let mut image = with_secret(20, 10, 41, 21, ink);
            draw(&mut image, &[redaction(mode, 20, 10, 41, 21)]).unwrap();
            image.rgba().to_vec()
        };
        // Two different secrets, one export.
        assert_eq!(export(0), export(200), "{mode}");
    }
}

#[test]
fn a_redaction_beside_another_reads_neither() {
    let export = |ink| {
        let mut image = with_secret(20, 10, 40, 20, ink);
        draw(
            &mut image,
            &[
                redaction("blur", 20, 10, 20, 20),
                redaction("pixelate", 40, 10, 20, 20),
            ],
        )
        .unwrap();
        image.rgba().to_vec()
    };
    assert_eq!(export(0), export(200));
}

#[test]
fn a_redaction_covers_its_first_and_last_pixels_whatever_its_style() {
    let mut see_through = redaction("solid", 10, 10, 11, 11);
    see_through["style"]["opacity"] = json!(10);
    see_through["shadow"] = json!(true);
    let mut image = filled(40, 40, [255; 4]);
    draw(&mut image, &[see_through]).unwrap();
    assert_eq!(pixel(&image, 10, 10), [0, 0, 0, 255]);
    assert_eq!(pixel(&image, 20, 20), [0, 0, 0, 255]);
    assert_eq!(pixel(&image, 9, 10), [255; 4]);
    assert_eq!(pixel(&image, 21, 20), [255; 4]);
}

#[test]
fn redaction_greys_are_the_ones_the_preview_draws() {
    // The same numbers are pinned in `src/lib/redaction.test.ts`.
    let mut image = filled(40, 40, [255; 4]);
    draw(&mut image, &[redaction("pixelate", 0, 0, 40, 40)]).unwrap();
    // Strength 70 gives cells 14 pixels wide.
    let greys = [
        pixel(&image, 0, 0),
        pixel(&image, 14, 0),
        pixel(&image, 0, 14),
    ]
    .map(|p| p[0]);
    assert_eq!(greys, [105, 143, 217]);
    assert_eq!(pixel(&image, 13, 13)[0], 105);
}

#[test]
fn redactions_are_drawn_before_anything_on_top_of_them() {
    let mut line = shape(json!("Line"), 0, 20, 40, 2);
    line["drag_start"] = json!({ "x": 0, "y": 20 });
    line["drag_end"] = json!({ "x": 39, "y": 20 });
    let mut image = filled(40, 40, [255; 4]);
    // The line is first in the list, and still shows over the redaction.
    draw(&mut image, &[line, redaction("solid", 10, 10, 20, 20)]).unwrap();
    assert_eq!(pixel(&image, 15, 20), RED);
}

#[test]
fn a_highlighter_tints_white_and_leaves_black_black() {
    let mut mark = shape(json!("Highlight"), 0, 0, 20, 10);
    mark["style"]["stroke"] = colour([255, 216, 77, 255]);
    let mut image = filled(40, 10, [255; 4]);
    for x in 0..5 {
        let at = (x * 4) as usize;
        let mut rgba = image.rgba().to_vec();
        rgba[at..at + 3].copy_from_slice(&[0, 0, 0]);
        image = RawImage::new(40, 10, rgba).unwrap();
    }
    draw(&mut image, &[mark]).unwrap();
    assert_eq!(pixel(&image, 2, 0), [0, 0, 0, 255]);
    assert_eq!(pixel(&image, 10, 5), [255, 216, 77, 255]);
    assert_eq!(pixel(&image, 25, 5), [255; 4]);
}

#[test]
fn spotlights_dim_everything_else_once() {
    let spot = |x| shape(json!({ "Spotlight": { "dim": 60 } }), x, 10, 20, 20);
    let mut image = filled(80, 40, [200, 200, 200, 255]);
    draw(&mut image, &[spot(10), spot(20)]).unwrap();
    assert_eq!(pixel(&image, 15, 15), [200, 200, 200, 255]);
    assert_eq!(
        pixel(&image, 25, 15),
        [200, 200, 200, 255],
        "where they overlap"
    );
    assert_eq!(pixel(&image, 60, 15), [80, 80, 80, 255]);
    assert_eq!(pixel(&image, 0, 0), [80, 80, 80, 255]);
}

#[test]
fn a_pencil_stroke_follows_its_points() {
    let kind = json!({ "Pencil": { "points": [
        { "x": 5, "y": 5 }, { "x": 30, "y": 5 }, { "x": 30, "y": 30 }
    ] } });
    let mut image = filled(40, 40, [255; 4]);
    draw(&mut image, &[shape(kind, 5, 5, 26, 26)]).unwrap();
    assert_eq!(pixel(&image, 18, 5), RED);
    assert_eq!(pixel(&image, 30, 18), RED);
    assert_eq!(pixel(&image, 18, 18), [255; 4]);
}

#[test]
fn a_text_bitmap_is_laid_over_at_its_place() {
    let mut options = EncodeOptions::new(OutputFormat::Png);
    options.max_thumbnail_edge = 0;
    let bitmap = RawImage::new(2, 1, vec![0, 0, 255, 255, 0, 0, 255, 0]).unwrap();
    let png = encode_still(&bitmap, &options).unwrap().bytes;
    let mut image = filled(10, 10, [255; 4]);
    draw(
        &mut image,
        &[shape(json!({ "Bitmap": { "png": png } }), 3, 4, 2, 1)],
    )
    .unwrap();
    assert_eq!(pixel(&image, 3, 4), [0, 0, 255, 255]);
    assert_eq!(pixel(&image, 4, 4), [255; 4]);
}

#[test]
fn a_damaged_bitmap_is_refused() {
    let mut image = filled(10, 10, [255; 4]);
    let bad = shape(json!({ "Bitmap": { "png": [1, 2, 3] } }), 0, 0, 2, 2);
    assert!(draw(&mut image, &[bad]).is_err());
}
