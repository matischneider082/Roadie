//! The app icon, from the pictures in `assets/brand`: an `.ico` for the Windows programs, and plain pixels for
//! the window.

use std::{fs, path::Path};

/// Pixels per side of the icon handed to the window.
pub const WINDOW_SIZE: u32 = 128;
const SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];

fn file(folder: &Path, size: u32) -> Vec<u8> {
    let path = folder.join(format!("icon-{size}.png"));
    fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Straight-alpha RGBA, top row first.
pub fn rgba(folder: &Path, size: u32) -> Vec<u8> {
    let bytes = file(folder, size);
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    // Whatever a drawing program has made of it, give eight bits for each of red, green, blue and alpha.
    decoder.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let mut picture = decoder.read_info().expect("a PNG picture");
    let mut out = vec![0; picture.output_buffer_size().expect("a small picture")];
    let info = picture.next_frame(&mut out).expect("a whole PNG picture");
    assert_eq!(
        (info.width, info.height, info.color_type),
        (size, size, png::ColorType::Rgba),
        "icon-{size}.png has another size or kind than its name says"
    );
    out.truncate(info.buffer_size());
    out
}

/// A Windows .ico with every size. The largest is a PNG, as Windows has it since Vista; the others are bitmaps,
/// which everything understands.
pub fn ico(folder: &Path) -> Vec<u8> {
    let image = |size: u32| match size {
        256.. => file(folder, size),
        _ => bitmap(size, &rgba(folder, size)),
    };
    let images: Vec<Vec<u8>> = SIZES.iter().map(|s| image(*s)).collect();
    let mut out = Vec::new();
    out.extend(
        [0u16, 1, SIZES.len() as u16]
            .iter()
            .flat_map(|v| v.to_le_bytes()),
    );
    let mut offset = 6 + 16 * SIZES.len();
    for (size, image) in SIZES.iter().zip(&images) {
        // 256 is written as 0.
        out.extend([*size as u8, *size as u8, 0, 0, 1, 0, 32, 0]);
        out.extend((image.len() as u32).to_le_bytes());
        out.extend((offset as u32).to_le_bytes());
        offset += image.len();
    }
    out.extend(images.concat());
    out
}

/// `BITMAPINFOHEADER`, BGRA rows bottom up, then an empty transparency mask.
fn bitmap(size: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend(40u32.to_le_bytes());
    out.extend(size.to_le_bytes());
    out.extend((size * 2).to_le_bytes());
    out.extend([1, 0, 32, 0]);
    out.extend([0u8; 24]);
    for row in rgba.chunks_exact(size as usize * 4).rev() {
        out.extend(
            row.as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [p[2], p[1], p[0], p[3]]),
        );
    }
    out.resize(out.len() + (size.div_ceil(32) * 4 * size) as usize, 0);
    out
}
