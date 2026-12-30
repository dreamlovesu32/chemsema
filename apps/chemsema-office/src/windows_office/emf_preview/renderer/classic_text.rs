//! EMF+ Dual retains DrawString in floating point but generates the companion
//! ExtTextOutW in integer device pixels. Keep the selected font, shaping and
//! text records native. Give the latter a local coordinate system which maps
//! the recorded baseline and em height back to the same layout as DrawString.
use super::CHEMDRAW_EMF_PAGE_SCALE;
use std::collections::BTreeMap;
use windows_sys::Win32::Graphics::Gdi::*;

#[derive(Debug, Clone, Default)]
pub(super) struct Layouts(BTreeMap<[u32; 2], Vec<Layout>>);

#[derive(Debug, Clone)]
struct Layout {
    text: Vec<u8>,
    baseline: [f32; 2],
    em: f32,
}

impl Layouts {
    pub(super) fn record(&mut self, text: &[u16], x: f32, top: f32, ascent: f32, em: f32) {
        let baseline = [x, top + ascent].map(|n| n * CHEMDRAW_EMF_PAGE_SCALE);
        let em = em * CHEMDRAW_EMF_PAGE_SCALE;
        if baseline.iter().all(|v| v.is_finite()) && em.is_finite() && em > 0.0 {
            self.0
                .entry([x.to_bits(), top.to_bits()])
                .or_default()
                .push(Layout {
                    text: text.iter().flat_map(|c| c.to_le_bytes()).collect(),
                    baseline,
                    em,
                });
        }
    }

    // Match the original DrawString by its exact floating layout rectangle
    // and UTF-16 data, never by looking for a nearby chemical label.
    fn draw_string(&mut self, comment: &[u8]) -> Option<Layout> {
        const DRAW_STRING: u16 = 0x401c;
        if comment.get(12..16)? != b"EMF+" {
            return None;
        }
        let mut records = comment.get(16..12usize.checked_add(word(comment, 8)? as usize)?)?;
        let mut result = None;
        while !records.is_empty() {
            let size = word(records, 4)? as usize;
            if size < 12 {
                return None;
            }
            let rec = records.get(..size)?;
            if word(rec, 0)? as u16 == DRAW_STRING {
                let key = [word(rec, 24)?, word(rec, 28)?];
                let len = (word(rec, 20)? as usize).checked_mul(2)?;
                let text = rec.get(40..40usize.checked_add(len)?)?;
                let candidates = self.0.get_mut(&key)?;
                let i = candidates.iter().position(|r| r.text == text)?;
                result = Some(candidates.remove(i));
            }
            records = &records[size..];
        }
        result
    }
}

impl Layout {
    fn transform(&self, rec: &[u8], height: f32) -> Option<[f32; 6]> {
        // A fallback/substitute font can split the text into several records.
        // Keep those, glyph-index text and explicitly clipped runs intact.
        if height <= 0.0 || word(rec, 52)? != 0 {
            return None;
        }
        let offset = word(rec, 48)? as usize;
        let len = (word(rec, 44)? as usize).checked_mul(2)?;
        if rec.get(offset..offset.checked_add(len)?)? != self.text {
            return None;
        }
        let x = word(rec, 36)? as i32 as f32;
        let y = word(rec, 40)? as i32 as f32;
        let [tx, ty] = self.baseline;
        let s = self.em / height;
        Some([s, 0., 0., s, tx - x * s, ty - y * s])
    }
}

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn encode_records(mut data: &[u8], mut layouts: Layouts) -> Option<Vec<u8>> {
    if word(data, 0)? != EMR_HEADER || word(data, 48)? as usize != data.len() {
        return None;
    }
    let count = word(data, 52)?;
    let mut out = Vec::with_capacity(data.len());
    let mut fonts = BTreeMap::new();
    let mut selected = None;
    let mut align = 0;
    let mut pending = None;
    let mut extra = 0u32;
    while !data.is_empty() {
        let size = word(data, 4)? as usize;
        if size < 8 || size % 4 != 0 {
            return None;
        }
        let rec = data.get(..size)?;
        data = &data[size..];
        match word(rec, 0)? {
            EMR_GDICOMMENT => pending = layouts.draw_string(rec),
            EMR_EXTCREATEFONTINDIRECTW => {
                fonts.insert(word(rec, 8)?, -(word(rec, 12)? as i32 as f32));
            }
            EMR_SELECTOBJECT => {
                if let Some(h) = fonts.get(&word(rec, 8)?) {
                    selected = Some(*h);
                }
            }
            EMR_DELETEOBJECT => {
                fonts.remove(&word(rec, 8)?);
            }
            EMR_SETTEXTALIGN => align = word(rec, 8)?,
            EMR_EXTTEXTOUTW if align == TA_BASELINE => {
                if let Some(matrix) = pending.take().and_then(|run| run.transform(rec, selected?)) {
                    // Save the enclosing map and clip. Left multiplication
                    // preserves any transform already installed by the reader.
                    for w in [EMR_SAVEDC, 8, EMR_MODIFYWORLDTRANSFORM, 36] {
                        out.extend(w.to_le_bytes());
                    }
                    for v in matrix {
                        out.extend(v.to_le_bytes());
                    }
                    out.extend(MWT_LEFTMULTIPLY.to_le_bytes());
                    // offDx=0 asks the destination DC for natural advances
                    // instead of reusing rounded recording-device advances.
                    let origin = out.len();
                    out.extend(rec);
                    out.get_mut(origin + 72..origin + 76)?.fill(0);
                    for w in [EMR_RESTOREDC, 12, u32::MAX] {
                        out.extend(w.to_le_bytes());
                    }
                    extra = extra.checked_add(3)?;
                    continue;
                }
            }
            _ => {}
        }
        out.extend(rec);
    }
    if extra == 0 {
        return None;
    }
    let size = u32::try_from(out.len()).ok()?;
    out[48..52].copy_from_slice(&size.to_le_bytes());
    out[52..56].copy_from_slice(&count.checked_add(extra)?.to_le_bytes());
    Some(out)
}

// Only called on our own newly recorded metafile. Failure leaves the original
// GDI+ handle intact, including its unmodified classic representation.
pub(super) unsafe fn encode(handle: HENHMETAFILE, layouts: Layouts) -> Option<HENHMETAFILE> {
    if layouts.0.is_empty() {
        return None;
    }
    let size = GetEnhMetaFileBits(handle, 0, std::ptr::null_mut());
    if size == 0 {
        return None;
    }
    let mut raw = vec![0; size as usize];
    if GetEnhMetaFileBits(handle, size, raw.as_mut_ptr()) != size {
        return None;
    }
    let bytes = encode_records(&raw, layouts)?;
    let result = SetEnhMetaFileBits(bytes.len() as u32, bytes.as_ptr());
    (!result.is_null()).then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classic_text_preserves_fractional_anchor_and_em_at_multiple_dpis() {
        for dpi in [96., 144., 192.] {
            let em = 10.0_f32 * dpi / 72.;
            let baseline = [15.43_f32 * dpi / 72., 27.66_f32 * dpi / 72.];
            let layout = Layout {
                text: vec![65, 0, 66, 0],
                baseline,
                em,
            };
            let mut rec = vec![0u8; 80];
            let [x, y] = baseline.map(f32::round);
            for (at, val) in [(36, x as u32), (40, y as u32), (44, 2), (48, 76)] {
                rec[at..at + 4].copy_from_slice(&val.to_le_bytes());
            }
            rec[76..].copy_from_slice(&layout.text);
            let [sx, _, _, sy, dx, dy] = layout.transform(&rec, em.round()).unwrap();
            assert!((sx * x + dx - baseline[0]).abs() < 1e-5);
            assert!((sy * y + dy - baseline[1]).abs() < 1e-5);
            assert!((sy * em.round() - em).abs() < 1e-5);
            rec[52] = ETO_GLYPH_INDEX as u8;
            assert!(layout.transform(&rec, em.round()).is_none());
            rec[52] = 0;
            rec[76] = 67;
            assert!(layout.transform(&rec, em.round()).is_none());
        }
    }

    #[test]
    fn incomplete_native_records_are_not_reencoded() {
        let mut data = vec![0u8; 88];
        data[0] = EMR_HEADER as u8;
        data[48] = 88;
        for size in [0, 4, 90, 128] {
            data[4] = size;
            assert!(encode_records(&data, Layouts::default()).is_none());
        }
    }
}
