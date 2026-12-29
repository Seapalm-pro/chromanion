use crate::downloads::sanitize_filename;
use base64::Engine as _;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use wry::WebView;

const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
const MAX_CAPTURE_DIM: u32 = 32_768;
const MAX_STITCHED_HEIGHT: u32 = 24_000;
const MAX_FULL_PAGE_TILES: usize = 32;
const MAX_DECODED_BYTES: usize = 256 * 1024 * 1024;
const MAX_PREVIEW_STREAM_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenshotMode {
    Region,
    Visible,
    FullPage,
}

impl ScreenshotMode {
    pub fn from_str_opt(raw: Option<&str>) -> Self {
        match raw.unwrap_or("region").to_ascii_lowercase().as_str() {
            "visible" | "viewport" | "window" => Self::Visible,
            "full_page" | "fullpage" | "full" => Self::FullPage,
            _ => Self::Region,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Region => "region",
            Self::Visible => "visible",
            Self::FullPage => "full_page",
        }
    }

    pub fn filename_slug(self) -> &'static str {
        match self {
            Self::Region => "zone",
            Self::Visible => "visible",
            Self::FullPage => "page-complete",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenshotFormat {
    Png,
    Pdf,
}

impl ScreenshotFormat {
    pub fn from_str_opt(raw: Option<&str>) -> Self {
        match raw.unwrap_or("png").to_ascii_lowercase().as_str() {
            "pdf" => Self::Pdf,
            _ => Self::Png,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Pdf => "pdf",
        }
    }

    pub fn mime_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Pdf => "application/pdf",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenshotAction {
    Save,
    SaveAs,
    CopyClipboard,
}

impl ScreenshotAction {
    pub fn from_str_opt(raw: Option<&str>) -> Self {
        match raw.unwrap_or("save").to_ascii_lowercase().as_str() {
            "copy" | "clipboard" | "copy_clipboard" => Self::CopyClipboard,
            "save_as" | "saveas" => Self::SaveAs,
            _ => Self::Save,
        }
    }
}

/// Normalized `[0.0..=1.0]` crop rectangle relative to the captured viewport backdrop image.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScreenshotRegion {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedRgba {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Fast header-only reader for a PNG image's `(width, height)`.
pub fn png_dimensions(png_bytes: &[u8]) -> Option<(u32, u32)> {
    if png_bytes.len() < 24 || png_bytes[..8] != PNG_SIGNATURE {
        return None;
    }
    if &png_bytes[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([png_bytes[16], png_bytes[17], png_bytes[18], png_bytes[19]]);
    let h = u32::from_be_bytes([png_bytes[20], png_bytes[21], png_bytes[22], png_bytes[23]]);
    if w == 0 || h == 0 || w > MAX_CAPTURE_DIM || h > MAX_CAPTURE_DIM {
        return None;
    }
    Some((w, h))
}

fn paeth_predictor(a: u8, b: u8, c: u8) -> u8 {
    let a = a as i32;
    let b = b as i32;
    let c = c as i32;
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        a as u8
    } else if pb <= pc {
        b as u8
    } else {
        c as u8
    }
}

/// Pure-Rust PNG decoder producing tightly packed 8-bit RGBA pixels.
/// Supports standard non-interlaced 8-bit PNGs (Gray, RGB, Indexed/PLTE, Gray+Alpha, RGBA)
/// and all 5 PNG scanline filters.
pub fn decode_png_rgba(png_bytes: &[u8]) -> Result<DecodedRgba, String> {
    if png_bytes.len() < 33 || png_bytes[..8] != PNG_SIGNATURE {
        return Err("Signature PNG invalide".to_string());
    }

    let mut pos = 8usize;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut bit_depth = 0u8;
    let mut color_type = 0u8;
    let mut interlace = 0u8;
    let mut got_ihdr = false;
    let mut idat = Vec::new();
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();

    while pos + 12 <= png_bytes.len() {
        let len = u32::from_be_bytes([
            png_bytes[pos],
            png_bytes[pos + 1],
            png_bytes[pos + 2],
            png_bytes[pos + 3],
        ]) as usize;
        let ctype = &png_bytes[pos + 4..pos + 8];
        let data_start = pos + 8;
        let data_end = data_start
            .checked_add(len)
            .ok_or_else(|| "Chunk PNG corrompu".to_string())?;
        if data_end + 4 > png_bytes.len() {
            return Err("Chunk PNG tronqué".to_string());
        }
        let data = &png_bytes[data_start..data_end];

        match ctype {
            b"IHDR" => {
                if len != 13 {
                    return Err("En-tête IHDR invalide".to_string());
                }
                width = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
                height = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
                bit_depth = data[8];
                color_type = data[9];
                let compression = data[10];
                let filter_method = data[11];
                interlace = data[12];
                if compression != 0 || filter_method != 0 {
                    return Err("Méthode de compression/filtre PNG non prise en charge".to_string());
                }
                got_ihdr = true;
            }
            b"PLTE" => {
                palette.clear();
                for chunk in data.chunks_exact(3) {
                    palette.push([chunk[0], chunk[1], chunk[2]]);
                }
            }
            b"tRNS" => {
                trns = data.to_vec();
            }
            b"IDAT" => {
                idat.extend_from_slice(data);
            }
            b"IEND" => break,
            _ => {}
        }

        pos = data_end + 4;
    }

    if !got_ihdr || width == 0 || height == 0 {
        return Err("PNG sans en-tête IHDR valide".to_string());
    }
    if width > MAX_CAPTURE_DIM || height > MAX_CAPTURE_DIM {
        return Err(format!("Dimensions PNG trop grandes ({width}x{height})"));
    }
    if bit_depth != 8 {
        return Err(format!("Profondeur PNG {bit_depth} bits non prise en charge"));
    }
    if interlace != 0 {
        return Err("PNG entrelacé (Adam7) non pris en charge".to_string());
    }

    let bpp: usize = match color_type {
        0 => 1, // Grayscale
        2 => 3, // RGB
        3 => 1, // Indexed
        4 => 2, // Grayscale + Alpha
        6 => 4, // RGBA
        _ => return Err(format!("Type couleur PNG {color_type} non pris en charge")),
    };

    let row_bytes = (width as usize)
        .checked_mul(bpp)
        .ok_or_else(|| "Dépassement taille ligne PNG".to_string())?;
    let expected_raw = (row_bytes + 1)
        .checked_mul(height as usize)
        .ok_or_else(|| "Dépassement taille image PNG".to_string())?;
    let out_bytes = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "Dépassement mémoire RGBA".to_string())?;
    if expected_raw > MAX_DECODED_BYTES || out_bytes > MAX_DECODED_BYTES {
        return Err("Image PNG trop volumineuse en mémoire".to_string());
    }

    let mut decoder = ZlibDecoder::new(idat.as_slice());
    let mut raw = Vec::with_capacity(expected_raw);
    decoder
        .read_to_end(&mut raw)
        .map_err(|e| format!("Échec décompression zlib PNG : {e}"))?;
    if raw.len() < expected_raw {
        return Err("Données IDAT PNG incomplètes".to_string());
    }

    let mut prev_row = vec![0u8; row_bytes];
    let mut curr_row = vec![0u8; row_bytes];
    let mut rgba = Vec::with_capacity(out_bytes);

    for y in 0..(height as usize) {
        let base = y * (row_bytes + 1);
        let filter = raw[base];
        let src = &raw[base + 1..base + 1 + row_bytes];

        match filter {
            0 => curr_row.copy_from_slice(src),
            1 => {
                for i in 0..row_bytes {
                    let left = if i >= bpp { curr_row[i - bpp] } else { 0 };
                    curr_row[i] = src[i].wrapping_add(left);
                }
            }
            2 => {
                for i in 0..row_bytes {
                    curr_row[i] = src[i].wrapping_add(prev_row[i]);
                }
            }
            3 => {
                for i in 0..row_bytes {
                    let left = if i >= bpp { curr_row[i - bpp] as u16 } else { 0 };
                    let up = prev_row[i] as u16;
                    curr_row[i] = src[i].wrapping_add(((left + up) / 2) as u8);
                }
            }
            4 => {
                for i in 0..row_bytes {
                    let left = if i >= bpp { curr_row[i - bpp] } else { 0 };
                    let up = prev_row[i];
                    let up_left = if i >= bpp { prev_row[i - bpp] } else { 0 };
                    curr_row[i] = src[i].wrapping_add(paeth_predictor(left, up, up_left));
                }
            }
            _ => return Err(format!("Filtre PNG inconnu : {filter}")),
        }

        match color_type {
            6 => rgba.extend_from_slice(&curr_row),
            2 => {
                for px in curr_row.chunks_exact(3) {
                    rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
            }
            0 => {
                for &g in &curr_row {
                    rgba.extend_from_slice(&[g, g, g, 255]);
                }
            }
            4 => {
                for px in curr_row.chunks_exact(2) {
                    rgba.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
                }
            }
            3 => {
                for &idx in &curr_row {
                    let rgb = palette.get(idx as usize).copied().unwrap_or([0, 0, 0]);
                    let a = trns.get(idx as usize).copied().unwrap_or(255);
                    rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], a]);
                }
            }
            _ => unreachable!(),
        }

        std::mem::swap(&mut prev_row, &mut curr_row);
    }

    Ok(DecodedRgba {
        width,
        height,
        pixels: rgba,
    })
}

fn push_png_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let crc_start = out.len();
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);
    let crc = crc32fast::hash(&out[crc_start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// Pure-Rust PNG encoder for 8-bit RGBA pixels.
pub fn encode_png_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("Dimensions PNG nulles".to_string());
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "Dépassement dimensions PNG".to_string())?;
    if rgba.len() != expected {
        return Err(format!(
            "Tampon RGBA invalide : attendu {expected} octets, reçu {}",
            rgba.len()
        ));
    }

    let row_bytes = (width as usize) * 4;
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    for y in 0..(height as usize) {
        encoder
            .write_all(&[0u8])
            .map_err(|e| format!("Échec encodage PNG : {e}"))?;
        let row = &rgba[y * row_bytes..(y + 1) * row_bytes];
        encoder
            .write_all(row)
            .map_err(|e| format!("Échec encodage PNG : {e}"))?;
    }
    let idat = encoder
        .finish()
        .map_err(|e| format!("Échec finalisation zlib PNG : {e}"))?;

    let mut out = Vec::with_capacity(64 + idat.len());
    out.extend_from_slice(&PNG_SIGNATURE);

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 6; // RGBA
    ihdr[10] = 0; // deflate
    ihdr[11] = 0; // standard filter
    ihdr[12] = 0; // no interlace
    push_png_chunk(&mut out, b"IHDR", &ihdr);
    push_png_chunk(&mut out, b"IDAT", &idat);
    push_png_chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

/// Crops a PNG image using exact pixel coordinates `(x, y, w, h)`.
pub fn crop_png_pixels(
    png_bytes: &[u8],
    x_px: u32,
    y_px: u32,
    w_px: u32,
    h_px: u32,
) -> Result<(Vec<u8>, u32, u32), String> {
    let decoded = decode_png_rgba(png_bytes)?;
    let x0 = x_px.min(decoded.width.saturating_sub(1));
    let y0 = y_px.min(decoded.height.saturating_sub(1));
    let max_w = decoded.width.saturating_sub(x0).max(1);
    let max_h = decoded.height.saturating_sub(y0).max(1);
    let cw = w_px.clamp(1, max_w);
    let ch = h_px.clamp(1, max_h);

    if x0 == 0 && y0 == 0 && cw == decoded.width && ch == decoded.height {
        return Ok((png_bytes.to_vec(), cw, ch));
    }

    let mut cropped = Vec::with_capacity((cw as usize) * (ch as usize) * 4);
    let src_stride = (decoded.width as usize) * 4;
    let row_len = (cw as usize) * 4;
    let x_off = (x0 as usize) * 4;
    for row in y0..(y0 + ch) {
        let start = (row as usize) * src_stride + x_off;
        cropped.extend_from_slice(&decoded.pixels[start..start + row_len]);
    }
    let out_png = encode_png_rgba(cw, ch, &cropped)?;
    Ok((out_png, cw, ch))
}

/// Crops a PNG image using normalized `[0.0..=1.0]` coordinates.
pub fn crop_png_normalized(
    png_bytes: &[u8],
    region: ScreenshotRegion,
) -> Result<(Vec<u8>, u32, u32), String> {
    let (w, h) = png_dimensions(png_bytes).ok_or_else(|| "PNG invalide".to_string())?;
    let nx = region.x.clamp(0.0, 1.0);
    let ny = region.y.clamp(0.0, 1.0);
    let nw = region.width.clamp(0.0, 1.0 - nx);
    let nh = region.height.clamp(0.0, 1.0 - ny);

    let x_px = ((nx * w as f64).round() as u32).min(w.saturating_sub(1));
    let y_px = ((ny * h as f64).round() as u32).min(h.saturating_sub(1));
    let w_px = ((nw * w as f64).round() as u32).max(1).min(w - x_px);
    let h_px = ((nh * h as f64).round() as u32).max(1).min(h - y_px);
    crop_png_pixels(png_bytes, x_px, y_px, w_px, h_px)
}

/// Converts a PNG image into a standard Windows `CF_DIB` payload (`BITMAPINFOHEADER` + bottom-up 32-bit BGRA).
pub fn png_to_dib_bytes(png_bytes: &[u8]) -> Result<(Vec<u8>, u32, u32), String> {
    let decoded = decode_png_rgba(png_bytes)?;
    let w = decoded.width;
    let h = decoded.height;
    let pixel_bytes = (w as usize) * (h as usize) * 4;
    let mut dib = Vec::with_capacity(40 + pixel_bytes);

    // BITMAPINFOHEADER (40 bytes, little-endian)
    dib.extend_from_slice(&40u32.to_le_bytes()); // biSize
    dib.extend_from_slice(&(w as i32).to_le_bytes()); // biWidth
    dib.extend_from_slice(&(h as i32).to_le_bytes()); // biHeight (positive = bottom-up)
    dib.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    dib.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    dib.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    dib.extend_from_slice(&(pixel_bytes as u32).to_le_bytes()); // biSizeImage
    dib.extend_from_slice(&3780i32.to_le_bytes()); // biXPelsPerMeter (~96 DPI)
    dib.extend_from_slice(&3780i32.to_le_bytes()); // biYPelsPerMeter (~96 DPI)
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant

    let stride = (w as usize) * 4;
    for y in (0..(h as usize)).rev() {
        let row = &decoded.pixels[y * stride..(y + 1) * stride];
        for px in row.chunks_exact(4) {
            let (r, g, b, a) = (px[0], px[1], px[2], px[3]);
            if a == 255 {
                dib.extend_from_slice(&[b, g, r, 255]);
            } else {
                // Composite partial transparency over white so legacy Win32 apps (MS Paint, etc.)
                // render cleanly while the simultaneous "PNG" clipboard format retains full alpha.
                let af = a as u16;
                let inv = 255 - af;
                let cr = ((r as u16 * af + 255 * inv) / 255) as u8;
                let cg = ((g as u16 * af + 255 * inv) / 255) as u8;
                let cb = ((b as u16 * af + 255 * inv) / 255) as u8;
                dib.extend_from_slice(&[cb, cg, cr, 255]);
            }
        }
    }

    Ok((dib, w, h))
}

/// Encodes a PNG capture into a clean, self-contained single-page PDF 1.4 document
/// sized proportionally to the captured logical CSS dimensions.
pub fn encode_png_to_pdf(png_bytes: &[u8], dpi_scale: f64) -> Result<Vec<u8>, String> {
    let decoded = decode_png_rgba(png_bytes)?;
    let w = decoded.width;
    let h = decoded.height;
    let scale = if dpi_scale.is_finite() && dpi_scale > 0.25 {
        dpi_scale
    } else {
        1.0
    };

    // Convert RGBA -> RGB24 composited over white and compress with FlateDecode
    let mut rgb = Vec::with_capacity((w as usize) * (h as usize) * 3);
    for px in decoded.pixels.chunks_exact(4) {
        let (r, g, b, a) = (px[0], px[1], px[2], px[3]);
        if a == 255 {
            rgb.extend_from_slice(&[r, g, b]);
        } else {
            let af = a as u16;
            let inv = 255 - af;
            rgb.push(((r as u16 * af + 255 * inv) / 255) as u8);
            rgb.push(((g as u16 * af + 255 * inv) / 255) as u8);
            rgb.push(((b as u16 * af + 255 * inv) / 255) as u8);
        }
    }

    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&rgb)
        .map_err(|e| format!("Échec compression PDF : {e}"))?;
    let compressed = enc
        .finish()
        .map_err(|e| format!("Échec finalisation flux PDF : {e}"))?;

    // Compute MediaBox in PDF points (1 CSS px = 0.75 pt). Clamp to PDF 1.4 max 14400 pt preserving aspect ratio.
    let mut page_w = (w as f64 / scale) * 0.75;
    let mut page_h = (h as f64 / scale) * 0.75;
    let max_dim = page_w.max(page_h);
    if max_dim > 14_400.0 {
        let ratio = 14_400.0 / max_dim;
        page_w *= ratio;
        page_h *= ratio;
    }
    page_w = page_w.max(1.0);
    page_h = page_h.max(1.0);

    let content_stream = format!("q\n{page_w:.2} 0 0 {page_h:.2} 0 0 cm\n/Im0 Do\nQ\n");

    let mut pdf = Vec::with_capacity(1024 + compressed.len());
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let mut offsets = [0usize; 6];

    offsets[1] = pdf.len();
    pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    offsets[2] = pdf.len();
    pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");

    offsets[3] = pdf.len();
    let obj3 = format!(
        "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_w:.2} {page_h:.2}] /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>\nendobj\n"
    );
    pdf.extend_from_slice(obj3.as_bytes());

    offsets[4] = pdf.len();
    let obj4_head = format!(
        "4 0 obj\n<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
        compressed.len()
    );
    pdf.extend_from_slice(obj4_head.as_bytes());
    pdf.extend_from_slice(&compressed);
    pdf.extend_from_slice(b"\nendstream\nendobj\n");

    offsets[5] = pdf.len();
    let obj5 = format!(
        "5 0 obj\n<< /Length {} >>\nstream\n{content_stream}endstream\nendobj\n",
        content_stream.len()
    );
    pdf.extend_from_slice(obj5.as_bytes());

    let xref_offset = pdf.len();
    pdf.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
    for offset in &offsets[1..=5] {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    let trailer = format!(
        "trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n"
    );
    pdf.extend_from_slice(trailer.as_bytes());
    Ok(pdf)
}

/// Generates a clean, filesystem-safe screenshot filename like
/// `capture-example.com-page-complete-20261229-145502.png`.
pub fn build_screenshot_filename(
    page_url: &str,
    page_title: &str,
    mode: ScreenshotMode,
    format: ScreenshotFormat,
) -> String {
    let host_or_title = extract_label_slug(page_url, page_title);
    let stamp = format_utc_timestamp();
    let raw = format!(
        "capture-{host_or_title}-{}-{stamp}.{}",
        mode.filename_slug(),
        format.extension()
    );
    sanitize_filename(&raw)
}

fn extract_label_slug(page_url: &str, page_title: &str) -> String {
    let raw = if let Some(rest) = page_url.strip_prefix("chromanion://") {
        let seg = rest
            .split(['/', '#', '?'])
            .next()
            .unwrap_or("chromanion")
            .trim();
        format!("chromanion-{seg}")
    } else if let Some((_, after)) = page_url.split_once("://") {
        let host = after
            .split(['/', '?', '#'])
            .next()
            .unwrap_or("")
            .split(':')
            .next()
            .unwrap_or("")
            .trim_start_matches("www.");
        if !host.is_empty() {
            host.to_string()
        } else {
            page_title.to_string()
        }
    } else {
        page_title.to_string()
    };

    let mut slug = String::with_capacity(raw.len().min(36));
    let mut prev_dash = false;
    for ch in raw.chars() {
        if slug.len() >= 32 {
            break;
        }
        if ch.is_ascii_alphanumeric() || ch == '.' || ch == '-' || ch == '_' {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
    }
    let trimmed = slug.trim_matches(['-', '.', '_']);
    if trimmed.is_empty() {
        "page".to_string()
    } else {
        trimmed.to_string()
    }
}

fn format_utc_timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Civil date from Unix days (Howard Hinnant's algorithm)
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hh = rem / 3_600;
    let mm = (rem % 3_600) / 60;
    let ss = rem % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}{m:02}{d:02}-{hh:02}{mm:02}{ss:02}")
}

/// Copies a PNG screenshot onto the native Windows clipboard in BOTH `CF_DIB` (universal Win32)
/// and `"PNG"` (alpha-preserving modern apps) formats.
pub fn copy_png_to_clipboard(png_bytes: &[u8]) -> Result<(u32, u32), String> {
    let (dib, w, h) = png_to_dib_bytes(png_bytes)?;
    #[cfg(target_os = "windows")]
    {
        native::copy_dib_and_png_clipboard(&dib, png_bytes)?;
        Ok((w, h))
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = dib;
        Ok((w, h))
    }
}

/// Opens a native Windows Save File dialog so the user can choose a destination path.
pub fn pick_save_screenshot_path(
    owner_hwnd: isize,
    default_dir: &Path,
    suggested_name: &str,
    format: ScreenshotFormat,
) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        native::pick_save_path_win32(owner_hwnd, default_dir, suggested_name, format)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (owner_hwnd, default_dir, suggested_name, format);
        None
    }
}

/// Captures the visible viewport of a WebView as PNG bytes (CDP `Page.captureScreenshot`
/// with automatic fallback to `ICoreWebView2::CapturePreview(PNG)`).
pub fn capture_visible_png<F>(webview: &WebView, on_done: F)
where
    F: FnOnce(Result<Vec<u8>, String>) + 'static,
{
    #[cfg(target_os = "windows")]
    {
        native::capture_visible_png_com(webview, on_done);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = webview;
        on_done(Err("Capture non prise en charge sur cette plateforme".to_string()));
    }
}

/// Single viewport tile captured during scroll-and-stitch full-page capture.
#[derive(Debug, Clone)]
pub struct CapturedTile {
    pub png_bytes: Vec<u8>,
    pub actual_y: f64,
    pub viewport_h: f64,
    /// When scrolling an inner container (`overflow-y: auto`), normalized `[0..1]` vertical band
    /// of that container within the (post-crop) tile image.
    pub container_band: Option<(f64, f64)>,
}

/// Optional logical-pixel crop `(vx, vy, vw, vh, win_w, win_h)` used when capturing an internal
/// `chromanion://` page hosted inside `shell_webview`.
pub type LogicalViewportCrop = (f64, f64, f64, f64, f64, f64);

pub fn apply_logical_viewport_crop(
    png_bytes: Vec<u8>,
    crop_logical: Option<LogicalViewportCrop>,
) -> Result<Vec<u8>, String> {
    let Some((vx, vy, vw, vh, win_w, win_h)) = crop_logical else {
        return Ok(png_bytes);
    };
    let Some((img_w, img_h)) = png_dimensions(&png_bytes) else {
        return Ok(png_bytes);
    };
    if win_w <= 1.0 || win_h <= 1.0 {
        return Ok(png_bytes);
    }
    let sx = (img_w as f64) / win_w;
    let sy = (img_h as f64) / win_h;
    let x_px = (vx * sx).round().max(0.0) as u32;
    let y_px = (vy * sy).round().max(0.0) as u32;
    let w_px = (vw * sx).round().max(1.0) as u32;
    let h_px = (vh * sy).round().max(1.0) as u32;
    crop_png_pixels(&png_bytes, x_px, y_px, w_px, h_px).map(|(b, _, _)| b)
}

/// Stitches vertically scrolled viewport PNG tiles seamlessly into a single full-page PNG.
/// Handles both standard document scrolling (`container_band == None`) and inner scrollable
/// containers (`container_band == Some((top_norm, bottom_norm))`), arbitrary DPI/zoom ratios,
/// and exact overlap removal on the final tile.
pub fn stitch_vertical_tiles(
    tiles: &[CapturedTile],
    crop_logical: Option<LogicalViewportCrop>,
) -> Result<Vec<u8>, String> {
    if tiles.is_empty() {
        return Err("Aucune tuile capturée".to_string());
    }
    if tiles.len() == 1 {
        return apply_logical_viewport_crop(tiles[0].png_bytes.clone(), crop_logical);
    }

    let mut decoded_tiles: Vec<DecodedRgba> = Vec::with_capacity(tiles.len());
    for tile in tiles {
        let cropped = apply_logical_viewport_crop(tile.png_bytes.clone(), crop_logical)?;
        decoded_tiles.push(decode_png_rgba(&cropped)?);
    }

    let out_w = decoded_tiles[0].width;
    let tile0_h = decoded_tiles[0].height;
    let stride = (out_w as usize) * 4;
    let band = tiles[0].container_band;

    let mut out_rgba: Vec<u8> = Vec::with_capacity(stride * (tile0_h as usize) * tiles.len().min(6));
    let mut out_h: u32 = 0;

    let append_rows = |dst: &mut Vec<u8>,
                       cur_h: &mut u32,
                       src: &DecodedRgba,
                       row_start: u32,
                       row_end: u32| {
        let r0 = row_start.min(src.height);
        let r1 = row_end.min(src.height);
        if r1 <= r0 || *cur_h >= MAX_STITCHED_HEIGHT {
            return;
        }
        let max_add = MAX_STITCHED_HEIGHT.saturating_sub(*cur_h);
        let count = (r1 - r0).min(max_add);
        let src_stride = (src.width as usize) * 4;
        let copy_bytes = stride.min(src_stride);
        for y in r0..(r0 + count) {
            let start = (y as usize) * src_stride;
            dst.extend_from_slice(&src.pixels[start..start + copy_bytes]);
            if copy_bytes < stride {
                dst.resize(dst.len() + (stride - copy_bytes), 255);
            }
        }
        *cur_h += count;
    };

    if let Some((t_norm, b_norm)) = band {
        let top_px = ((t_norm.clamp(0.0, 1.0) * tile0_h as f64).round() as u32)
            .min(tile0_h.saturating_sub(1));
        let bottom_px = ((b_norm.clamp(0.0, 1.0) * tile0_h as f64).round() as u32)
            .clamp(top_px + 1, tile0_h);
        let container_h_px = bottom_px - top_px;
        let px_per_css = (container_h_px as f64) / tiles[0].viewport_h.max(1.0);

        // Tile 0: everything from top of page through bottom of scroll container
        append_rows(&mut out_rgba, &mut out_h, &decoded_tiles[0], 0, bottom_px);

        let mut prev_y = tiles[0].actual_y;
        let mut prev_vp_h = tiles[0].viewport_h;

        for idx in 1..decoded_tiles.len() {
            let cur_y = tiles[idx].actual_y;
            let overlap_css = (prev_y + prev_vp_h - cur_y).max(0.0);
            let skip_top = (overlap_css * px_per_css).round().max(0.0) as u32;
            if skip_top < container_h_px {
                let r_start = top_px + skip_top;
                let r_end = bottom_px.min(decoded_tiles[idx].height);
                append_rows(&mut out_rgba, &mut out_h, &decoded_tiles[idx], r_start, r_end);
            }
            prev_y = cur_y;
            prev_vp_h = tiles[idx].viewport_h;
        }

        // Footer below the scroll container from the final tile
        if let Some(last) = decoded_tiles.last() {
            if bottom_px < last.height {
                append_rows(&mut out_rgba, &mut out_h, last, bottom_px, last.height);
            }
        }
    } else {
        let px_per_css = (tile0_h as f64) / tiles[0].viewport_h.max(1.0);
        append_rows(&mut out_rgba, &mut out_h, &decoded_tiles[0], 0, tile0_h);

        let mut prev_y = tiles[0].actual_y;
        let mut prev_vp_h = tiles[0].viewport_h;

        for idx in 1..decoded_tiles.len() {
            let cur_y = tiles[idx].actual_y;
            let cur_tile = &decoded_tiles[idx];
            let overlap_css = (prev_y + prev_vp_h - cur_y).max(0.0);
            let skip_top = (overlap_css * px_per_css).round().max(0.0) as u32;
            if skip_top < cur_tile.height {
                append_rows(
                    &mut out_rgba,
                    &mut out_h,
                    cur_tile,
                    skip_top,
                    cur_tile.height,
                );
            }
            prev_y = cur_y;
            prev_vp_h = tiles[idx].viewport_h;
        }
    }

    if out_h == 0 {
        return Err("Image assemblée vide".to_string());
    }
    encode_png_rgba(out_w, out_h, &out_rgba)
}

/// Captures the full scrollable page of a WebView as PNG bytes using a production
/// scroll-and-stitch engine (handles sticky/fixed headers, lazy-loaded images, inner SPA
/// scroll containers, HiDPI/zoom, and tall documents without GPU texture truncation).
pub fn capture_full_page_png<F>(webview: &WebView, on_done: F)
where
    F: FnOnce(Result<Vec<u8>, String>) + Send + 'static,
{
    capture_full_page_png_with_crop(webview, None, on_done);
}

/// Same as `capture_full_page_png`, with an optional `crop_logical` rectangle for internal
/// `chromanion://` pages hosted inside `shell_webview`.
pub fn capture_full_page_png_with_crop<F>(
    webview: &WebView,
    crop_logical: Option<LogicalViewportCrop>,
    on_done: F,
) where
    F: FnOnce(Result<Vec<u8>, String>) + Send + 'static,
{
    #[cfg(target_os = "windows")]
    {
        native::capture_full_page_png_com(webview, crop_logical, on_done);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (webview, crop_logical);
        on_done(Err("Capture non prise en charge sur cette plateforme".to_string()));
    }
}

/// Renders the full webpage as a native selectable-text vector PDF via CDP `Page.printToPDF`
/// (`printBackground: true`, standard A4 margins).
pub fn capture_page_pdf<F>(webview: &WebView, on_done: F)
where
    F: FnOnce(Result<Vec<u8>, String>) + 'static,
{
    #[cfg(target_os = "windows")]
    {
        native::capture_page_pdf_com(webview, on_done);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = webview;
        on_done(Err("Export PDF non pris en charge sur cette plateforme".to_string()));
    }
}

fn parse_cdp_base64_data(result_json: &str) -> Result<Vec<u8>, String> {
    let val: serde_json::Value =
        serde_json::from_str(result_json).map_err(|e| format!("Réponse CDP invalide : {e}"))?;
    let b64 = val
        .get("data")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Réponse CDP sans champ 'data'".to_string())?;
    base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| format!("Décodage base64 CDP impossible : {e}"))
}

fn parse_cdp_eval_json(result_json: &str) -> Option<serde_json::Value> {
    let root: serde_json::Value = serde_json::from_str(result_json).ok()?;
    let res = root.get("result")?;
    let val = res.get("value")?;
    if let Some(s) = val.as_str() {
        serde_json::from_str::<serde_json::Value>(s).ok()
    } else if val.is_object() {
        Some(val.clone())
    } else {
        None
    }
}

fn build_prepare_full_page_js(crop_logical: Option<LogicalViewportCrop>) -> String {
    let scope_json = match crop_logical {
        Some((vx, vy, vw, vh, _, _)) => serde_json::json!({
            "x": vx, "y": vy, "w": vw, "h": vh
        })
        .to_string(),
        None => "null".to_string(),
    };
    PREPARE_FULL_PAGE_JS_TEMPLATE.replace("__SCOPE_RECT__", &scope_json)
}

const PREPARE_FULL_PAGE_JS_TEMPLATE: &str = r#"(() => {
  try {
    if (window.__chromanionFullCap && typeof window.__chromanionFullCap.cleanup === "function") {
      try { window.__chromanionFullCap.cleanup(); } catch (_) {}
    }
    const scope = __SCOPE_RECT__;
    const dpr = Math.max(1, Number(window.devicePixelRatio || 1));
    const vpW = Math.max(1, window.innerWidth || document.documentElement.clientWidth || 1);
    const vpH = Math.max(1, window.innerHeight || document.documentElement.clientHeight || 1);

    let kind = "window";
    let targetEl = null;
    let totalCssH = vpH;
    let stepCssH = vpH;
    let containerBand = null;

    const findBestInnerScroller = (minX, minY, boxW, boxH) => {
      let best = null;
      let bestScore = 0;
      const rootNode = scope ? (document.getElementById("content-slot") || document.body) : document.body;
      if (!rootNode) return null;
      const nodes = rootNode.querySelectorAll("main, section, article, [role='main'], div");
      const limit = Math.min(nodes.length, 900);
      for (let i = 0; i < limit; i++) {
        const el = nodes[i];
        const ch = el.clientHeight;
        const sh = el.scrollHeight;
        if (sh <= ch + 24 || ch < Math.max(120, boxH * 0.35)) continue;
        const r = el.getBoundingClientRect();
        if (r.width < boxW * 0.35 || r.height < boxH * 0.35) continue;
        if (r.right < minX + 10 || r.left > minX + boxW - 10) continue;
        if (r.bottom < minY + 10 || r.top > minY + boxH - 10) continue;
        const cs = getComputedStyle(el);
        if (cs.display === "none" || cs.visibility === "hidden" || parseFloat(cs.opacity || "1") === 0) continue;
        const oy = cs.overflowY;
        if (oy !== "auto" && oy !== "scroll" && oy !== "overlay") continue;
        // Verify element is actually scrollable
        const prevTop = el.scrollTop;
        el.scrollTop = prevTop === 0 ? 2 : prevTop - 1;
        const moved = Math.abs(el.scrollTop - prevTop) > 0.1;
        el.scrollTop = prevTop;
        if (!moved) continue;
        const area = r.width * r.height;
        const score = area * (1 + Math.min(4, sh / Math.max(1, ch)));
        if (score > bestScore) {
          bestScore = score;
          best = el;
        }
      }
      return best;
    };

    if (scope) {
      const inner = findBestInnerScroller(scope.x, scope.y, scope.w, scope.h);
      if (inner) {
        const r = inner.getBoundingClientRect();
        kind = "element";
        targetEl = inner;
        totalCssH = inner.scrollHeight;
        stepCssH = Math.max(1, inner.clientHeight);
        const topNorm = Math.max(0, Math.min(1, (r.top - scope.y) / Math.max(1, scope.h)));
        const botNorm = Math.max(topNorm + 0.01, Math.min(1, (r.bottom - scope.y) / Math.max(1, scope.h)));
        containerBand = [topNorm, botNorm];
      } else {
        kind = "single";
        totalCssH = scope.h;
        stepCssH = scope.h;
      }
    } else {
      const doc = document.scrollingElement || document.documentElement;
      const bodyH = document.body ? document.body.scrollHeight : 0;
      const docH = Math.max(doc ? doc.scrollHeight : 0, document.documentElement ? document.documentElement.scrollHeight : 0, bodyH);
      if (docH > vpH + 4) {
        kind = "window";
        totalCssH = docH;
        stepCssH = vpH;
      } else {
        const inner = findBestInnerScroller(0, 0, vpW, vpH);
        if (inner) {
          const r = inner.getBoundingClientRect();
          kind = "element";
          targetEl = inner;
          totalCssH = inner.scrollHeight;
          stepCssH = Math.max(1, inner.clientHeight);
          const topNorm = Math.max(0, Math.min(1, r.top / vpH));
          const botNorm = Math.max(topNorm + 0.01, Math.min(1, r.bottom / vpH));
          containerBand = [topNorm, botNorm];
        } else {
          kind = "single";
          totalCssH = vpH;
          stepCssH = vpH;
        }
      }
    }

    const origScrollX = window.scrollX || 0;
    const origScrollY = window.scrollY || 0;
    const origElTop = targetEl ? targetEl.scrollTop : 0;

    // Disable smooth scrolling temporarily and add an airtight class that hides fixed/sticky
    // elements AND all of their descendants (even children with explicit `visibility: visible`).
    let styleEl = document.getElementById("__chromanion_sc_style");
    if (!styleEl) {
      styleEl = document.createElement("style");
      styleEl.id = "__chromanion_sc_style";
      styleEl.textContent = [
        "html, body, * { scroll-behavior: auto !important; }",
        ".__chromanion_sc_hidden, .__chromanion_sc_hidden * { visibility: hidden !important; opacity: 0 !important; transition: none !important; animation: none !important; pointer-events: none !important; }",
      ].join("\n");
      (document.head || document.documentElement).appendChild(styleEl);
    }

    const hiddenEls = new Set();
    const isAncestorOrSelf = (candidate, node) => {
      let cur = node;
      while (cur) {
        if (cur === candidate) return true;
        cur = cur.parentElement;
      }
      return false;
    };

    const setFixedHidden = (hide) => {
      if (!hide) {
        for (const el of hiddenEls) {
          try { el.classList.remove("__chromanion_sc_hidden"); } catch (_) {}
        }
        hiddenEls.clear();
        return false;
      }
      const rootNode = scope ? (document.getElementById("content-slot") || document.body) : document.body;
      if (!rootNode) return false;
      const all = rootNode.querySelectorAll("*");
      const limit = Math.min(all.length, 5000);
      let newlyHidden = false;
      for (let i = 0; i < limit; i++) {
        const el = all[i];
        if (hiddenEls.has(el)) continue;
        if (targetEl && isAncestorOrSelf(el, targetEl)) continue;
        const cs = getComputedStyle(el);
        const pos = cs.position;
        if (pos !== "fixed" && pos !== "sticky") continue;
        if (cs.display === "none") continue;
        const r = el.getBoundingClientRect();
        if (r.width <= 0 || r.height <= 0) continue;
        // Keep full-screen backdrop layers (e.g. fixed wallpaper covering >= 85% viewport height)
        if (r.height >= vpH * 0.85) continue;
        if (pos === "sticky") {
          // Only hide sticky headers/footers/bars that are stuck near viewport edges
          const nearTop = r.top <= 140 && r.height < vpH * 0.45;
          const nearBot = r.bottom >= vpH - 140 && r.height < vpH * 0.45;
          if (!nearTop && !nearBot) continue;
        }
        el.classList.add("__chromanion_sc_hidden");
        hiddenEls.add(el);
        newlyHidden = true;
      }
      return newlyHidden;
    };

    const waitPaint = () => new Promise((resolve) => {
      let done = false;
      const finish = () => { if (!done) { done = true; resolve(); } };
      setTimeout(finish, 110);
      requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(finish, 45)));
    });

    const waitVisibleImages = () => new Promise((resolve) => {
      const pending = [];
      const imgs = document.images || [];
      for (let i = 0; i < imgs.length && pending.length < 16; i++) {
        const img = imgs[i];
        if (img.complete) continue;
        const r = img.getBoundingClientRect();
        if (r.bottom < -50 || r.top > vpH + 50 || r.width === 0) continue;
        pending.push(new Promise((res) => {
          const onDone = () => {
            img.removeEventListener("load", onDone);
            img.removeEventListener("error", onDone);
            res();
          };
          img.addEventListener("load", onDone, { once: true });
          img.addEventListener("error", onDone, { once: true });
        }));
      }
      if (!pending.length) {
        resolve();
        return;
      }
      let settled = false;
      const doneAll = () => { if (!settled) { settled = true; resolve(); } };
      setTimeout(doneAll, 320);
      Promise.all(pending).then(() => setTimeout(doneAll, 30));
    });

    window.__chromanionFullCap = {
      async scrollTo(targetY, hideFixed) {
        setFixedHidden(!!hideFixed);
        if (kind === "element" && targetEl) {
          targetEl.scrollTop = Math.max(0, targetY);
        } else if (kind === "window") {
          window.scrollTo({ left: origScrollX, top: Math.max(0, targetY), behavior: "instant" });
        }
        await waitPaint();
        // Catch any navbar/widget that became position:fixed/sticky only AFTER scroll handlers ran
        if (hideFixed && setFixedHidden(true)) {
          await waitPaint();
        }
        await waitVisibleImages();
        const curY = (kind === "element" && targetEl)
          ? targetEl.scrollTop
          : (window.scrollY || (document.scrollingElement ? document.scrollingElement.scrollTop : 0) || 0);
        const curScrollH = (kind === "element" && targetEl)
          ? targetEl.scrollHeight
          : Math.max(
              document.scrollingElement ? document.scrollingElement.scrollHeight : 0,
              document.documentElement ? document.documentElement.scrollHeight : 0,
              document.body ? document.body.scrollHeight : 0
            );
        const curStepH = (kind === "element" && targetEl)
          ? Math.max(1, targetEl.clientHeight)
          : Math.max(1, window.innerHeight || document.documentElement.clientHeight || 1);
        return JSON.stringify({
          actualY: curY,
          scrollHeight: curScrollH,
          viewportH: curStepH,
        });
      },
      cleanup() {
        setFixedHidden(false);
        try {
          const st = document.getElementById("__chromanion_sc_style");
          if (st) st.remove();
        } catch (_) {}
        try {
          if (kind === "element" && targetEl) {
            targetEl.scrollTop = origElTop;
          } else if (kind === "window") {
            window.scrollTo({ left: origScrollX, top: origScrollY, behavior: "instant" });
          }
        } catch (_) {}
        try { delete window.__chromanionFullCap; } catch (_) {}
        return "ok";
      },
    };

    return JSON.stringify({
      kind,
      totalCssH,
      stepCssH,
      dpr,
      containerBand,
    });
  } catch (err) {
    return JSON.stringify({ error: String(err && err.message ? err.message : err) });
  }
})();"#;

#[cfg(target_os = "windows")]
mod native {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;
    use webview2_com::{
        CallDevToolsProtocolMethodCompletedHandler, CapturePreviewCompletedHandler,
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2, COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
        },
    };
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::Com::{
        IStream, StructuredStorage::CreateStreamOnHGlobal, STREAM_SEEK_SET,
    };
    use wry::WebViewExtWindows;

    fn capture_preview_png_com<F>(wv: ICoreWebView2, on_done: F)
    where
        F: FnOnce(Result<Vec<u8>, String>) + 'static,
    {
        let stream: IStream =
            match unsafe { CreateStreamOnHGlobal(HGLOBAL(std::ptr::null_mut()), true) } {
                Ok(s) => s,
                Err(e) => {
                    on_done(Err(format!("CreateStreamOnHGlobal a échoué : {e}")));
                    return;
                }
            };

        let cb = Rc::new(RefCell::new(Some(on_done)));
        let cb_for_handler = Rc::clone(&cb);
        let stream_for_cb = stream.clone();
        let handler = CapturePreviewCompletedHandler::create(Box::new(move |hr| {
            let res = if hr.is_ok() {
                unsafe {
                    let mut new_pos = 0u64;
                    if stream_for_cb
                        .Seek(0, STREAM_SEEK_SET, Some(&mut new_pos))
                        .is_ok()
                    {
                        let mut out = Vec::new();
                        let mut buf = [0u8; 16384];
                        let mut overflow = false;
                        loop {
                            let mut read_bytes: u32 = 0;
                            let rhr = stream_for_cb.Read(
                                buf.as_mut_ptr() as *mut core::ffi::c_void,
                                buf.len() as u32,
                                Some(&mut read_bytes),
                            );
                            if rhr.is_err() || read_bytes == 0 {
                                break;
                            }
                            let n = (read_bytes as usize).min(buf.len());
                            if out.len().saturating_add(n) > MAX_PREVIEW_STREAM_BYTES {
                                overflow = true;
                                break;
                            }
                            out.extend_from_slice(&buf[..n]);
                        }
                        if overflow || out.is_empty() {
                            Err("CapturePreview PNG vide ou trop volumineuse".to_string())
                        } else {
                            Ok(out)
                        }
                    } else {
                        Err("Impossible de lire le flux CapturePreview".to_string())
                    }
                }
            } else {
                Err("WebView2 CapturePreview a échoué".to_string())
            };
            if let Some(f) = cb_for_handler.borrow_mut().take() {
                f(res);
            }
            Ok(())
        }));

        if unsafe {
            wv.CapturePreview(
                COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
                &stream,
                &handler,
            )
        }
        .is_err()
        {
            if let Some(f) = cb.borrow_mut().take() {
                f(Err("Appel WebView2 CapturePreview impossible".to_string()));
            }
        }
    }

    fn capture_viewport_tile_com<F>(wv: ICoreWebView2, on_done: F)
    where
        F: FnOnce(Result<Vec<u8>, String>) + 'static,
    {
        let wv_fallback = wv.clone();
        let method = HSTRING::from("Page.captureScreenshot");
        let params = HSTRING::from(r#"{"format":"png","fromSurface":true}"#);

        let cb = Rc::new(RefCell::new(Some(on_done)));
        let cb_for_handler = Rc::clone(&cb);
        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
            move |hr, result_json| {
                let parsed = if hr.is_ok() && !result_json.is_empty() {
                    parse_cdp_base64_data(&result_json).ok()
                } else {
                    None
                };
                if let Some(f) = cb_for_handler.borrow_mut().take() {
                    if let Some(bytes) = parsed {
                        f(Ok(bytes));
                    } else {
                        capture_preview_png_com(wv_fallback.clone(), f);
                    }
                }
                Ok(())
            },
        ));

        if unsafe {
            wv.CallDevToolsProtocolMethod(
                PCWSTR(method.as_ptr()),
                PCWSTR(params.as_ptr()),
                &handler,
            )
        }
        .is_err()
        {
            if let Some(f) = cb.borrow_mut().take() {
                capture_preview_png_com(wv, f);
            }
        }
    }

    pub fn capture_visible_png_com<F>(webview: &WebView, on_done: F)
    where
        F: FnOnce(Result<Vec<u8>, String>) + 'static,
    {
        capture_viewport_tile_com(webview.webview(), on_done);
    }

    fn eval_cdp_js<F>(wv: &ICoreWebView2, expr: &str, await_promise: bool, on_done: F)
    where
        F: FnOnce(Option<serde_json::Value>) + 'static,
    {
        let method = HSTRING::from("Runtime.evaluate");
        let params_str = serde_json::json!({
            "expression": expr,
            "returnByValue": true,
            "awaitPromise": await_promise,
        })
        .to_string();
        let params = HSTRING::from(params_str);

        let cb = Rc::new(RefCell::new(Some(on_done)));
        let cb_for_handler = Rc::clone(&cb);
        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
            move |hr, result_json| {
                let parsed = if hr.is_ok() && !result_json.is_empty() {
                    parse_cdp_eval_json(&result_json)
                } else {
                    None
                };
                if let Some(f) = cb_for_handler.borrow_mut().take() {
                    f(parsed);
                }
                Ok(())
            },
        ));

        if unsafe {
            wv.CallDevToolsProtocolMethod(
                PCWSTR(method.as_ptr()),
                PCWSTR(params.as_ptr()),
                &handler,
            )
        }
        .is_err()
        {
            if let Some(f) = cb.borrow_mut().take() {
                f(None);
            }
        }
    }

    struct FullPageSession {
        wv: ICoreWebView2,
        crop_logical: Option<LogicalViewportCrop>,
        target_total_css_h: f64,
        max_total_css_h: f64,
        step_css_h: f64,
        container_band: Option<(f64, f64)>,
        tiles: Vec<CapturedTile>,
        on_done: Option<Box<dyn FnOnce(Result<Vec<u8>, String>) + Send>>,
    }

    fn finish_full_page_session(session: Rc<RefCell<FullPageSession>>, early_err: Option<String>) {
        let wv = session.borrow().wv.clone();
        eval_cdp_js(
            &wv,
            "window.__chromanionFullCap && window.__chromanionFullCap.cleanup()",
            false,
            move |_| {
                let (tiles, crop_logical, on_done) = {
                    let mut s = session.borrow_mut();
                    (
                        std::mem::take(&mut s.tiles),
                        s.crop_logical,
                        s.on_done.take(),
                    )
                };
                let Some(cb) = on_done else {
                    return;
                };
                if let Some(err) = early_err {
                    if tiles.is_empty() {
                        cb(Err(err));
                        return;
                    }
                }
                if tiles.is_empty() {
                    cb(Err("Aucune tuile capturée".to_string()));
                    return;
                }
                std::thread::spawn(move || {
                    let stitched = stitch_vertical_tiles(&tiles, crop_logical);
                    cb(stitched);
                });
            },
        );
    }

    fn step_full_page_session(session: Rc<RefCell<FullPageSession>>, desired_y: f64) {
        let (wv, tile_idx, container_band) = {
            let s = session.borrow();
            (s.wv.clone(), s.tiles.len(), s.container_band)
        };
        let hide_fixed = if tile_idx > 0 { "true" } else { "false" };
        let expr = format!(
            "window.__chromanionFullCap && window.__chromanionFullCap.scrollTo({desired_y:.2}, {hide_fixed})"
        );
        let session_next = Rc::clone(&session);
        eval_cdp_js(&wv, &expr, true, move |val_opt| {
            let Some(val) = val_opt else {
                finish_full_page_session(
                    session_next,
                    Some("Impossible de faire défiler la page".to_string()),
                );
                return;
            };
            let actual_y = val
                .get("actualY")
                .and_then(|v| v.as_f64())
                .unwrap_or(desired_y)
                .max(0.0);
            let live_scroll_h = val
                .get("scrollHeight")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let live_vp_h = val
                .get("viewportH")
                .and_then(|v| v.as_f64())
                .unwrap_or_else(|| session_next.borrow().step_css_h)
                .max(1.0);

            // If scrolling did not advance at all past the previous tile, we reached the bottom
            let stuck_at_bottom = {
                let s = session_next.borrow();
                s.tiles
                    .last()
                    .map(|prev| actual_y <= prev.actual_y + 0.75)
                    .unwrap_or(false)
            };
            if stuck_at_bottom {
                finish_full_page_session(session_next, None);
                return;
            }

            let wv_cap = session_next.borrow().wv.clone();
            let session_after_cap = Rc::clone(&session_next);
            capture_viewport_tile_com(wv_cap, move |png_res| {
                let png_bytes = match png_res {
                    Ok(b) => b,
                    Err(e) => {
                        finish_full_page_session(session_after_cap, Some(e));
                        return;
                    }
                };

                let next_desired: Option<f64> = {
                    let mut s = session_after_cap.borrow_mut();
                    s.step_css_h = live_vp_h;
                    if live_scroll_h > s.target_total_css_h {
                        // Allow bounded growth from lazy images while capping infinite feeds
                        s.target_total_css_h = live_scroll_h.min(s.max_total_css_h);
                    } else if live_scroll_h > live_vp_h && live_scroll_h < s.target_total_css_h {
                        s.target_total_css_h = live_scroll_h;
                    }
                    s.tiles.push(CapturedTile {
                        png_bytes,
                        actual_y,
                        viewport_h: live_vp_h,
                        container_band,
                    });

                    let covered = actual_y + live_vp_h;
                    if covered >= s.target_total_css_h - 1.5 || s.tiles.len() >= MAX_FULL_PAGE_TILES
                    {
                        None
                    } else {
                        let raw_next = actual_y + live_vp_h;
                        let max_scroll_top = (s.target_total_css_h - live_vp_h).max(0.0);
                        Some(raw_next.min(max_scroll_top))
                    }
                };

                if let Some(next_y) = next_desired {
                    step_full_page_session(session_after_cap, next_y);
                } else {
                    finish_full_page_session(session_after_cap, None);
                }
            });
        });
    }

    pub fn capture_full_page_png_com<F>(
        webview: &WebView,
        crop_logical: Option<LogicalViewportCrop>,
        on_done: F,
    ) where
        F: FnOnce(Result<Vec<u8>, String>) + Send + 'static,
    {
        let wv = webview.webview();
        let wv_prep = wv.clone();
        let prep_js = build_prepare_full_page_js(crop_logical);
        let cb_box: Rc<RefCell<Option<Box<dyn FnOnce(Result<Vec<u8>, String>) + Send>>>> =
            Rc::new(RefCell::new(Some(Box::new(on_done))));
        let cb_for_prep = Rc::clone(&cb_box);

        eval_cdp_js(&wv, &prep_js, false, move |val_opt| {
            let Some(cb) = cb_for_prep.borrow_mut().take() else {
                return;
            };
            let parsed = val_opt.and_then(|v| {
                if v.get("error").is_some() {
                    return None;
                }
                let kind = v.get("kind")?.as_str()?.to_string();
                let total_css_h = v.get("totalCssH")?.as_f64()?;
                let step_css_h = v.get("stepCssH")?.as_f64()?.max(1.0);
                let dpr = v.get("dpr").and_then(|d| d.as_f64()).unwrap_or(1.0).max(1.0);
                let container_band = v.get("containerBand").and_then(|arr| {
                    let a = arr.as_array()?;
                    if a.len() == 2 {
                        Some((a[0].as_f64()?, a[1].as_f64()?))
                    } else {
                        None
                    }
                });
                Some((kind, total_css_h, step_css_h, dpr, container_band))
            });

            let Some((kind, total_css_h, step_css_h, dpr, container_band)) = parsed else {
                // Non-DOM page (e.g. built-in PDF viewer / raw image): capture visible viewport directly
                let wv_fb = wv_prep.clone();
                capture_viewport_tile_com(wv_fb, move |res| {
                    std::thread::spawn(move || {
                        cb(res.and_then(|b| apply_logical_viewport_crop(b, crop_logical)));
                    });
                });
                return;
            };

            if kind == "single" || total_css_h <= step_css_h + 2.0 {
                let wv_clean = wv_prep.clone();
                eval_cdp_js(
                    &wv_clean,
                    "window.__chromanionFullCap && window.__chromanionFullCap.cleanup()",
                    false,
                    move |_| {
                        capture_viewport_tile_com(wv_prep, move |res| {
                            std::thread::spawn(move || {
                                cb(res.and_then(|b| apply_logical_viewport_crop(b, crop_logical)));
                            });
                        });
                    },
                );
                return;
            }

            let max_total_css_h = ((MAX_STITCHED_HEIGHT as f64) / dpr).max(step_css_h * 2.0);
            let target_total_css_h = total_css_h.min(max_total_css_h);

            let session = Rc::new(RefCell::new(FullPageSession {
                wv: wv_prep,
                crop_logical,
                target_total_css_h,
                max_total_css_h,
                step_css_h,
                container_band,
                tiles: Vec::new(),
                on_done: Some(cb),
            }));
            step_full_page_session(session, 0.0);
        });
    }

    pub fn capture_page_pdf_com<F>(webview: &WebView, on_done: F)
    where
        F: FnOnce(Result<Vec<u8>, String>) + 'static,
    {
        let wv = webview.webview();
        let method = HSTRING::from("Page.printToPDF");
        let params_str = serde_json::json!({
            "printBackground": true,
            "preferCSSPageSize": false,
            "paperWidth": 8.27,
            "paperHeight": 11.69,
            "marginTop": 0.35,
            "marginBottom": 0.35,
            "marginLeft": 0.35,
            "marginRight": 0.35
        })
        .to_string();
        let params = HSTRING::from(params_str);

        let cb = Rc::new(RefCell::new(Some(on_done)));
        let cb_for_handler = Rc::clone(&cb);
        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
            move |hr, result_json| {
                if let Some(f) = cb_for_handler.borrow_mut().take() {
                    if hr.is_ok() && !result_json.is_empty() {
                        f(parse_cdp_base64_data(&result_json));
                    } else {
                        f(Err("Export PDF CDP indisponible".to_string()));
                    }
                }
                Ok(())
            },
        ));

        if unsafe {
            wv.CallDevToolsProtocolMethod(
                PCWSTR(method.as_ptr()),
                PCWSTR(params.as_ptr()),
                &handler,
            )
        }
        .is_err()
        {
            if let Some(f) = cb.borrow_mut().take() {
                f(Err("Appel CDP Page.printToPDF impossible".to_string()));
            }
        }
    }

    pub fn copy_dib_and_png_clipboard(dib: &[u8], png_bytes: &[u8]) -> Result<(), String> {
        use windows_sys::Win32::Foundation::GlobalFree;
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW,
            SetClipboardData,
        };
        use windows_sys::Win32::System::Memory::{
            GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
        };

        const CF_DIB: u32 = 8;

        unsafe {
            let mut opened = false;
            for _ in 0..6 {
                if OpenClipboard(std::ptr::null_mut()) != 0 {
                    opened = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(12));
            }
            if !opened {
                return Err("Presse-papiers Windows temporairement verrouillé".to_string());
            }

            let _ = EmptyClipboard();

            let mut set_any = false;

            // 1. Universal Win32 CF_DIB (Paint, Word, PowerShell Get-Clipboard -Format Image, etc.)
            let h_dib = GlobalAlloc(GMEM_MOVEABLE, dib.len());
            if !h_dib.is_null() {
                let ptr = GlobalLock(h_dib) as *mut u8;
                if !ptr.is_null() {
                    std::ptr::copy_nonoverlapping(dib.as_ptr(), ptr, dib.len());
                    let _ = GlobalUnlock(h_dib);
                    if !SetClipboardData(CF_DIB, h_dib).is_null() {
                        set_any = true;
                    } else {
                        let _ = GlobalFree(h_dib);
                    }
                } else {
                    let _ = GlobalFree(h_dib);
                }
            }

            // 2. Registered "PNG" format (Discord, Slack, Chrome, Figma, Office — lossless + alpha)
            let png_name: Vec<u16> = "PNG\0".encode_utf16().collect();
            let png_fmt = RegisterClipboardFormatW(png_name.as_ptr());
            if png_fmt != 0 && !png_bytes.is_empty() {
                let h_png = GlobalAlloc(GMEM_MOVEABLE, png_bytes.len());
                if !h_png.is_null() {
                    let ptr = GlobalLock(h_png) as *mut u8;
                    if !ptr.is_null() {
                        std::ptr::copy_nonoverlapping(png_bytes.as_ptr(), ptr, png_bytes.len());
                        let _ = GlobalUnlock(h_png);
                        if !SetClipboardData(png_fmt, h_png).is_null() {
                            set_any = true;
                        } else {
                            let _ = GlobalFree(h_png);
                        }
                    } else {
                        let _ = GlobalFree(h_png);
                    }
                }
            }

            let _ = CloseClipboard();
            if set_any {
                Ok(())
            } else {
                Err("Impossible d'écrire l'image dans le presse-papiers".to_string())
            }
        }
    }

    pub fn pick_save_path_win32(
        owner_hwnd: isize,
        default_dir: &Path,
        suggested_name: &str,
        format: ScreenshotFormat,
    ) -> Option<PathBuf> {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::UI::Controls::Dialogs::{
            GetSaveFileNameW, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST,
            OPENFILENAMEW,
        };

        let _ = std::fs::create_dir_all(default_dir);

        let filter: Vec<u16> = match format {
            ScreenshotFormat::Png => "Images PNG (*.png)\0*.png\0Tous les fichiers (*.*)\0*.*\0\0"
                .encode_utf16()
                .collect(),
            ScreenshotFormat::Pdf => {
                "Documents PDF (*.pdf)\0*.pdf\0Tous les fichiers (*.*)\0*.*\0\0"
                    .encode_utf16()
                    .collect()
            }
        };
        let def_ext: Vec<u16> = format!("{}\0", format.extension()).encode_utf16().collect();
        let init_dir: Vec<u16> = default_dir
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let title: Vec<u16> = "Enregistrer la capture d'écran\0".encode_utf16().collect();

        let mut file_buf = vec![0u16; 4096];
        let name_wide: Vec<u16> = sanitize_filename(suggested_name).encode_utf16().collect();
        let copy_len = name_wide.len().min(file_buf.len() - 1);
        file_buf[..copy_len].copy_from_slice(&name_wide[..copy_len]);

        let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = owner_hwnd as HWND;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = file_buf.as_mut_ptr();
        ofn.nMaxFile = file_buf.len() as u32;
        ofn.lpstrInitialDir = init_dir.as_ptr();
        ofn.lpstrTitle = title.as_ptr();
        ofn.lpstrDefExt = def_ext.as_ptr();
        ofn.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

        let ok = unsafe { GetSaveFileNameW(&mut ofn) };
        if ok == 0 {
            return None;
        }
        let nul = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
        let selected = String::from_utf16_lossy(&file_buf[..nul]);
        if selected.trim().is_empty() {
            None
        } else {
            Some(PathBuf::from(selected))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_rgba_image(w: u32, h: u32) -> Vec<u8> {
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                rgba.push(((x * 37) % 256) as u8);
                rgba.push(((y * 53) % 256) as u8);
                rgba.push((((x + y) * 19) % 256) as u8);
                rgba.push(if x == 0 && y == 0 { 128 } else { 255 });
            }
        }
        rgba
    }

    #[test]
    fn png_roundtrip_and_dimensions_work() {
        let rgba = sample_rgba_image(16, 12);
        let png = encode_png_rgba(16, 12, &rgba).expect("encode png");
        assert_eq!(png_dimensions(&png), Some((16, 12)));

        let decoded = decode_png_rgba(&png).expect("decode png");
        assert_eq!(decoded.width, 16);
        assert_eq!(decoded.height, 12);
        assert_eq!(decoded.pixels, rgba);
    }

    #[test]
    fn crop_png_normalized_extracts_exact_subrect() {
        let rgba = sample_rgba_image(20, 10);
        let png = encode_png_rgba(20, 10, &rgba).unwrap();

        let (cropped_png, cw, ch) = crop_png_normalized(
            &png,
            ScreenshotRegion {
                x: 0.25,
                y: 0.2,
                width: 0.5,
                height: 0.6,
            },
        )
        .expect("crop png");
        assert_eq!((cw, ch), (10, 6));

        let decoded = decode_png_rgba(&cropped_png).unwrap();
        assert_eq!((decoded.width, decoded.height), (10, 6));
        // Top-left pixel of cropped image corresponds to (5, 2) of original
        let orig_idx = ((2 * 20 + 5) * 4) as usize;
        assert_eq!(&decoded.pixels[0..4], &rgba[orig_idx..orig_idx + 4]);
    }

    #[test]
    fn png_to_dib_builds_valid_bottom_up_32bit_bitmap() {
        // 2x2 image: top-left red, top-right green, bottom-left blue, bottom-right semi-transparent black
        let rgba = vec![
            255, 0, 0, 255, 0, 255, 0, 255, // row 0 (top)
            0, 0, 255, 255, 0, 0, 0, 0, // row 1 (bottom)
        ];
        let png = encode_png_rgba(2, 2, &rgba).unwrap();
        let (dib, w, h) = png_to_dib_bytes(&png).expect("dib");
        assert_eq!((w, h), (2, 2));
        assert_eq!(dib.len(), 40 + 2 * 2 * 4);
        assert_eq!(u32::from_le_bytes([dib[0], dib[1], dib[2], dib[3]]), 40);
        assert_eq!(i32::from_le_bytes([dib[4], dib[5], dib[6], dib[7]]), 2);
        assert_eq!(i32::from_le_bytes([dib[8], dib[9], dib[10], dib[11]]), 2);
        // Bottom row comes first in DIB: blue (BGRA = 255,0,0,255), transparent->white (255,255,255,255)
        assert_eq!(&dib[40..44], &[255, 0, 0, 255]);
        assert_eq!(&dib[44..48], &[255, 255, 255, 255]);
        // Top row comes second: red (BGRA = 0,0,255,255), green (BGRA = 0,255,0,255)
        assert_eq!(&dib[48..52], &[0, 0, 255, 255]);
        assert_eq!(&dib[52..56], &[0, 255, 0, 255]);
    }

    #[test]
    fn encode_png_to_pdf_produces_valid_pdf_structure() {
        let rgba = sample_rgba_image(80, 60);
        let png = encode_png_rgba(80, 60, &rgba).unwrap();
        let pdf = encode_png_to_pdf(&png, 1.0).expect("encode pdf");
        assert!(pdf.starts_with(b"%PDF-1.4\n"));
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/Subtype /Image"));
        assert!(text.contains("/Width 80 /Height 60"));
        assert!(text.contains("xref\n0 6\n"));
        assert!(text.ends_with("%%EOF\n"));
    }

    #[test]
    fn build_screenshot_filename_sanitizes_and_uses_correct_extension() {
        let f1 = build_screenshot_filename(
            "https://www.example.com/articles/1",
            "Article",
            ScreenshotMode::FullPage,
            ScreenshotFormat::Pdf,
        );
        assert!(f1.starts_with("capture-example.com-page-complete-"));
        assert!(f1.ends_with(".pdf"));

        let f2 = build_screenshot_filename(
            "chromanion://settings#resources",
            "Paramètres",
            ScreenshotMode::Region,
            ScreenshotFormat::Png,
        );
        assert!(f2.starts_with("capture-chromanion-settings-zone-"));
        assert!(f2.ends_with(".png"));
    }

    #[test]
    fn parse_cdp_eval_json_extracts_stringified_payload() {
        let payload = r#"{"result":{"type":"string","value":"{\"kind\":\"window\",\"totalCssH\":2400}"}}"#;
        let v = parse_cdp_eval_json(payload).expect("parsed eval json");
        assert_eq!(v.get("kind").and_then(|s| s.as_str()), Some("window"));
        assert_eq!(v.get("totalCssH").and_then(|n| n.as_f64()), Some(2400.0));
        assert!(parse_cdp_eval_json("{}").is_none());
    }

    fn solid_band_png(w: u32, h: u32, color: [u8; 4]) -> Vec<u8> {
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..(w * h) {
            rgba.extend_from_slice(&color);
        }
        encode_png_rgba(w, h, &rgba).unwrap()
    }

    #[test]
    fn stitch_vertical_tiles_removes_overlap_accurately_at_hidpi() {
        // Viewport = 80 CSS px, physical tile height = 100 px (1.25x DPI).
        // Total page = 210 CSS px -> 262.5 -> 263 px.
        // Tile 0: y=0 (rows 0..100, red)
        // Tile 1: y=80 (rows 0..100, green) -> 0 overlap -> +100 rows
        // Tile 2: y=130 (rows 0..100, top 37.5->38 overlap green, bottom 62 rows blue) -> +62 rows
        let t0 = CapturedTile {
            png_bytes: solid_band_png(10, 100, [255, 0, 0, 255]),
            actual_y: 0.0,
            viewport_h: 80.0,
            container_band: None,
        };
        let t1 = CapturedTile {
            png_bytes: solid_band_png(10, 100, [0, 255, 0, 255]),
            actual_y: 80.0,
            viewport_h: 80.0,
            container_band: None,
        };
        let mut t2_rgba = Vec::with_capacity(10 * 100 * 4);
        for y in 0..100 {
            let col = if y < 38 {
                [0, 255, 0, 255]
            } else {
                [0, 0, 255, 255]
            };
            for _ in 0..10 {
                t2_rgba.extend_from_slice(&col);
            }
        }
        let t2 = CapturedTile {
            png_bytes: encode_png_rgba(10, 100, &t2_rgba).unwrap(),
            actual_y: 130.0,
            viewport_h: 80.0,
            container_band: None,
        };

        let stitched = stitch_vertical_tiles(&[t0, t1, t2], None).expect("stitch");
        let dec = decode_png_rgba(&stitched).expect("decode stitched");
        assert_eq!(dec.width, 10);
        assert_eq!(dec.height, 262);
        // Row 0 -> red, Row 100 -> green, Row 200 -> blue
        assert_eq!(&dec.pixels[0..4], &[255, 0, 0, 255]);
        assert_eq!(&dec.pixels[(100 * 10 * 4)..(100 * 10 * 4 + 4)], &[0, 255, 0, 255]);
        assert_eq!(&dec.pixels[(200 * 10 * 4)..(200 * 10 * 4 + 4)], &[0, 0, 255, 255]);
    }

    #[test]
    fn stitch_vertical_tiles_supports_inner_scroll_container_with_header_and_footer() {
        // 100px tall viewport: rows 0..20 = header (gray), rows 20..80 = inner scroller (60px), rows 80..100 = footer (yellow)
        let make_frame = |body_col: [u8; 4]| {
            let mut rgba = Vec::with_capacity(8 * 100 * 4);
            for y in 0..100 {
                let c = if y < 20 {
                    [100, 100, 100, 255]
                } else if y < 80 {
                    body_col
                } else {
                    [255, 255, 0, 255]
                };
                for _ in 0..8 {
                    rgba.extend_from_slice(&c);
                }
            }
            encode_png_rgba(8, 100, &rgba).unwrap()
        };

        let t0 = CapturedTile {
            png_bytes: make_frame([255, 0, 0, 255]),
            actual_y: 0.0,
            viewport_h: 60.0,
            container_band: Some((0.2, 0.8)),
        };
        let t1 = CapturedTile {
            png_bytes: make_frame([0, 0, 255, 255]),
            actual_y: 60.0,
            viewport_h: 60.0,
            container_band: Some((0.2, 0.8)),
        };

        let stitched = stitch_vertical_tiles(&[t0, t1], None).expect("stitch container");
        let dec = decode_png_rgba(&stitched).expect("decode");
        // Expected: 20 header + 60 red + 60 blue + 20 footer = 160 px
        assert_eq!((dec.width, dec.height), (8, 160));
        assert_eq!(&dec.pixels[0..4], &[100, 100, 100, 255]); // header
        assert_eq!(&dec.pixels[(25 * 8 * 4)..(25 * 8 * 4 + 4)], &[255, 0, 0, 255]); // first body
        assert_eq!(&dec.pixels[(90 * 8 * 4)..(90 * 8 * 4 + 4)], &[0, 0, 255, 255]); // second body
        assert_eq!(&dec.pixels[(145 * 8 * 4)..(145 * 8 * 4 + 4)], &[255, 255, 0, 255]); // footer
    }
}
