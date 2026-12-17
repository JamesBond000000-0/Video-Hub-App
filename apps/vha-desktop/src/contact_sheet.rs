//! PNG contact sheet composition: a pure grid composer over
//! `image::RgbImage` tiles plus the thumbnail loading and file
//! writing around it. Tiles are resized to the fixed tile size and
//! laid out left-to-right, top-to-bottom on a black background;
//! unreadable thumbnails are skipped by the caller, never fatal.

use std::path::Path;

use image::imageops::{replace, resize, FilterType};
use image::{Rgb, RgbImage};

/// Tiles per row in the generated sheet.
pub const SHEET_COLUMNS: u32 = 5;
/// Tile width in pixels.
pub const SHEET_TILE_W: u32 = 240;
/// Tile height in pixels.
pub const SHEET_TILE_H: u32 = 135;
/// Space between tiles in pixels.
pub const SHEET_GAP: u32 = 4;

/// Sheet size for `count` tiles in a grid of `columns` columns. The
/// width uses only the columns the tiles actually occupy, so a
/// partial last row does not leave an empty strip. `(0, 0)` for no
/// tiles (the sheet itself is not created in that case).
pub fn sheet_dimensions(
    count: usize,
    columns: u32,
    tile_w: u32,
    tile_h: u32,
    gap: u32,
) -> (u32, u32) {
    if count == 0 || columns == 0 {
        return (0, 0);
    }
    let columns = columns as usize;
    let used_columns = count.min(columns) as u32;
    let rows = count.div_ceil(columns) as u32;
    let width = used_columns * tile_w + used_columns.saturating_sub(1) * gap;
    let height = rows * tile_h + rows.saturating_sub(1) * gap;
    (width, height)
}

/// Compose the tiles into one RGB sheet: every tile is resized to
/// `tile_w` x `tile_h` and placed on a black background. Empty input
/// yields a 1x1 black image so callers always get a valid buffer.
pub fn compose_sheet(
    tiles: &[RgbImage],
    columns: u32,
    tile_w: u32,
    tile_h: u32,
    gap: u32,
) -> RgbImage {
    if tiles.is_empty() || columns == 0 {
        return RgbImage::new(1, 1);
    }
    let (width, height) = sheet_dimensions(tiles.len(), columns, tile_w, tile_h, gap);
    let mut sheet = RgbImage::from_pixel(width.max(1), height.max(1), Rgb([0, 0, 0]));
    if tile_w == 0 || tile_h == 0 {
        return sheet;
    }
    for (index, tile) in tiles.iter().enumerate() {
        let tile = resize(tile, tile_w, tile_h, FilterType::Triangle);
        let column = index as u32 % columns;
        let row = index as u32 / columns;
        let x = i64::from(column * (tile_w + gap));
        let y = i64::from(row * (tile_h + gap));
        replace(&mut sheet, &tile, x, y);
    }
    sheet
}

/// Load an image file and resize it to one tile. `None` when the
/// file is missing or cannot be decoded.
pub fn load_thumbnail(path: &Path, tile_w: u32, tile_h: u32) -> Option<RgbImage> {
    if tile_w == 0 || tile_h == 0 {
        return None;
    }
    let reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let decoded = reader.decode().ok()?.to_rgb8();
    Some(resize(&decoded, tile_w, tile_h, FilterType::Triangle))
}

/// Write the sheet to `path` as PNG (regardless of the extension the
/// caller picked).
pub fn save_sheet(path: &Path, sheet: &RgbImage) -> Result<(), String> {
    sheet
        .save_with_format(path, image::ImageFormat::Png)
        .map_err(|error| {
            format!(
                "failed to save contact sheet to '{}': {error}",
                path.display()
            )
        })
}

#[cfg(test)]
mod tests {
    use super::{
        compose_sheet, load_thumbnail, save_sheet, sheet_dimensions, SHEET_COLUMNS, SHEET_GAP,
        SHEET_TILE_H, SHEET_TILE_W,
    };
    use image::{Rgb, RgbImage};
    use std::path::PathBuf;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join("opencode")
            .join(format!("vha-contact-sheet-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn solid(width: u32, height: u32, color: [u8; 3]) -> RgbImage {
        RgbImage::from_pixel(width, height, Rgb(color))
    }

    #[test]
    fn sheet_dimensions_cover_empty_one_five_and_six_tiles() {
        assert_eq!(sheet_dimensions(0, 5, 240, 135, 4), (0, 0));
        // One tile occupies one column only.
        assert_eq!(sheet_dimensions(1, 5, 240, 135, 4), (240, 135));
        // A full row: five tiles plus four gaps.
        assert_eq!(sheet_dimensions(5, 5, 240, 135, 4), (5 * 240 + 4 * 4, 135));
        // Six tiles wrap to a second row with one tile in it.
        assert_eq!(
            sheet_dimensions(6, 5, 240, 135, 4),
            (5 * 240 + 4 * 4, 2 * 135 + 4)
        );
        // Default constants describe the shipped layout.
        assert_eq!(
            sheet_dimensions(6, SHEET_COLUMNS, SHEET_TILE_W, SHEET_TILE_H, SHEET_GAP),
            (5 * 240 + 4 * 4, 2 * 135 + 4)
        );
        // No columns means no sheet.
        assert_eq!(sheet_dimensions(3, 0, 240, 135, 4), (0, 0));
    }

    #[test]
    fn compose_sheet_places_resized_tiles_on_black_grid() {
        let red = solid(2, 2, [255, 0, 0]);
        let blue = solid(2, 2, [0, 0, 255]);
        let tiles = vec![red.clone(), blue.clone(), red, blue];
        let sheet = compose_sheet(&tiles, 2, 10, 8, 2);
        // 2 columns x 2 rows of 10x8 tiles with 2px gaps.
        assert_eq!(sheet.dimensions(), (22, 18));
        // First tile is red across its whole 10x8 area.
        assert_eq!(sheet.get_pixel(0, 0), &Rgb([255, 0, 0]));
        assert_eq!(sheet.get_pixel(9, 7), &Rgb([255, 0, 0]));
        // Second tile starts after one tile + gap.
        assert_eq!(sheet.get_pixel(12, 0), &Rgb([0, 0, 255]));
        assert_eq!(sheet.get_pixel(21, 7), &Rgb([0, 0, 255]));
        // Second row starts after one tile row + gap.
        assert_eq!(sheet.get_pixel(0, 10), &Rgb([255, 0, 0]));
        assert_eq!(sheet.get_pixel(12, 10), &Rgb([0, 0, 255]));
        // Gaps between tiles stay black; the sheet has no outer margin.
        assert_eq!(sheet.get_pixel(10, 0), &Rgb([0, 0, 0]));
        assert_eq!(sheet.get_pixel(0, 8), &Rgb([0, 0, 0]));
        assert_eq!(sheet.get_pixel(10, 10), &Rgb([0, 0, 0]));
        assert_eq!(sheet.get_pixel(21, 17), &Rgb([0, 0, 255]));
    }

    #[test]
    fn compose_sheet_empty_input_is_1x1_black() {
        let sheet = compose_sheet(&[], 5, 240, 135, 4);
        assert_eq!(sheet.dimensions(), (1, 1));
        assert_eq!(sheet.get_pixel(0, 0), &Rgb([0, 0, 0]));
    }

    #[test]
    fn save_sheet_round_trips_dimensions() {
        let dir = temp_dir("save");
        let path = dir.join("sheet.png");
        let red = solid(2, 2, [255, 0, 0]);
        let blue = solid(2, 2, [0, 0, 255]);
        let sheet = compose_sheet(&[red, blue], 2, 10, 8, 2);
        save_sheet(&path, &sheet).unwrap();
        let reloaded = image::open(&path).unwrap().to_rgb8();
        assert_eq!(reloaded.dimensions(), sheet.dimensions());
        assert_eq!(reloaded, sheet);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_thumbnail_missing_file_is_none() {
        let dir = temp_dir("missing");
        assert_eq!(
            load_thumbnail(&dir.join("does-not-exist.jpg"), 240, 135),
            None
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_thumbnail_resizes_to_tile_size() {
        let dir = temp_dir("load");
        let path = dir.join("thumb.png");
        solid(64, 32, [10, 20, 30]).save(&path).unwrap();
        let tile = load_thumbnail(&path, 24, 12).expect("decodable image");
        assert_eq!(tile.dimensions(), (24, 12));
        assert_eq!(tile.get_pixel(0, 0), &Rgb([10, 20, 30]));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
