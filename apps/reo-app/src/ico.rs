//! Picking one image out of an `.ico` file, for the tray icon.

/// The image in the `.ico` file `ico` best suited to `size` pixels: the
/// smallest at least that size, or else the largest. `None` if the file is
/// malformed.
pub fn pick(ico: &[u8], size: u32) -> Option<&[u8]> {
    let u16_at = |at: usize| Some(u16::from_le_bytes(ico.get(at..at + 2)?.try_into().ok()?));
    let u32_at = |at: usize| Some(u32::from_le_bytes(ico.get(at..at + 4)?.try_into().ok()?));
    // A header of reserved 0, type 1 (an icon, not a cursor) and the count.
    if u16_at(0)? != 0 || u16_at(2)? != 1 {
        return None;
    }
    let mut images = Vec::new();
    for i in 0..usize::from(u16_at(4)?) {
        let entry = 6 + 16 * i;
        // A width of 0 means 256.
        let width = match *ico.get(entry)? {
            0 => 256,
            w => u32::from(w),
        };
        let len = u32_at(entry + 8)? as usize;
        let offset = u32_at(entry + 12)? as usize;
        images.push((width, ico.get(offset..offset.checked_add(len)?)?));
    }
    let fits = images
        .iter()
        .filter(|(w, _)| *w >= size)
        .min_by_key(|(w, _)| *w);
    let largest = images.iter().max_by_key(|(w, _)| *w);
    fits.or(largest).map(|(_, image)| *image)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An `.ico` file holding one image per width, in the order given, each
    /// image's bytes naming its width. A width of 256 is written as 0, as the
    /// format does.
    fn icon_file(widths: &[u32]) -> Vec<u8> {
        let mut file = vec![0, 0, 1, 0];
        file.extend_from_slice(&(widths.len() as u16).to_le_bytes());
        let mut offset = 6 + 16 * widths.len();
        let images: Vec<Vec<u8>> = widths
            .iter()
            .map(|w| format!("image {w}").into_bytes())
            .collect();
        for (w, image) in widths.iter().zip(&images) {
            let byte = if *w == 256 { 0 } else { *w as u8 };
            file.extend_from_slice(&[byte, byte, 0, 0, 1, 0, 32, 0]);
            file.extend_from_slice(&(image.len() as u32).to_le_bytes());
            file.extend_from_slice(&(offset as u32).to_le_bytes());
            offset += image.len();
        }
        for image in images {
            file.extend_from_slice(&image);
        }
        file
    }

    fn picked(file: &[u8], size: u32) -> Option<String> {
        pick(file, size).map(|image| String::from_utf8(image.to_vec()).unwrap())
    }

    #[test]
    fn an_exact_size_is_taken_whatever_the_order() {
        let file = icon_file(&[32, 16, 256, 48]);
        assert_eq!(picked(&file, 16).as_deref(), Some("image 16"));
        assert_eq!(picked(&file, 32).as_deref(), Some("image 32"));
    }

    #[test]
    fn between_sizes_the_next_larger_is_taken() {
        let file = icon_file(&[32, 16, 256, 48]);
        // 125 % scaling: a 20 px tray icon.
        assert_eq!(picked(&file, 20).as_deref(), Some("image 32"));
        assert_eq!(picked(&file, 40).as_deref(), Some("image 48"));
        assert_eq!(picked(&file, 100).as_deref(), Some("image 256"));
    }

    #[test]
    fn above_every_size_the_largest_is_taken() {
        assert_eq!(
            picked(&icon_file(&[16, 48, 32]), 64).as_deref(),
            Some("image 48")
        );
    }

    #[test]
    fn a_malformed_file_gives_nothing() {
        let file = icon_file(&[16, 32]);
        assert_eq!(pick(b"", 16), None);
        // Cut inside the directory, then inside the last image.
        assert_eq!(pick(&file[..20], 16), None);
        assert_eq!(pick(&file[..file.len() - 1], 16), None);
        let mut cursor = file.clone();
        cursor[2] = 2;
        assert_eq!(pick(&cursor, 16), None);
        let mut reserved = file;
        reserved[0] = 1;
        assert_eq!(pick(&reserved, 16), None);
    }

    #[test]
    fn the_shipped_icon_has_an_image_for_the_tray() {
        let favicon = include_bytes!("../../../assets/brand/favicon.ico");
        // The small-icon size at 100 %, 125 %, 150 %, 175 % and 200 %
        // scaling: each has a PNG frame of exactly that width, so Windows
        // never scales one.
        for size in [16, 20, 24, 28, 32] {
            let image = pick(favicon, size).expect("a frame for the tray");
            assert!(
                image.starts_with(b"\x89PNG"),
                "the {size} px frame is a PNG"
            );
            // A PNG's width is the first field of its IHDR chunk.
            let width = u32::from_be_bytes(image[16..20].try_into().unwrap());
            assert_eq!(width, size, "the frame picked for {size} px");
        }
    }
}
