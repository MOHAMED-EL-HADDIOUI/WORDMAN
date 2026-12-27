//! Image/PDF export helpers (no external dependencies).

use std::io::Cursor;

pub fn rgba_png_bytes(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "image dimensions overflow".to_string())?;
    if rgba.len() != expected {
        return Err(format!(
            "expected {expected} RGBA bytes for {width}x{height}, got {}",
            rgba.len()
        ));
    }
    let img = image::RgbaImage::from_raw(width, height, rgba.to_vec())
        .ok_or_else(|| "could not build RGBA image".to_string())?;
    let mut cursor = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut cursor, image::ImageFormat::Png)
        .map_err(|e| format!("PNG encode failed: {e}"))?;
    Ok(cursor.into_inner())
}

pub fn save_rgba_png(
    path: &std::path::Path,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<(), String> {
    ensure_parent(path)?;
    let bytes = rgba_png_bytes(width, height, rgba)?;
    std::fs::write(path, bytes).map_err(|e| format!("could not write {}: {e}", path.display()))
}

pub fn save_rgba_pdf(
    path: &std::path::Path,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<(), String> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "image dimensions overflow".to_string())?;
    if rgba.len() != expected {
        return Err(format!(
            "expected {expected} RGBA bytes for {width}x{height}, got {}",
            rgba.len()
        ));
    }
    // PDF image XObjects do not support alpha; flatten over paper white.
    let mut rgb = Vec::with_capacity((width as usize) * (height as usize) * 3);
    for px in rgba.chunks_exact(4) {
        let a = px[3] as u32;
        for channel in 0..3 {
            let c = px[channel] as u32;
            rgb.push(((c * a + 255 * (255 - a) + 127) / 255) as u8);
        }
    }
    let rgb_img = image::RgbImage::from_raw(width, height, rgb)
        .ok_or_else(|| "could not build RGB image".to_string())?;
    let mut cursor = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(rgb_img)
        .write_to(&mut cursor, image::ImageFormat::Png)
        .map_err(|e| format!("PNG encode failed: {e}"))?;
    let png = cursor.into_inner();
    let idat = extract_png_idat(&png)?;

    let page_w = 612.0_f32;
    let page_h = 612.0_f32 * height as f32 / width as f32;

    let mut pdf: Vec<u8> = Vec::with_capacity(idat.len() + 2048);
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let mut offsets = Vec::with_capacity(5);
    let push_obj = |pdf: &mut Vec<u8>, offsets: &mut Vec<usize>, body: &[u8]| {
        offsets.push(pdf.len());
        pdf.extend_from_slice(body);
    };

    let obj1 = b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n";
    push_obj(&mut pdf, &mut offsets, obj1);

    let obj2 = b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n";
    push_obj(&mut pdf, &mut offsets, obj2);

    let obj3 = format!(
        "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_w:.2} {page_h:.2}] /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>\nendobj\n"
    );
    push_obj(&mut pdf, &mut offsets, obj3.as_bytes());

    offsets.push(pdf.len());
    pdf.extend_from_slice(
        format!(
            "4 0 obj\n<< /Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /DecodeParms << /Predictor 15 /Colors 3 /BitsPerComponent 8 /Columns {width} >> /Length {} >>\nstream\n",
            idat.len()
        )
        .as_bytes(),
    );
    pdf.extend_from_slice(&idat);
    pdf.extend_from_slice(b"\nendstream\nendobj\n");

    let content = format!("q\n{page_w:.2} 0 0 {page_h:.2} 0 0 cm\n/Im0 Do\nQ\n");
    offsets.push(pdf.len());
    pdf.extend_from_slice(
        format!(
            "5 0 obj\n<< /Length {} >>\nstream\n{content}endstream\nendobj\n",
            content.len()
        )
        .as_bytes(),
    );

    let xref_pos = pdf.len();
    pdf.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
    for off in &offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n"
        )
        .as_bytes(),
    );

    ensure_parent(path)?;
    std::fs::write(path, pdf).map_err(|e| format!("could not write {}: {e}", path.display()))
}

pub fn save_gif(
    path: &std::path::Path,
    frames: &[image::RgbaImage],
    fps: f32,
) -> Result<(u32, u32), String> {
    if frames.is_empty() {
        return Err("cannot encode an empty GIF".to_string());
    }
    ensure_parent(path)?;
    let file = std::fs::File::create(path)
        .map_err(|e| format!("could not create {}: {e}", path.display()))?;
    let mut encoder = image::codecs::gif::GifEncoder::new(file);
    encoder
        .set_repeat(image::codecs::gif::Repeat::Infinite)
        .map_err(|e| format!("GIF repeat setup failed: {e}"))?;
    let delay = image::Delay::from_saturating_duration(std::time::Duration::from_secs_f32(
        1.0 / fps.max(1.0),
    ));
    for frame in frames {
        let img = image::Frame::from_parts(frame.clone(), 0, 0, delay);
        encoder
            .encode_frame(img)
            .map_err(|e| format!("GIF frame encode failed: {e}"))?;
    }
    let (w, h) = frames[0].dimensions();
    Ok((w, h))
}

fn ensure_parent(path: &std::path::Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("could not create {}: {e}", parent.display()))?;
        }
    }
    Ok(())
}

fn extract_png_idat(png: &[u8]) -> Result<Vec<u8>, String> {
    if png.len() < 8 || &png[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err("internal PNG encoder did not produce a PNG".to_string());
    }
    let mut pos = 8usize;
    let mut idat = Vec::new();
    while pos + 12 <= png.len() {
        let len = u32::from_be_bytes([
            png[pos],
            png[pos + 1],
            png[pos + 2],
            png[pos + 3],
        ]) as usize;
        let kind = &png[pos + 4..pos + 8];
        let data_start = pos + 8;
        let data_end = data_start
            .checked_add(len)
            .ok_or_else(|| "invalid PNG chunk length".to_string())?;
        if data_end + 4 > png.len() {
            return Err("truncated PNG chunk".to_string());
        }
        if kind == b"IDAT" {
            idat.extend_from_slice(&png[data_start..data_end]);
        } else if kind == b"IEND" {
            break;
        }
        pos = data_end + 4;
    }
    if idat.is_empty() {
        return Err("PNG had no IDAT data".to_string());
    }
    Ok(idat)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_and_pdf_exports_are_well_formed() {
        let rgba = vec![255u8; 2 * 2 * 4];
        let png = rgba_png_bytes(2, 2, &rgba).expect("png");
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");

        let dir = std::env::temp_dir().join(format!("wordman_export_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.pdf");
        save_rgba_pdf(&path, 2, 2, &rgba).expect("pdf");
        let pdf = std::fs::read(&path).unwrap();
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(pdf.windows(4).any(|w| w == b"/Im0"));
        assert!(pdf.ends_with(b"%%EOF\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
