//! Блок `voiceover` (тип 20, версия 1): `u32 n`, затем n записей по 24 байта.

use crate::bytes::Bytes;
use crate::model::{VoiceRecord, Voiceover};
use crate::wire::{len_u32, put_u32, Cursor, Parsed};

const REST_LEN: usize = 16;

pub(crate) fn decode(data: &[u8]) -> Parsed<Voiceover> {
    let mut c = Cursor::new(data);
    let n = c.count(8 + REST_LEN)?;
    let mut records = Vec::with_capacity(n);
    for _ in 0..n {
        records.push(VoiceRecord {
            id: c.u32()?,
            value: c.u32()? as i32,
            rest: Bytes::from(c.take(REST_LEN)?),
        });
    }
    c.finish()?;
    Ok(Voiceover { records })
}

pub(crate) fn encode(v: &Voiceover) -> Parsed<Vec<u8>> {
    let mut out = Vec::with_capacity(4 + 24 * v.records.len());
    put_u32(&mut out, len_u32(v.records.len(), "реплики")?);
    for r in &v.records {
        put_u32(&mut out, r.id);
        put_u32(&mut out, r.value as u32);
        out.extend_from_slice(r.rest.as_slice());
    }
    Ok(out)
}

pub(crate) fn validate(v: &Voiceover, _orig: &Voiceover) -> Parsed<()> {
    for (i, r) in v.records.iter().enumerate() {
        if r.rest.len() != REST_LEN {
            return Err(format!("запись {i}: поле rest должно быть {REST_LEN} байт"));
        }
    }
    Ok(())
}
