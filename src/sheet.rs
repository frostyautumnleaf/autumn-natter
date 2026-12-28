// Many pictures put together into one: a contact sheet.
//
// A model pays for every picture it is shown, and a small picture costs nearly as much as a large one, because a projector
// enlarges it to its least size. Twenty pictures shown one by one therefore fill a context that one sheet of twenty cells hardly
// touches, and on a sheet they can be compared, which they cannot be when each came with a call of its own.
//
// A sheet is a grid of equal cells on white, with a thin white gap between them. A cell is labelled with its number and a short
// name, or with words the call chose, under the picture or in its corner; the result of the call lists the numbers, so the model
// can say which picture it means and ask for that one alone.
// The tool that views images and the tool that views videos both make their sheets here.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use image::{imageops, Rgb, RgbImage, RgbaImage};

use crate::media::encode;
use crate::media::fonts::Fonts;

// The longest side of a sheet, in pixels. A projector takes about four million pixels at the most and makes a larger picture
// smaller before it looks, so a larger sheet would show no more.
pub const SIDE: u32 = 1824;

// The white between two cells, and the white around all of them.
const GAP: u32 = 4;
const EDGE: u32 = 2;

// The most cells of a sheet the program lays out by itself. More of them would be too small to tell anything from.
pub const MOST_CELLS: usize = 36;

// The most sheets one call gives back.
pub const MOST_SHEETS: usize = 4;

// The most columns a call may ask for, and the narrowest cell: a number and a short name still fit under it.
const MOST_COLUMNS: u32 = 16;
const LEAST_WIDTH: u32 = 100;

// The least cell the program chooses by itself, for pictures that are smaller than this.
const PLAIN_WIDTH: u32 = 160;

// To bring all rows of a call that asked for its columns onto one sheet, the pictures are made smaller, down to two fifths of
// their width and to this length of their longer side: about what thirty-six pictures have on a sheet the program lays out.
const GOOD_SIDE: u32 = 280;

// A picture no longer than this is an icon or a sprite. It is enlarged by whole times with hard edges, so that it can be seen.
const TINY: u32 = 128;

// A sheet as PNG above this size is written as JPEG when that is smaller. A sheet of photos is many megabytes as PNG, and it is
// sent again with every request of the chat.
const PLENTY: usize = 1_500_000;

/// Where the label of a cell stands: in a strip under the picture, on the picture in its top-left corner, or nowhere.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Place {
    #[default]
    Under,
    Corner,
    Nowhere,
}

/// The words a call may use for the places, for the definition of a tool.
pub const PLACES: [&str; 3] = ["under", "corner", "none"];

impl Place {
    pub fn of(word: &str) -> Option<Place> {
        match word.trim().to_ascii_lowercase().as_str() {
            "under" | "below" => Some(Place::Under),
            "corner" | "over" | "inside" | "on" => Some(Place::Corner),
            "none" | "off" | "nowhere" => Some(Place::Nowhere),
            _ => None,
        }
    }
}

/// What a call may ask of the layout: how many columns, how wide each cell is, and where the labels stand.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ask {
    pub columns: Option<u32>,
    pub width: Option<u32>,
    pub place: Place,
}

/// The layout of the sheets of one call: the columns, the most rows of one sheet, the size of the picture part of a cell, and
/// the height of the strip under it that holds the label, which is nought when the labels stand elsewhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub columns: u32,
    pub rows: u32,
    pub wide: u32,
    pub high: u32,
    pub strip: u32,
    pub place: Place,
}

/// One cell: the picture, already no larger than the cell, and its label, which may be empty.
pub struct Cell {
    pub label: String,
    pub picture: RgbImage,
}

/// A sheet written as a file.
pub struct File {
    pub mime: &'static str,
    pub ending: &'static str,
    pub bytes: Vec<u8>,
}

// The height of a line of letters on a cell of this width. The letters grow with the cell, so they are as readable on a sheet of
// four as on one of thirty-six once the projector has made the sheet smaller.
fn line_of(wide: u32) -> u32 {
    (wide * 9 / 100).clamp(24, 44)
}

fn strip_of(wide: u32, place: Place) -> u32 {
    if place == Place::Under { line_of(wide) } else { 0 }
}

fn across(columns: u32, wide: u32) -> u32 {
    EDGE * 2 + columns * wide + columns.saturating_sub(1) * GAP
}

fn down(rows: u32, high: u32, strip: u32) -> u32 {
    EDGE * 2 + rows * (high + strip) + rows.saturating_sub(1) * GAP
}

impl Grid {
    // The layout of a cell of this width: its height follows from the shape, and as many rows as a sheet holds.
    fn of(columns: u32, wide: u32, shape: f64, place: Place) -> Grid {
        let strip = strip_of(wide, place);
        let high = ((f64::from(wide) / shape).round() as u32).clamp(1, SIDE - EDGE * 2 - strip);
        let rows = ((SIDE - EDGE * 2 + GAP) / (high + strip + GAP)).max(1);
        Grid { columns, rows, wide, high, strip, place }
    }

    /// How many cells one sheet holds.
    pub fn per_sheet(&self) -> usize {
        (self.columns * self.rows) as usize
    }
}

/// The shape every cell gets, as width over height, from the sizes of the pictures: the middle of their shapes, kept away from
/// the extremes so that one panorama does not make every cell a slit.
pub fn shape_of(sizes: &[(u32, u32)]) -> f64 {
    if sizes.is_empty() {
        return 1.0;
    }
    let sum: f64 = sizes.iter().map(|(wide, high)| (f64::from((*wide).max(1)) / f64::from((*high).max(1))).ln()).sum();
    (sum / sizes.len() as f64).exp().clamp(0.4, 2.5)
}

/// Lay `sizes.len()` pictures out. With nothing asked, the cells are as large as a sheet allows, though never larger than the
/// largest picture, and what does not fit on one sheet is spread evenly over more of them.
pub fn grid(sizes: &[(u32, u32)], ask: Ask) -> Grid {
    let shape = shape_of(sizes);
    let count = sizes.len().max(1);
    // The width at which the largest picture stands in its cell pixel for pixel. A wider cell would hold nothing but white.
    let natural = sizes
        .iter()
        .map(|(wide, high)| (*wide).max((f64::from(*high) * shape).ceil() as u32))
        .max()
        .unwrap_or(PLAIN_WIDTH)
        .max(PLAIN_WIDTH);
    let tallest = |rows: u32, wide: u32| ((SIDE - EDGE * 2 - (rows - 1) * GAP) / rows).saturating_sub(strip_of(wide, ask.place));
    let widest = |columns: u32| (SIDE - EDGE * 2 - (columns - 1) * GAP) / columns;
    // The widest cell that still leaves room for one row of it.
    let most = natural.min(widest(1)).min((f64::from(tallest(1, SIDE)) * shape) as u32).max(1);

    if ask.columns.is_some() || ask.width.is_some() {
        let wanted = ask.width.map(|wide| wide.max(LEAST_WIDTH));
        let columns = match (ask.columns, wanted) {
            (Some(columns), _) => columns,
            (None, Some(wide)) => (SIDE - EDGE * 2 + GAP) / (wide.min(most) + GAP),
            (None, None) => 1,
        };
        let columns = columns.clamp(1, MOST_COLUMNS).min(count as u32);
        let widest = most.min(widest(columns));
        let wide = wanted.unwrap_or(widest).min(widest);
        // With the columns asked for and no width, or one no cell can have, the rows come together on one sheet as long as the
        // pictures stay large enough for it: things that are compared in rows cannot be compared across two sheets.
        if wanted.is_none_or(|one| one >= widest) {
            let rows = (count as u32).div_ceil(columns);
            let whole = (rows <= SIDE / LEAST_WIDTH).then(|| wide.min((f64::from(tallest(rows, wide)) * shape) as u32));
            let good = |one: u32| one * 5 >= wide * 2 && (one >= wide || one.max((f64::from(one) / shape) as u32) >= GOOD_SIDE);
            if let Some(whole) = whole.filter(|one| good(*one)) {
                let made = Grid::of(columns, whole, shape, ask.place);
                return Grid { rows: made.rows.max(rows), ..made };
            }
        }
        return Grid::of(columns, wide, shape, ask.place);
    }

    let each = count.div_ceil(count.div_ceil(MOST_CELLS)) as u32;
    let mut best: Option<(u32, u32, Grid)> = None;
    for columns in 1..=each {
        let rows = each.div_ceil(columns);
        let wide = widest(columns).min(most);
        let wide = wide.min((f64::from(tallest(rows, wide)) * shape) as u32).max(1);
        let mut made = Grid::of(columns, wide, shape, ask.place);
        made.rows = rows;
        // The largest cells win, and among equals the sheet that is nearest to a square.
        let longest = across(columns, made.wide).max(down(rows, made.high, made.strip));
        let better = best.is_none_or(|(was, long, _)| made.wide > was || (made.wide == was && longest <= long));
        if better {
            best = Some((made.wide, longest, made));
        }
    }
    best.map(|(_, _, made)| made).unwrap_or_else(|| Grid::of(1, most, shape, ask.place))
}

/// A picture made to fit a cell. A large one is made smaller and keeps its shape, a tiny one is enlarged by whole times, and one
/// in between stays as it is. What is transparent becomes white, or grey behind a picture that is itself nearly white.
pub fn fit(picture: &RgbaImage, wide: u32, high: u32) -> RgbImage {
    let flat = on_ground(picture);
    let (w, h) = (flat.width().max(1), flat.height().max(1));
    let scale = (f64::from(wide) / f64::from(w)).min(f64::from(high) / f64::from(h));
    if scale >= 1.0 {
        let times = scale.floor().min(8.0) as u32;
        if times > 1 && w.max(h) <= TINY {
            return imageops::resize(&flat, w * times, h * times, imageops::FilterType::Nearest);
        }
        return flat;
    }
    let to = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
    let (tw, th) = (to(w), to(h));
    // A quick average takes a large picture most of the way, and the slower filter does the rest.
    if scale < 0.4 {
        let near = imageops::thumbnail(&flat, (tw * 2).min(w), (th * 2).min(h));
        return imageops::resize(&near, tw, th, imageops::FilterType::CatmullRom);
    }
    imageops::resize(&flat, tw, th, imageops::FilterType::CatmullRom)
}

// The pixels without their transparency, on the ground that shows them.
fn on_ground(picture: &RgbaImage) -> RgbImage {
    let (mut light, mut seen) = (0u64, 0u64);
    for pixel in picture.pixels() {
        let [r, g, b, a] = pixel.0.map(u64::from);
        // The least of the three colours says how white a pixel is: a plain yellow is light, and still stands out on white.
        light += r.min(g).min(b) * a;
        seen += a;
    }
    let whole = u64::from(picture.width()) * u64::from(picture.height()) * 255;
    let ground = if seen > 0 && seen * 100 < whole * 95 && light / seen > 200 { 96u32 } else { 255 };
    let mut out = RgbImage::new(picture.width(), picture.height());
    for (to, from) in out.pixels_mut().zip(picture.pixels()) {
        let [r, g, b, a] = from.0.map(u32::from);
        let mix = |value: u32| ((value * a + ground * (255 - a) + 127) / 255) as u8;
        *to = Rgb([mix(r), mix(g), mix(b)]);
    }
    out
}

// The left and the top edge of the cell at this place of a sheet with this many columns.
fn corner_of(grid: &Grid, columns: u32, place: usize) -> (u32, u32) {
    let (column, row) = (place as u32 % columns, place as u32 / columns);
    (EDGE + column * (grid.wide + GAP), EDGE + row * (grid.high + grid.strip + GAP))
}

/// Where the picture of each cell stands on the sheet `draw` makes of these cells: left, top, width and height.
pub fn places(grid: &Grid, cells: &[Cell]) -> Vec<[u32; 4]> {
    let columns = grid.columns.min(cells.len() as u32).max(1);
    let one = |(place, cell): (usize, &Cell)| {
        let (left, top) = corner_of(grid, columns, place);
        let (w, h) = (cell.picture.width(), cell.picture.height());
        [left + grid.wide.saturating_sub(w) / 2, top + grid.high.saturating_sub(h) / 2, w, h]
    };
    cells.iter().enumerate().map(one).collect()
}

/// Draw one sheet. The cells fill the rows from left to right and from top to bottom; a picture smaller than its cell stands in
/// the middle of it.
pub fn draw(grid: &Grid, cells: &[Cell], fonts: &Fonts) -> RgbImage {
    let columns = grid.columns.min(cells.len() as u32).max(1);
    let rows = (cells.len() as u32).div_ceil(columns).max(1);
    let (wide, high) = (across(columns, grid.wide), down(rows, grid.high, grid.strip));
    let mut sheet = RgbImage::from_pixel(wide, high, Rgb([255, 255, 255]));
    let mut words = String::new();
    // Letters on a picture are a little larger, yellow, and edged in black, so that they can be read on any ground.
    let corner = grid.place == Place::Corner;
    let size = f64::from(line_of(grid.wide)) * if corner { 0.8 } else { 0.7 };
    for ((place, cell), [x, y, ..]) in cells.iter().enumerate().zip(places(grid, cells)) {
        let (left, top) = corner_of(grid, columns, place);
        imageops::replace(&mut sheet, &cell.picture, i64::from(x), i64::from(y));
        if cell.label.is_empty() || grid.place == Place::Nowhere {
            continue;
        }
        let (at, line) = if corner {
            (f64::from(x) + size * 0.3, f64::from(y) + size * 1.05)
        } else {
            (f64::from(left + grid.wide / 2), f64::from(top + grid.high) + f64::from(grid.strip) * 0.73)
        };
        let room = if corner { f64::from(left + grid.wide) - at - size * 0.2 } else { f64::from(grid.wide) - 6.0 };
        let label = shortened(&cell.label, room, |text| fonts.width(text, &fonts.body, 700, false, size));
        words.push_str(&format!("<text x=\"{at:.1}\" y=\"{line:.1}\">{}</text>", escaped(&label)));
    }
    let look = if corner {
        format!("text-anchor=\"start\" fill=\"#ffee00\" stroke=\"#000000\" stroke-width=\"{:.1}\" stroke-linejoin=\"round\" paint-order=\"stroke\"", size * 0.24)
    } else {
        String::from("text-anchor=\"middle\" fill=\"#111111\"")
    };
    let page = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{wide}\" height=\"{high}\"><g font-family=\"{}\" font-weight=\"700\" font-size=\"{size:.1}\" {look}>{words}</g></svg>",
        escaped(&fonts.body)
    );
    // The letters are laid over the sheet. A sheet whose letters cannot be drawn is still a sheet: the result of
    // the call lists the cells in their order.
    if let Ok(letters) = encode::paint(&page, wide, high, fonts) {
        for (to, from) in sheet.pixels_mut().zip(letters.data().chunks_exact(4)) {
            let left = 255 - u32::from(from[3]);
            if left == 255 {
                continue;
            }
            for part in 0..3 {
                to.0[part] = (u32::from(from[part]) + (u32::from(to.0[part]) * left + 127) / 255).min(255) as u8;
            }
        }
    }
    sheet
}

// A label cut in its middle until it fits: the numbers that tell files apart stand at the end of their names.
fn shortened(label: &str, widest: f64, width: impl Fn(&str) -> f64) -> String {
    if width(label) <= widest {
        return label.to_string();
    }
    let letters: Vec<char> = label.chars().collect();
    let mut kept = letters.len().saturating_sub(1);
    while kept > 2 {
        let front = kept.div_ceil(2);
        let back = kept - front;
        let made: String = letters[..front].iter().chain(['\u{2026}'].iter()).chain(letters[letters.len() - back..].iter()).collect();
        if width(&made) <= widest {
            return made;
        }
        kept -= 1;
    }
    letters.into_iter().take(3).collect()
}

fn escaped(text: &str) -> String {
    text.chars()
        .filter(|one| !one.is_control())
        .map(|one| match one {
            '&' => String::from("&amp;"),
            '<' => String::from("&lt;"),
            '>' => String::from("&gt;"),
            '"' => String::from("&quot;"),
            other => String::from(other),
        })
        .collect()
}

/// A sheet as a file: PNG, which keeps every letter sharp, or JPEG for a sheet of photos that would be too heavy.
pub fn written(sheet: &RgbImage) -> Result<File, String> {
    let mut bytes: Vec<u8> = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, sheet.width(), sheet.height());
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().map_err(|one| format!("the sheet could not be begun ({one})"))?;
        writer.write_image_data(sheet.as_raw()).map_err(|one| format!("the sheet could not be written ({one})"))?;
    }
    if bytes.len() > PLENTY {
        let mut small: Vec<u8> = Vec::new();
        let made = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut small, 90).encode_image(sheet);
        if made.is_ok() && small.len() < bytes.len() {
            return Ok(File { mime: "image/jpeg", ending: "jpg", bytes: small });
        }
    }
    Ok(File { mime: "image/png", ending: "png", bytes })
}

/// Do a piece of work on every item, four at a time at the most, and give the results in the order of the items.
pub fn on_each<'a, T: Sync, R: Send>(items: &'a [T], work: impl Fn(usize, &'a T) -> R + Sync) -> Vec<R> {
    let hands = std::thread::available_parallelism().map_or(1, |one| one.get()).min(4).min(items.len().max(1));
    let next = AtomicUsize::new(0);
    let made: Mutex<Vec<(usize, R)>> = Mutex::new(Vec::with_capacity(items.len()));
    std::thread::scope(|scope| {
        for _ in 0..hands {
            scope.spawn(|| loop {
                let place = next.fetch_add(1, Ordering::Relaxed);
                let Some(item) = items.get(place) else { break };
                let result = work(place, item);
                if let Ok(mut held) = made.lock() {
                    held.push((place, result));
                }
            });
        }
    });
    let mut out = made.into_inner().unwrap_or_else(|held| held.into_inner());
    out.sort_by_key(|(place, _)| *place);
    out.into_iter().map(|(_, result)| result).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn fits(grid: &Grid, count: usize) {
        let columns = grid.columns.min(count as u32);
        let rows = (count.min(grid.per_sheet()) as u32).div_ceil(columns);
        assert!(across(columns, grid.wide) <= SIDE, "{grid:?}");
        assert!(down(rows, grid.high, grid.strip) <= SIDE, "{grid:?}");
    }

    #[test]
    fn the_cells_are_as_large_as_a_sheet_allows() {
        // Two screenshots stand one above the other, nearly as wide as the sheet; four make two rows of two.
        let two = grid(&[(1920, 1080); 2], Ask::default());
        assert_eq!((two.columns, two.rows), (1, 2));
        assert!(two.wide > 1400, "{two:?}");
        let four = grid(&[(1920, 1080); 4], Ask::default());
        assert_eq!((four.columns, four.rows), (2, 2));
        assert!(four.wide > 850, "{four:?}");
        for count in 1..=MOST_CELLS {
            for size in [(1920, 1080), (1080, 2340), (1000, 1000), (6000, 400)] {
                let made = grid(&vec![size; count], Ask::default());
                fits(&made, count);
                assert!(made.per_sheet() >= count, "{count} {size:?} {made:?}");
            }
        }
    }

    #[test]
    fn more_than_one_sheet_of_pictures_is_spread_evenly() {
        let made = grid(&[(1920, 1080); 40], Ask::default());
        assert!(made.per_sheet() >= 20 && made.per_sheet() < 36, "{made:?}");
        assert_eq!(40usize.div_ceil(made.per_sheet()), 2);
    }

    #[test]
    fn a_small_picture_does_not_get_a_large_cell() {
        let made = grid(&[(400, 300), (200, 150)], Ask::default());
        assert_eq!((made.wide, made.high), (400, 300));
        // Icons still get a cell their name fits under.
        assert_eq!(grid(&[(16, 16); 4], Ask::default()).wide, PLAIN_WIDTH);
    }

    #[test]
    fn a_call_may_name_the_columns_and_the_width() {
        let sizes = [(1920, 1080); 12];
        let six = grid(&sizes, Ask { columns: Some(6), ..Ask::default() });
        assert_eq!(six.columns, 6);
        assert_eq!(six.wide, 300);
        fits(&six, 12);
        // Three things seen from three sides are compared row by row, so they stay on one sheet. With so many rows that the
        // pictures would be too small they are spread over more.
        for size in [(532, 609), (1920, 1080), (1080, 1920), (1080, 2340)] {
            let made = grid(&[size; 9], Ask { columns: Some(3), ..Ask::default() });
            assert_eq!(made, grid(&[size; 9], Ask { columns: Some(3), width: Some(2000), ..Ask::default() }));
            assert_eq!(made.columns, 3);
            assert!(made.per_sheet() >= 9 && made.wide.max(made.high) >= GOOD_SIDE, "{size:?} {made:?}");
            fits(&made, 9);
        }
        let many = grid(&[(1920, 1080); 40], Ask { columns: Some(2), ..Ask::default() });
        assert!(many.wide > 900 && many.per_sheet() < 40, "{many:?}");
        // One column of large pictures is asked for to see them large.
        assert!(grid(&[(1800, 1500); 6], Ask { columns: Some(1), ..Ask::default() }).wide > 1500);
        let narrow = grid(&sizes, Ask { width: Some(450), ..Ask::default() });
        assert_eq!((narrow.columns, narrow.wide), (4, 450));
        // A cell too wide for its columns is made narrower, and a mad number is brought back to one that can be drawn.
        let both = grid(&sizes, Ask { columns: Some(4), width: Some(900), ..Ask::default() });
        assert_eq!(both.columns, 4);
        fits(&both, 12);
        for ask in [
            Ask { columns: Some(0), width: Some(0), ..Ask::default() },
            Ask { columns: Some(500), width: Some(50_000), place: Place::Corner },
            Ask { columns: None, width: Some(50_000), place: Place::Nowhere },
        ] {
            for size in [(1920, 1080), (1080, 2340), (3, 3000)] {
                let made = grid(&[size; 12], ask);
                assert!(made.wide > 0 && made.high > 0 && made.per_sheet() > 0, "{made:?}");
                fits(&made, 12.min(made.per_sheet()));
            }
        }
    }

    #[test]
    fn a_picture_keeps_its_shape_in_a_cell() {
        let red = RgbaImage::from_pixel(1000, 500, Rgba([255, 0, 0, 255]));
        let made = fit(&red, 300, 300);
        assert_eq!((made.width(), made.height()), (300, 150));
        assert_eq!(made.get_pixel(150, 75).0, [255, 0, 0]);
        // A picture smaller than the cell is not blown up, and a sprite is enlarged with hard edges.
        assert_eq!(fit(&RgbaImage::new(200, 100), 300, 300).width(), 200);
        let mut sprite = RgbaImage::from_pixel(16, 16, Rgba([0, 0, 0, 255]));
        sprite.put_pixel(0, 0, Rgba([0, 255, 0, 255]));
        let made = fit(&sprite, 160, 160);
        assert_eq!(made.width(), 128);
        assert_eq!(made.get_pixel(7, 7).0, [0, 255, 0]);
        assert_eq!(made.get_pixel(8, 8).0, [0, 0, 0]);
    }

    #[test]
    fn what_is_transparent_stays_visible() {
        let mut dark = RgbaImage::new(200, 200);
        let mut pale = RgbaImage::new(200, 200);
        for at in 0..100 {
            dark.put_pixel(at, 5, Rgba([10, 10, 10, 255]));
            pale.put_pixel(at, 5, Rgba([255, 255, 255, 255]));
        }
        assert_eq!(fit(&dark, 200, 200).get_pixel(150, 150).0, [255, 255, 255]);
        let made = fit(&pale, 200, 200);
        assert_eq!(made.get_pixel(150, 150).0, [96, 96, 96], "white letters are not put on white");
        assert_eq!(made.get_pixel(5, 5).0, [255, 255, 255]);
        let mut yellow = RgbaImage::new(200, 200);
        yellow.put_pixel(5, 5, Rgba([250, 250, 0, 255]));
        assert_eq!(fit(&yellow, 200, 200).get_pixel(150, 150).0, [255, 255, 255]);
    }

    #[test]
    fn a_sheet_holds_its_pictures_in_order_with_their_labels() {
        let colours = [[200, 0, 0], [0, 200, 0], [0, 0, 200], [200, 200, 0], [0, 200, 200]];
        let cells: Vec<Cell> = colours
            .iter()
            .enumerate()
            .map(|(place, colour)| Cell { label: format!("{} COWBOY_HAT", place + 1), picture: RgbImage::from_pixel(300, 200, Rgb(*colour)) })
            .collect();
        let grid = grid(&[(300, 200); 5], Ask { columns: Some(3), ..Ask::default() });
        let fonts = Fonts::new();
        let sheet = draw(&grid, &cells, &fonts);
        assert_eq!((sheet.width(), sheet.height()), (across(3, 300), down(2, 200, grid.strip)));
        for (place, colour) in colours.iter().enumerate() {
            let (column, row) = (place as u32 % 3, place as u32 / 3);
            let x = EDGE + column * (300 + GAP) + 150;
            let y = EDGE + row * (200 + grid.strip + GAP) + 100;
            assert_eq!(&sheet.get_pixel(x, y).0, colour, "cell {}", place + 1);
        }
        // The empty cell at the end stays white, and so does the gap between two cells.
        assert_eq!(sheet.get_pixel(EDGE + 2 * (300 + GAP) + 150, EDGE + 200 + grid.strip + GAP + 100).0, [255, 255, 255]);
        assert_eq!(sheet.get_pixel(EDGE + 301, 100).0, [255, 255, 255]);
        // The label stands in the strip under its cell, on a computer that has a font at all.
        if fonts.database().faces().next().is_some() {
            let dark = (0..300).any(|x| (EDGE + 200..EDGE + 200 + grid.strip).any(|y| sheet.get_pixel(EDGE + x, y).0[0] < 80));
            assert!(dark, "the label was not drawn");
        }
    }

    // Two rows of the same things seen twice: the names stand in the corners of the first row, on the pictures, and nothing
    // stands between the rows but the gap.
    #[test]
    fn a_label_may_stand_in_the_corner_of_some_pictures() {
        let grey = |label: &str| Cell { label: String::from(label), picture: RgbImage::from_pixel(300, 200, Rgb([120, 120, 120])) };
        let cells = [grey("spear gun"), grey("moonpod"), grey(""), grey("")];
        let grid = grid(&[(300, 200); 4], Ask { columns: Some(2), width: None, place: Place::Corner });
        assert_eq!(grid.strip, 0);
        let fonts = Fonts::new();
        let sheet = draw(&grid, &cells, &fonts);
        assert_eq!((sheet.width(), sheet.height()), (across(2, 300), down(2, 200, 0)));
        let count = |column: u32, row: u32, wanted: fn([u8; 3]) -> bool| {
            let (left, top) = (EDGE + column * (300 + GAP), EDGE + row * (200 + GAP));
            (left..left + 300).flat_map(|x| (top..top + 200).map(move |y| (x, y))).filter(|(x, y)| wanted(sheet.get_pixel(*x, *y).0)).count()
        };
        let yellow = |one: [u8; 3]| one[0] > 230 && one[1] > 210 && one[2] < 60;
        let black = |one: [u8; 3]| one[0] < 30 && one[1] < 30 && one[2] < 30;
        if fonts.database().faces().next().is_some() {
            assert!(count(0, 0, yellow) > 100 && count(0, 0, black) > 100, "a name in yellow, edged in black");
            assert!(count(1, 0, yellow) > 100);
        }
        // The cells of the second row have no name, and their pictures are untouched.
        for column in 0..2 {
            assert_eq!(count(column, 1, |one| one == [120, 120, 120]), 300 * 200);
        }
        // With the labels nowhere, nothing is written at all.
        let bare = draw(&Grid { place: Place::Nowhere, ..grid }, &cells, &fonts);
        assert_eq!(bare.get_pixel(EDGE + 20, EDGE + 15).0, [120, 120, 120]);
        assert_eq!(bare.pixels().filter(|one| one.0 == [120, 120, 120]).count(), 4 * 300 * 200);
        assert_eq!(PLACES.map(Place::of), [Some(Place::Under), Some(Place::Corner), Some(Place::Nowhere)]);
    }

    #[test]
    fn a_label_too_long_is_cut_in_its_middle() {
        let width = |text: &str| text.chars().count() as f64;
        assert_eq!(shortened("1 cat", 10.0, width), "1 cat");
        let made = shortened("12 frame_of_the_long_film_0007", 15.0, width);
        assert_eq!(made.chars().count(), 15);
        assert!(made.starts_with("12 ") && made.ends_with("0007"), "{made}");
    }

    #[test]
    fn a_heavy_sheet_is_written_as_jpeg_and_a_plain_one_as_png() {
        let plain = written(&RgbImage::from_pixel(900, 900, Rgb([255, 255, 255]))).unwrap();
        assert_eq!(plain.mime, "image/png");
        // Pixels without any order, which PNG cannot make smaller.
        let mut seed = 7u32;
        let noise = RgbImage::from_fn(1000, 1000, |_, _| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            Rgb([(seed >> 8) as u8, (seed >> 16) as u8, (seed >> 24) as u8])
        });
        let heavy = written(&noise).unwrap();
        assert_eq!(heavy.mime, "image/jpeg");
        assert_eq!(image::load_from_memory(&heavy.bytes).unwrap().width(), 1000);
    }

    #[test]
    fn work_done_side_by_side_comes_back_in_order() {
        let items: Vec<u32> = (0..50).collect();
        assert_eq!(on_each(&items, |place, one| (place as u32, one * 2)), (0..50).map(|one| (one, one * 2)).collect::<Vec<_>>());
        assert!(on_each(&Vec::<u32>::new(), |_, one| *one).is_empty());
    }
}
