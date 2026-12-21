//! ANN-09 pure multi-image grid geometry and ordering.
use crate::geometry::RectI;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollageLayout {
    pub columns: usize,
    pub rows: usize,
    pub cells: Vec<RectI>,
}
pub fn grid_layout(
    count: usize,
    width: i32,
    height: i32,
    gap: i32,
    padding: i32,
) -> Result<CollageLayout, &'static str> {
    if count == 0 || count > 9 {
        return Err("collage supports 1..9 images");
    }
    if width <= 0 || height <= 0 || gap < 0 || padding < 0 {
        return Err("invalid canvas/gap/padding");
    }
    let columns = (count as f64).sqrt().ceil() as usize;
    let rows = count.div_ceil(columns);
    let usable_w = width
        .checked_sub(padding * 2)
        .filter(|v| *v > 0)
        .ok_or("padding exceeds canvas")?;
    let usable_h = height
        .checked_sub(padding * 2)
        .filter(|v| *v > 0)
        .ok_or("padding exceeds canvas")?;
    let cell_w = (usable_w - gap * (columns as i32 - 1))
        .checked_div(columns as i32)
        .filter(|v| *v > 0)
        .ok_or("canvas too small for columns")?;
    let cell_h = (usable_h - gap * (rows as i32 - 1))
        .checked_div(rows as i32)
        .filter(|v| *v > 0)
        .ok_or("canvas too small for rows")?;
    let grid_w = cell_w * columns as i32 + gap * (columns as i32 - 1);
    let grid_h = cell_h * rows as i32 + gap * (rows as i32 - 1);
    let offset_x = padding + (usable_w - grid_w) / 2;
    let offset_y = padding + (usable_h - grid_h) / 2;
    let cells = (0..count)
        .map(|i| {
            let c = (i % columns) as i32;
            let r = (i / columns) as i32;
            RectI::new(
                offset_x + c * (cell_w + gap),
                offset_y + r * (cell_h + gap),
                cell_w,
                cell_h,
            )
        })
        .collect();
    Ok(CollageLayout {
        columns,
        rows,
        cells,
    })
}
pub fn reorder<T>(items: &mut Vec<T>, from: usize, to: usize) -> bool {
    if from >= items.len() || to >= items.len() {
        return false;
    }
    let item = items.remove(from);
    items.insert(to, item);
    true
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn two_up_and_three_up_are_inside_canvas_and_do_not_overlap() {
        let two = grid_layout(2, 1200, 600, 20, 20).unwrap();
        assert_eq!((two.columns, two.rows), (2, 1));
        for w in two.cells.windows(2) {
            assert!(w[0].right() + 20 <= w[1].x);
        }
        assert!(
            two.cells
                .iter()
                .all(|c| c.x >= 20 && c.right() <= 1180 && c.y >= 20 && c.bottom() <= 580)
        );
        let three = grid_layout(3, 1200, 800, 20, 20).unwrap();
        assert_eq!((three.columns, three.rows), (2, 2));
        assert_eq!(three.cells.len(), 3);
        assert!(three.cells.iter().all(|c| !c.is_empty()));
        assert!(!three.cells[0].intersects(&three.cells[1]));
    }
    #[test]
    fn invalid_layouts_and_reorders_rejected_atomically() {
        assert!(grid_layout(0, 100, 100, 0, 0).is_err());
        assert!(grid_layout(4, 30, 30, 20, 20).is_err());
        let mut v = vec!["a", "b", "c"];
        assert!(reorder(&mut v, 0, 2));
        assert_eq!(v, vec!["b", "c", "a"]);
        assert!(!reorder(&mut v, 1, 8));
        assert_eq!(v, vec!["b", "c", "a"]);
    }
}
