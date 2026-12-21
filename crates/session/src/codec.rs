//! Convert terminal traffic at the transport boundary. Leave UTF-8 (including
//! escape sequences and arbitrary control bytes) untouched by default.
use anyhow::{Result, bail, ensure};
use encoding_rs::{Encoding, UTF_8};
use std::sync::Arc;

#[derive(Clone)]
pub enum Charset {
    Standard(&'static Encoding),
    Single(Arc<[char; 256]>),
}

impl Charset {
    pub fn new(name: &str) -> Result<Self> {
        let label = match name {
            "CP936" | "EUC-CN" => "GBK",
            "CP949" => "EUC-KR",
            "CP950" | "Big5-HKSCS" => "Big5",
            // CP808 is the euro update to DOS Cyrillic (CP866).
            "CP808" => {
                let mut table = ['�'; 256];
                let bytes = std::array::from_fn::<_, 256, _>(|i| i as u8);
                let (text, _) = encoding_rs::IBM866.decode_without_bom_handling(&bytes);
                for (slot, ch) in table.iter_mut().zip(text.chars()) {
                    *slot = ch;
                }
                table[0xfd] = '€';
                return Ok(Self::Single(Arc::new(table)));
            }
            "ISO-8859-1" => {
                return Ok(Self::Single(Arc::new(std::array::from_fn(|b| {
                    b as u8 as char
                }))));
            }
            name => name,
        };
        if let Some(encoding) = Encoding::for_label_no_replacement(label.as_bytes())
            && encoding.is_ascii_compatible()
        {
            return Ok(Self::Standard(encoding));
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if let Some(table) = single_byte(name) {
            return Ok(Self::Single(Arc::new(table)));
        }
        bail!("Unsupported terminal encoding: {name}")
    }

    pub fn encode(&self, bytes: Vec<u8>) -> Result<Vec<u8>> {
        match self {
            Self::Standard(enc) if *enc == UTF_8 || bytes.is_ascii() => Ok(bytes),
            Self::Standard(enc) => {
                let (encoded, _, loss) = enc.encode(std::str::from_utf8(&bytes)?);
                ensure!(!loss, "Input cannot be represented in {}", enc.name());
                Ok(encoded.into_owned())
            }
            Self::Single(table) => std::str::from_utf8(&bytes)?
                .chars()
                .map(|c| {
                    table
                        .iter()
                        .position(|&v| v == c && v != '�')
                        .map(|v| v as u8)
                        .ok_or_else(|| {
                            anyhow::anyhow!("Input cannot be represented in this encoding")
                        })
                })
                .collect(),
        }
    }

    pub fn decoder(&self) -> Decoder {
        Decoder(match self {
            Self::Standard(enc) if *enc == UTF_8 => None,
            Self::Standard(enc) => Some(Source::Stream(enc.new_decoder_without_bom_handling())),
            Self::Single(table) => Some(Source::Table(table.clone())),
        })
    }
}

pub struct Decoder(Option<Source>);
enum Source {
    Stream(encoding_rs::Decoder),
    Table(Arc<[char; 256]>),
}

impl Decoder {
    pub fn decode(&mut self, bytes: &[u8], last: bool) -> Result<Vec<u8>> {
        match &mut self.0 {
            None => Ok(bytes.to_vec()),
            Some(Source::Table(table)) => Ok(bytes
                .iter()
                .map(|b| table[*b as usize])
                .collect::<String>()
                .into_bytes()),
            Some(Source::Stream(decoder)) => {
                let size = decoder
                    .max_utf8_buffer_length(bytes.len())
                    .ok_or_else(|| anyhow::anyhow!("Terminal packet too large"))?;
                let mut output = String::with_capacity(size);
                let (_, read, _) = decoder.decode_to_string(bytes, &mut output, last);
                ensure!(read == bytes.len(), "Incomplete terminal decoding");
                Ok(output.into_bytes())
            }
        }
    }
}

// Build a small immutable table for the legacy terminal code pages missing
// from encoding_rs. No native handle crosses an await or a thread boundary.
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[allow(deprecated)]
fn single_byte(name: &str) -> Option<[char; 256]> {
    if !matches!(
        name,
        "CP437"
            | "CP737"
            | "CP775"
            | "CP850"
            | "CP852"
            | "CP855"
            | "CP856"
            | "CP857"
            | "CP858"
            | "CP860"
            | "CP861"
            | "CP862"
            | "CP863"
            | "CP864"
            | "CP865"
            | "CP866"
            | "CP869"
            | "CP922"
            | "CP1046"
            | "CP1124"
            | "CP1125"
            | "CP1129"
            | "CP1133"
            | "CP1161"
            | "CP1162"
            | "CP1163"
            | "ISO-646CN"
            | "ISO-646JP"
            | "KOI8-RU"
            | "KOI8-T"
            | "PT154"
            | "RK1048"
    ) {
        return None;
    }
    let from = std::ffi::CString::new(match name {
        "ISO-646CN" => "ISO646-CN",
        "ISO-646JP" => "ISO646-JP",
        name => name,
    })
    .ok()?;
    // SAFETY: NUL-terminated names, a valid descriptor on the success path,
    // and exact byte counts for both stack buffers. All inputs are stateless.
    unsafe {
        let cd = libc::iconv_open(c"UTF-32LE".as_ptr(), from.as_ptr());
        if cd as isize == -1 {
            return None;
        }
        let table = std::array::from_fn(|i| {
            let mut input = i as libc::c_char;
            let mut output = [0u8; 4];
            let mut src = &mut input as *mut _;
            let mut dst = output.as_mut_ptr().cast();
            let (mut left, mut space) = (1, 4);
            let res = libc::iconv(cd, &mut src, &mut left, &mut dst, &mut space);
            if res == usize::MAX || space != 0 {
                '�'
            } else {
                char::from_u32(u32::from_le_bytes(output)).unwrap_or('�')
            }
        });
        libc::iconv_close(cd);
        Some(table)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fragmented_input_and_round_trip() -> Result<()> {
        for (label, text) in [
            ("GBK", "中文"),
            ("Big5", "主機"),
            ("Shift_JIS", "東京"),
            ("ISO-8859-1", "café"),
            ("CP808", "Я€"),
        ] {
            let codec = Charset::new(label)?;
            let data = codec.encode(text.as_bytes().to_vec())?;
            let mut decoder = codec.decoder();
            let mut decoded = Vec::new();
            for b in data {
                decoded.extend(decoder.decode(&[b], false)?);
            }
            decoded.extend(decoder.decode(&[], true)?);
            assert_eq!(decoded, text.as_bytes());
        }
        assert!(Charset::new("fake").is_err());
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        assert_eq!(
            Charset::new("CP437")?.encode("é".as_bytes().to_vec())?,
            [130]
        );
        Ok(())
    }
}
