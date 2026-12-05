//! Картинки для сборки: PNG, WebP и уменьшение (`форматы/текстуры.md`, разделы 4 и 8).

use std::ffi::c_void;
use std::io::Cursor;

use crate::error::{AssetError, Result};

fn bad<T>(what: impl Into<String>) -> Result<T> {
    Err(AssetError::Image(what.into()))
}

fn check_size(pixels: &[u8], width: u32, height: u32, channels: usize) -> Result<()> {
    let need = (width as usize).checked_mul(height as usize).and_then(|n| n.checked_mul(channels));
    if width == 0 || height == 0 || need != Some(pixels.len()) {
        return bad(format!("{} байт не подходят к размеру {width}×{height} при {channels} каналах", pixels.len()));
    }
    Ok(())
}

/// PNG RGBA 8 бит. Сжатие быстрое: сверка идёт по пикселям, а не по байтам файла.
pub fn encode_png_rgba8(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>> {
    check_size(rgba, width, height, 4)?;
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let fail = |e: png::EncodingError| AssetError::Image(format!("запись PNG: {e}"));
    let mut writer = encoder.write_header().map_err(fail)?;
    writer.write_image_data(rgba).map_err(fail)?;
    writer.finish().map_err(fail)?;
    Ok(out)
}

/// Читает PNG с 8 битами на канал в RGBA: ширина, высота, пиксели. Серый и RGB дополняются
/// (альфа 255). PNG с 16 битами — ошибка: молча терять младший байт нельзя.
pub fn decode_png_rgba8(file: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    let fail = |e: png::DecodingError| AssetError::Image(format!("чтение PNG: {e}"));
    let mut decoder = png::Decoder::new(Cursor::new(file));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().map_err(fail)?;
    let Some(size) = reader.output_buffer_size() else {
        return bad("PNG слишком велик");
    };
    let mut buf = vec![0u8; size];
    let info = reader.next_frame(&mut buf).map_err(fail)?;
    buf.truncate(info.buffer_size());
    if info.bit_depth != png::BitDepth::Eight {
        return bad("PNG не 8 бит на канал");
    }
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        png::ColorType::Grayscale => buf.iter().flat_map(|&v| [v, v, v, 255]).collect(),
        png::ColorType::GrayscaleAlpha => buf.chunks_exact(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        png::ColorType::Indexed => return bad("PNG с палитрой не раскрылся"),
    };
    Ok((info.width, info.height, rgba))
}

/// Пиксели для WebP: с альфой (4 байта на пиксель) или без (3 байта).
#[derive(Clone, Copy, Debug)]
pub enum WebpPixels<'a> {
    Rgba(&'a [u8]),
    Rgb(&'a [u8]),
}

/// WebP с потерями через libwebp: preset default, method 4, остальное по умолчанию.
/// С этими настройками получаются те же байты, что были у файлов программы.
/// `quality` — 0…100, `alpha_quality` — 0…100 (для картинки без альфы не влияет).
pub fn encode_webp(pixels: WebpPixels<'_>, width: u32, height: u32, quality: f32, alpha_quality: i32) -> Result<Vec<u8>> {
    use libwebp_sys::*;
    const MAX_SIDE: u32 = 16383;
    if width > MAX_SIDE || height > MAX_SIDE {
        return bad(format!("WebP: сторона больше {MAX_SIDE} ({width}×{height})"));
    }
    let (data, channels) = match pixels {
        WebpPixels::Rgba(d) => (d, 4),
        WebpPixels::Rgb(d) => (d, 3),
    };
    check_size(data, width, height, channels)?;
    let Ok(mut config) = WebPConfig::new() else {
        return bad("WebP: не удалось создать настройки");
    };
    config.quality = quality;
    config.alpha_quality = alpha_quality;
    config.method = 4;
    // SAFETY: настройки и картинка созданы функциями libwebp и живут до конца блока; буфер
    // пикселей проверен на длину width × height × каналы; картинка и память писателя
    // освобождаются на всех путях выхода после их создания.
    unsafe {
        if WebPValidateConfig(&config) == 0 {
            return bad(format!("WebP: недопустимые настройки (quality {quality}, alpha_quality {alpha_quality})"));
        }
        let Ok(mut picture) = WebPPicture::new() else {
            return bad("WebP: не удалось создать картинку");
        };
        picture.width = width as i32;
        picture.height = height as i32;
        picture.use_argb = 0;
        let stride = (width as usize * channels) as i32;
        let imported = match pixels {
            WebpPixels::Rgba(_) => WebPPictureImportRGBA(&mut picture, data.as_ptr(), stride),
            WebpPixels::Rgb(_) => WebPPictureImportRGB(&mut picture, data.as_ptr(), stride),
        };
        if imported == 0 {
            WebPPictureFree(&mut picture);
            return bad("WebP: не хватило памяти на картинку");
        }
        let mut writer: WebPMemoryWriter = std::mem::zeroed();
        WebPMemoryWriterInit(&mut writer);
        picture.writer = Some(WebPMemoryWrite);
        picture.custom_ptr = &mut writer as *mut WebPMemoryWriter as *mut c_void;
        let result = if WebPEncode(&config, &mut picture) != 0 {
            Ok(std::slice::from_raw_parts(writer.mem, writer.size).to_vec())
        } else {
            bad(format!("WebP: кодировщик отказал, код {:?}", picture.error_code))
        };
        WebPPictureFree(&mut picture);
        WebPMemoryWriterClear(&mut writer);
        result
    }
}

/// Уменьшение «вписать в квадрат» `side × side`: фильтр Lanczos3 с умножением на альфу,
/// картинка по центру, поля прозрачные. Вход и выход — RGBA 8 бит.
pub fn resize_contain(rgba: &[u8], width: u32, height: u32, side: u32) -> Result<Vec<u8>> {
    use fast_image_resize as fr;
    check_size(rgba, width, height, 4)?;
    if side == 0 {
        return bad("уменьшение: нулевая сторона");
    }
    let scale = (side as f64 / width as f64).min(side as f64 / height as f64);
    let fit = |x: u32| ((x as f64 * scale).round() as u32).clamp(1, side);
    let (nw, nh) = (fit(width), fit(height));
    let fail = |e: String| AssetError::Image(format!("уменьшение: {e}"));
    let src = fr::images::Image::from_vec_u8(width, height, rgba.to_vec(), fr::PixelType::U8x4)
        .map_err(|e| fail(e.to_string()))?;
    let mut dst = fr::images::Image::new(nw, nh, fr::PixelType::U8x4);
    let options = fr::ResizeOptions::new().resize_alg(fr::ResizeAlg::Convolution(fr::FilterType::Lanczos3));
    fr::Resizer::new().resize(&src, &mut dst, &options).map_err(|e| fail(e.to_string()))?;
    let small = dst.buffer();
    let (side, nw, nh) = (side as usize, nw as usize, nh as usize);
    let mut out = vec![0u8; side * side * 4];
    let (ox, oy) = ((side - nw) / 2, (side - nh) / 2);
    for y in 0..nh {
        out[((y + oy) * side + ox) * 4..][..nw * 4].copy_from_slice(&small[y * nw * 4..][..nw * 4]);
    }
    Ok(out)
}
