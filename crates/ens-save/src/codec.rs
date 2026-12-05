//! Сжатие тел блоков (zstd).

use crate::error::Result;
#[cfg(any(feature = "native-zstd", feature = "pure-zstd"))]
use crate::error::SaveError;

/// Вид кадра zstd, которым было сжато исходное тело.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameMode {
    /// Размер данных записан в заголовке кадра (сжатие одним вызовом).
    Sized,
    /// Размер не записан (поточное сжатие).
    Streaming,
}

impl FrameMode {
    /// Определить вид по байтам кадра (байт описания кадра идёт после сигнатуры).
    pub fn of_frame(frame: &[u8]) -> FrameMode {
        match frame.get(4) {
            Some(d) if d & 0xE0 != 0 => FrameMode::Sized,
            _ => FrameMode::Streaming,
        }
    }
}

/// Кодек сжатия. `mode` — пожелание: кодек, не умеющий писать размер,
/// вправе отдать кадр без него.
///
/// Для записи файла на диск годится только кодек, который пишет кадры так же, как игра
/// (уровень 3, размер в кадре там, где он был): это [`NativeZstd`]. Результат сборки
/// с другим кодеком — только для тестов и предпросмотра.
///
/// `decompress` обязан вернуть ошибку, если кадр не занимает тело целиком или
/// распакованные данные больше [`MAX_UNPACKED`].
pub trait Codec {
    fn decompress(&self, frame: &[u8]) -> Result<Vec<u8>>;
    fn compress(&self, data: &[u8], mode: FrameMode) -> Result<Vec<u8>>;
}

/// Уровень сжатия, которым пишет игра.
pub const ZSTD_LEVEL: i32 = 3;

/// Предел размера распакованного тела. Самое большое тело в известных файлах — 1,6 МиБ.
pub const MAX_UNPACKED: usize = 64 * 1024 * 1024;

/// Прочитать распакованные данные, но не больше предела.
#[cfg(any(feature = "native-zstd", feature = "pure-zstd"))]
fn read_limited(mut source: impl std::io::Read) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut out = Vec::new();
    source
        .by_ref()
        .take(MAX_UNPACKED as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|e| SaveError::Codec(e.to_string()))?;
    if out.len() > MAX_UNPACKED {
        return Err(SaveError::Codec(format!(
            "распакованное тело больше {} МиБ",
            MAX_UNPACKED >> 20
        )));
    }
    Ok(out)
}

#[cfg(any(feature = "native-zstd", feature = "pure-zstd"))]
fn check_magic(frame: &[u8]) -> Result<()> {
    if frame.len() < 4 || frame[..4] != [0x28, 0xB5, 0x2F, 0xFD] {
        return Err(SaveError::Codec(
            "тело не начинается с сигнатуры zstd".into(),
        ));
    }
    Ok(())
}

/// libzstd: уровень 3, без контрольной суммы кадра.
#[cfg(feature = "native-zstd")]
#[derive(Clone, Copy, Debug, Default)]
pub struct NativeZstd;

#[cfg(feature = "native-zstd")]
impl Codec for NativeZstd {
    fn decompress(&self, frame: &[u8]) -> Result<Vec<u8>> {
        check_magic(frame)?;
        // Декодер читает кадры до конца входа: лишние байты после кадра дают ошибку.
        let dec = zstd::stream::Decoder::new(frame).map_err(|e| SaveError::Codec(e.to_string()))?;
        read_limited(dec)
    }

    fn compress(&self, data: &[u8], mode: FrameMode) -> Result<Vec<u8>> {
        use std::io::Write;
        let fail = |e: std::io::Error| SaveError::Codec(e.to_string());
        match mode {
            FrameMode::Sized => zstd::bulk::compress(data, ZSTD_LEVEL).map_err(fail),
            FrameMode::Streaming => {
                let mut enc = zstd::stream::Encoder::new(Vec::new(), ZSTD_LEVEL).map_err(fail)?;
                enc.write_all(data).map_err(fail)?;
                enc.finish().map_err(fail)
            }
        }
    }
}

/// zstd на чистом Rust: кадр всегда без размера и без контрольной суммы, сжатие слабее
/// уровня 3. Игра пишет иначе, поэтому собранный этим кодеком файл — только для тестов
/// и предпросмотра (сборка под WASM), **не для записи на диск**.
#[cfg(feature = "pure-zstd")]
#[derive(Clone, Copy, Debug, Default)]
pub struct PureZstd;

#[cfg(feature = "pure-zstd")]
impl Codec for PureZstd {
    fn decompress(&self, frame: &[u8]) -> Result<Vec<u8>> {
        check_magic(frame)?;
        let mut source = frame;
        let dec = ruzstd::decoding::StreamingDecoder::new(&mut source)
            .map_err(|e| SaveError::Codec(e.to_string()))?;
        let out = read_limited(dec)?;
        if !source.is_empty() {
            return Err(SaveError::Codec(format!(
                "после кадра zstd осталось {} лишних байт",
                source.len()
            )));
        }
        Ok(out)
    }

    fn compress(&self, data: &[u8], _mode: FrameMode) -> Result<Vec<u8>> {
        Ok(ruzstd::encoding::compress_to_vec(
            data,
            ruzstd::encoding::CompressionLevel::Fastest,
        ))
    }
}

/// Кодек по умолчанию для текущей сборки.
#[cfg(feature = "native-zstd")]
pub type DefaultCodec = NativeZstd;
/// Кодек по умолчанию для текущей сборки.
#[cfg(all(feature = "pure-zstd", not(feature = "native-zstd")))]
pub type DefaultCodec = PureZstd;
