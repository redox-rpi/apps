// SPDX-License-Identifier: MIT
//
// The driver's binary PPM picture and its conversion to PNG.

pub struct Picture {
    pub width: u32,
    pub height: u32,
    data: Vec<u8>,
    /// Where the pixels start in `data`.
    start: usize,
}

impl Picture {
    /// The pixels: red, green, blue, row by row from the top.
    pub fn rgb(&self) -> &[u8] {
        &self.data[self.start..]
    }
}

/// Reads a whole binary PPM file with 8 bits per colour. None while the
/// file is not complete yet.
pub fn parse_ppm(mut data: Vec<u8>) -> Result<Option<Picture>, String> {
    let mut fields = [0u32; 3];
    let magic = &data[..data.len().min(2)];
    if magic != &b"P6"[..magic.len()] {
        return Err("the display driver's file is not a PPM picture".into());
    }
    let mut pos = 2;
    for field in &mut fields {
        while data.get(pos).is_some_and(|b| b.is_ascii_whitespace()) {
            pos += 1;
        }
        let digits = data.get(pos..).unwrap_or_default().iter().take_while(|b| b.is_ascii_digit()).count();
        // The blank after the number must be there, or more digits may come.
        let Some(after) = data.get(pos + digits) else {
            return Ok(None);
        };
        let number = std::str::from_utf8(&data[pos..pos + digits]).ok().and_then(|s| s.parse().ok());
        *field = number
            .filter(|_| after.is_ascii_whitespace())
            .ok_or("the display driver's picture has a broken header")?;
        pos += digits;
    }
    let [width, height, max] = fields;
    if width == 0 || height == 0 || width > 16384 || height > 16384 || max != 255 {
        return Err(format!("the display driver's picture is {width}x{height} with {max} levels, cannot convert it"));
    }
    let start = pos + 1;
    let end = start + width as usize * height as usize * 3;
    if data.len() < end {
        return Ok(None);
    }
    data.truncate(end);
    Ok(Some(Picture { width, height, data, start }))
}

pub fn to_png(picture: &Picture) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, picture.width, picture.height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder.set_filter(png::FilterType::Sub);
    let mut writer = encoder.write_header().map_err(|e| format!("PNG: {e}"))?;
    writer.write_image_data(picture.rgb()).map_err(|e| format!("PNG: {e}"))?;
    writer.finish().map_err(|e| format!("PNG: {e}"))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ppm(width: usize, height: usize) -> Vec<u8> {
        let mut data = format!("P6\n{width} {height}\n255\n").into_bytes();
        // Starts with a pixel that looks like a blank and a digit.
        data.extend((0..width * height * 3).map(|i| [b'\n', b'7', 200, 0, 255][i % 5]));
        data
    }

    #[test]
    fn ppm_to_png_keeps_every_pixel() {
        let source = ppm(37, 11);
        let picture = parse_ppm(source.clone()).unwrap().unwrap();
        assert_eq!((picture.width, picture.height), (37, 11));
        let png = to_png(&picture).unwrap();
        let mut reader = png::Decoder::new(&png[..]).read_info().unwrap();
        let mut back = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut back).unwrap();
        assert_eq!((info.width, info.height, info.color_type), (37, 11, png::ColorType::Rgb));
        assert_eq!(back, &source[source.len() - 37 * 11 * 3..]);
    }

    #[test]
    fn every_incomplete_file_is_incomplete() {
        let whole = ppm(12, 3);
        for len in 0..whole.len() {
            assert!(parse_ppm(whole[..len].to_vec()).unwrap().is_none(), "{len} bytes");
        }
        assert!(parse_ppm(whole).unwrap().is_some());
    }

    #[test]
    fn other_files_are_refused() {
        for bad in [&b"P5\n1 1\n255\nabc"[..], b"P6\nx 1\n255\nabc", b"P6\n0 1\n255\nabc", b"P6\n1 1\n65535\nabcdef"] {
            assert!(parse_ppm(bad.to_vec()).is_err());
        }
    }
}
