use crate::develop::{params::DevelopParams, xmp};
use color_eyre::eyre::{Result, eyre};
use std::path::{Path, PathBuf};

const SUPPORTED_EXTENSIONS: &[&str] = &["dng", "tif", "tiff"];
const TIFF_MAGIC: u16 = 42;
const BIG_TIFF_MAGIC: u16 = 43;
const XMP_TAG: u16 = 700;
const TYPE_BYTE: u16 = 1;

pub fn save_params_to_dng(path: &Path, params: &DevelopParams) -> Result<()> {
    validate_path(path)?;

    let original = std::fs::read(path).map_err(|e| eyre!("failed to read DNG: {}", e))?;
    let packet = xmp::build_xmp_packet(params);
    let updated = embed_xmp_packet(&original, packet.as_bytes())?;
    let tmp = temp_output_path(path);

    std::fs::write(&tmp, &updated)
        .map_err(|e| eyre!("failed to write temporary DNG: {}", e))?;

    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        eyre!("failed to replace DNG with embedded XMP: {}", e)
    })?;

    Ok(())
}

pub fn load_params_from_dng(path: &Path) -> Result<Option<DevelopParams>> {
    let bytes = std::fs::read(path).map_err(|e| eyre!("failed to read DNG: {}", e))?;
    let Some(packet) = extract_xmp_packet(&bytes)? else {
        return Ok(None);
    };

    xmp::parse_xmp_packet(&packet)
}

pub async fn save_params_to_dng_async(path: PathBuf, params: DevelopParams) -> Result<()> {
    tokio::task::spawn_blocking(move || save_params_to_dng(&path, &params)).await?
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ByteOrder {
    Little,
    Big,
}

#[derive(Clone, Copy)]
struct IfdEntry {
    tag: u16,
    raw: [u8; 12],
}

fn embed_xmp_packet(bytes: &[u8], packet: &[u8]) -> Result<Vec<u8>> {
    if packet.is_empty() {
        return Err(eyre!("XMP packet must not be empty"));
    }

    let (byte_order, first_ifd_offset) = parse_header(bytes)?;
    let (mut entries, next_ifd_offset) = read_ifd_entries(bytes, first_ifd_offset, byte_order)?;
    entries.retain(|entry| entry.tag != XMP_TAG);
    entries.sort_by_key(|entry| entry.tag);

    let entry_count = entries.len() + 1;
    if entry_count > usize::from(u16::MAX) {
        return Err(eyre!("too many TIFF IFD entries to embed XMP"));
    }

    let mut output = bytes.to_vec();
    align_vec(&mut output, 2);
    let new_ifd_offset = u32::try_from(output.len())
        .map_err(|_| eyre!("DNG is too large to rewrite as classic TIFF"))?;

    let ifd_size = 2usize
        .checked_add(entry_count.checked_mul(12).ok_or_else(|| eyre!("IFD size overflow"))?)
        .and_then(|size| size.checked_add(4))
        .ok_or_else(|| eyre!("IFD size overflow"))?;
    let xmp_offset = align_usize(usize::try_from(new_ifd_offset).unwrap() + ifd_size, 2);
    let xmp_offset_u32 = u32::try_from(xmp_offset)
        .map_err(|_| eyre!("XMP offset exceeds classic TIFF limits"))?;

    write_u16_vec(&mut output, entry_count as u16, byte_order);
    for entry in entries {
        output.extend_from_slice(&entry.raw);
    }
    output.extend_from_slice(&encode_xmp_entry(packet.len(), xmp_offset_u32, byte_order)?);
    write_u32_vec(&mut output, next_ifd_offset, byte_order);
    align_vec(&mut output, 2);
    output.extend_from_slice(packet);
    align_vec(&mut output, 2);

    write_u32_at(&mut output, 4, new_ifd_offset, byte_order)?;
    Ok(output)
}

fn extract_xmp_packet(bytes: &[u8]) -> Result<Option<String>> {
    let (byte_order, first_ifd_offset) = parse_header(bytes)?;
    let (entries, _) = read_ifd_entries(bytes, first_ifd_offset, byte_order)?;
    let Some(entry) = entries.iter().find(|entry| entry.tag == XMP_TAG) else {
        return Ok(None);
    };

    let field_type = read_u16(&entry.raw[2..4], byte_order);
    let count = read_u32(&entry.raw[4..8], byte_order);
    let data_len = tiff_value_len(field_type, count)?;
    let data = if data_len <= 4 {
        entry.raw[8..8 + data_len].to_vec()
    } else {
        let offset = read_u32(&entry.raw[8..12], byte_order);
        read_slice(bytes, offset, data_len)?.to_vec()
    };

    Ok(Some(
        String::from_utf8_lossy(&data)
            .trim_end_matches('\0')
            .to_string(),
    ))
}

fn parse_header(bytes: &[u8]) -> Result<(ByteOrder, u32)> {
    if bytes.len() < 8 {
        return Err(eyre!("file is too small to be a TIFF/DNG"));
    }

    let byte_order = match &bytes[0..2] {
        b"II" => ByteOrder::Little,
        b"MM" => ByteOrder::Big,
        _ => return Err(eyre!("file is not a TIFF/DNG container")),
    };

    let magic = read_u16(&bytes[2..4], byte_order);
    if magic == BIG_TIFF_MAGIC {
        return Err(eyre!("BigTIFF-based DNG files are not supported yet"));
    }
    if magic != TIFF_MAGIC {
        return Err(eyre!("unsupported TIFF magic {}", magic));
    }

    let first_ifd_offset = read_u32(&bytes[4..8], byte_order);
    Ok((byte_order, first_ifd_offset))
}

fn read_ifd_entries(bytes: &[u8], ifd_offset: u32, byte_order: ByteOrder) -> Result<(Vec<IfdEntry>, u32)> {
    let offset = usize::try_from(ifd_offset).map_err(|_| eyre!("invalid IFD offset"))?;
    let count_bytes = read_slice(bytes, ifd_offset, 2)?;
    let entry_count = usize::from(read_u16(count_bytes, byte_order));
    let table_len = entry_count
        .checked_mul(12)
        .and_then(|len| len.checked_add(2))
        .and_then(|len| len.checked_add(4))
        .ok_or_else(|| eyre!("IFD size overflow"))?;
    if offset + table_len > bytes.len() {
        return Err(eyre!("IFD extends beyond end of file"));
    }

    let mut entries = Vec::with_capacity(entry_count);
    let mut cursor = offset + 2;
    for _ in 0..entry_count {
        let mut raw = [0_u8; 12];
        raw.copy_from_slice(&bytes[cursor..cursor + 12]);
        let tag = read_u16(&raw[0..2], byte_order);
        entries.push(IfdEntry { tag, raw });
        cursor += 12;
    }

    let next_ifd_offset = read_u32(&bytes[cursor..cursor + 4], byte_order);
    Ok((entries, next_ifd_offset))
}

fn encode_xmp_entry(packet_len: usize, xmp_offset: u32, byte_order: ByteOrder) -> Result<[u8; 12]> {
    let count = u32::try_from(packet_len)
        .map_err(|_| eyre!("XMP packet exceeds classic TIFF limits"))?;
    let mut raw = [0_u8; 12];
    write_u16_into(&mut raw[0..2], XMP_TAG, byte_order);
    write_u16_into(&mut raw[2..4], TYPE_BYTE, byte_order);
    write_u32_into(&mut raw[4..8], count, byte_order);
    write_u32_into(&mut raw[8..12], xmp_offset, byte_order);
    Ok(raw)
}

fn temp_output_path(path: &Path) -> PathBuf {
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .filter(|ext| !ext.is_empty())
        .unwrap_or("tmp");
    path.with_extension(format!("{}.tmp", ext))
}

fn validate_path(path: &Path) -> Result<()> {
    if !path.exists() {
        return Err(eyre!("file not found: {}", path.display()));
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();

    if !SUPPORTED_EXTENSIONS.contains(&ext.as_str()) {
        return Err(eyre!(
            "unsupported file format '{}'; embedded save is only supported for DNG/TIFF files",
            ext
        ));
    }

    let parent = path.parent().unwrap_or(Path::new("."));
    let md = std::fs::metadata(parent)
        .map_err(|e| eyre!("cannot access parent directory: {}", e))?;
    if md.permissions().readonly() {
        return Err(eyre!("parent directory is read-only"));
    }

    Ok(())
}

fn tiff_value_len(field_type: u16, count: u32) -> Result<usize> {
    let unit: usize = match field_type {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 => 4,
        5 | 10 | 12 => 8,
        other => return Err(eyre!("unsupported TIFF field type {}", other)),
    };
    let count = usize::try_from(count).map_err(|_| eyre!("TIFF field count is too large"))?;
    unit.checked_mul(count)
        .ok_or_else(|| eyre!("TIFF field length overflow"))
}

fn read_slice(bytes: &[u8], offset: u32, len: usize) -> Result<&[u8]> {
    let offset = usize::try_from(offset).map_err(|_| eyre!("invalid TIFF offset"))?;
    let end = offset
        .checked_add(len)
        .ok_or_else(|| eyre!("TIFF slice overflow"))?;
    bytes
        .get(offset..end)
        .ok_or_else(|| eyre!("TIFF offset {} out of range", offset))
}

fn read_u16(bytes: &[u8], byte_order: ByteOrder) -> u16 {
    let array = [bytes[0], bytes[1]];
    match byte_order {
        ByteOrder::Little => u16::from_le_bytes(array),
        ByteOrder::Big => u16::from_be_bytes(array),
    }
}

fn read_u32(bytes: &[u8], byte_order: ByteOrder) -> u32 {
    let array = [bytes[0], bytes[1], bytes[2], bytes[3]];
    match byte_order {
        ByteOrder::Little => u32::from_le_bytes(array),
        ByteOrder::Big => u32::from_be_bytes(array),
    }
}

fn write_u16_vec(output: &mut Vec<u8>, value: u16, byte_order: ByteOrder) {
    match byte_order {
        ByteOrder::Little => output.extend_from_slice(&value.to_le_bytes()),
        ByteOrder::Big => output.extend_from_slice(&value.to_be_bytes()),
    }
}

fn write_u32_vec(output: &mut Vec<u8>, value: u32, byte_order: ByteOrder) {
    match byte_order {
        ByteOrder::Little => output.extend_from_slice(&value.to_le_bytes()),
        ByteOrder::Big => output.extend_from_slice(&value.to_be_bytes()),
    }
}

fn write_u16_into(dest: &mut [u8], value: u16, byte_order: ByteOrder) {
    let bytes = match byte_order {
        ByteOrder::Little => value.to_le_bytes(),
        ByteOrder::Big => value.to_be_bytes(),
    };
    dest.copy_from_slice(&bytes);
}

fn write_u32_into(dest: &mut [u8], value: u32, byte_order: ByteOrder) {
    let bytes = match byte_order {
        ByteOrder::Little => value.to_le_bytes(),
        ByteOrder::Big => value.to_be_bytes(),
    };
    dest.copy_from_slice(&bytes);
}

fn write_u32_at(bytes: &mut [u8], offset: usize, value: u32, byte_order: ByteOrder) -> Result<()> {
    let dest = bytes
        .get_mut(offset..offset + 4)
        .ok_or_else(|| eyre!("offset {} is out of range", offset))?;
    write_u32_into(dest, value, byte_order);
    Ok(())
}

fn align_usize(value: usize, alignment: usize) -> usize {
    let remainder = value % alignment;
    if remainder == 0 {
        value
    } else {
        value + (alignment - remainder)
    }
}

fn align_vec(output: &mut Vec<u8>, alignment: usize) {
    let target_len = align_usize(output.len(), alignment);
    if target_len != output.len() {
        output.resize(target_len, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::develop::params::{ColorCastCurve, WhiteBalance};
    use std::{fs, io::Write};
    use tempfile::NamedTempFile;

    fn make_temp_dng() -> NamedTempFile {
        let original = fs::read("tests/assets/img.dng").expect("read test DNG");
        let mut f = tempfile::Builder::new()
            .suffix(".dng")
            .tempfile()
            .expect("tempfile");
        f.write_all(&original).unwrap();
        f
    }

    #[test]
    fn round_trip_save_and_load() {
        let raw = make_temp_dng();
        let params = DevelopParams {
            exposure: 0.7,
            highlight_recovery: 3,
            white_balance: WhiteBalance {
                r: 2.46,
                g1: 1.0,
                b: 1.74,
                g2: 1.0,
            },
            noise_reduction: 50,
            rotation: 1,
            tone_curve: Default::default(),
            color_cast_curve: ColorCastCurve {
                hue_degrees: [200.0, 180.0, 40.0, 30.0, 20.0],
                amount: [0.4, 0.3, 0.2, 0.1, 0.2],
                saturation: [0.5, 0.4, 0.3, 0.2, 0.1],
                enabled: true,
            },
            lens_correction: Default::default(),
        };

        save_params_to_dng(raw.path(), &params).expect("save");
        let loaded = load_params_from_dng(raw.path())
            .expect("load")
            .expect("should have embedded XMP");

        assert_eq!(params, loaded);
    }

    #[test]
    fn load_without_save_does_not_error() {
        let raw = make_temp_dng();
        let result = load_params_from_dng(raw.path()).expect("ok");
        if let Some(params) = result {
            // Some fixtures may already carry embedded develop params.
            assert!(params.exposure.is_finite());
        }
    }

    #[test]
    fn unsupported_extension_fails() {
        let f = tempfile::Builder::new()
            .suffix(".jpg")
            .tempfile()
            .unwrap();
        let err = save_params_to_dng(f.path(), &DevelopParams::default());
        assert!(err.is_err());
    }

    #[test]
    fn missing_file_fails() {
        let path = Path::new("/nonexistent/path/file.dng");
        let err = save_params_to_dng(path, &DevelopParams::default());
        assert!(err.is_err());
    }

    #[test]
    fn save_appends_new_ifd() {
        let tmp = make_temp_dng();
        let before = fs::read(tmp.path()).expect("before bytes");
        save_params_to_dng(tmp.path(), &DevelopParams::default()).expect("save");
        let after = fs::read(tmp.path()).expect("after bytes");

        assert!(after.len() > before.len(), "embedded XMP should increase file size");
        assert_eq!(&after[..4], &before[..4], "byte order and TIFF magic should stay unchanged");
        assert_eq!(
            &after[8..before.len()],
            &before[8..],
            "save should only rewrite the header IFD pointer and append new data"
        );
    }

    #[test]
    fn save_does_not_create_yaml_sidecar() {
        let tmp = make_temp_dng();
        save_params_to_dng(tmp.path(), &DevelopParams::default()).expect("save");

        assert!(!tmp.path().with_extension("genzo").exists());
    }

    #[test]
    fn save_overwrites_existing_embedded_xmp() {
        let tmp = make_temp_dng();
        let first = DevelopParams {
            exposure: 0.4,
            ..DevelopParams::default()
        };
        let second = DevelopParams {
            exposure: 1.1,
            highlight_recovery: 2,
            white_balance: WhiteBalance {
                r: 2.0,
                g1: 1.0,
                b: 1.5,
                g2: 1.0,
            },
            noise_reduction: 80,
            rotation: 3,
            tone_curve: Default::default(),
            color_cast_curve: Default::default(),
            lens_correction: Default::default(),
        };

        save_params_to_dng(tmp.path(), &first).expect("first save");
        save_params_to_dng(tmp.path(), &second).expect("second save");
        let loaded = load_params_from_dng(tmp.path())
            .expect("load")
            .expect("embedded XMP should exist");

        assert_eq!(loaded, second);
    }

    #[test]
    fn missing_color_cast_saturation_xmp_fields_fall_back_to_defaults() {
        let raw = make_temp_dng();
        let legacy_packet = concat!(
            "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n",
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n",
            "  <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n",
            "    <rdf:Description rdf:about=\"\" xmlns:genzo=\"https://genzo.app/ns/1.0/\" ",
            "genzo:Version=\"1\" genzo:Exposure=\"0.100000\" ",
            "genzo:HighlightRecovery=\"1\" ",
            "genzo:WhiteBalanceR=\"1.000000\" genzo:WhiteBalanceG1=\"1.000000\" ",
            "genzo:WhiteBalanceB=\"1.000000\" genzo:WhiteBalanceG2=\"1.000000\" ",
            "genzo:NoiseReduction=\"0\" ",
            "genzo:ToneCurveEnabled=\"false\" ",
            "genzo:ToneCurveP0=\"0.000000\" genzo:ToneCurveP1=\"0.250000\" ",
            "genzo:ToneCurveP2=\"0.500000\" genzo:ToneCurveP3=\"0.750000\" ",
            "genzo:ToneCurveP4=\"1.000000\" />\n",
            "  </rdf:RDF>\n",
            "</x:xmpmeta>\n",
            "<?xpacket end=\"w\"?>"
        );

        let original = fs::read(raw.path()).expect("read temp dng");
        let updated = embed_xmp_packet(&original, legacy_packet.as_bytes()).expect("embed legacy xmp");
        fs::write(raw.path(), updated).expect("write updated dng");

        let loaded = load_params_from_dng(raw.path())
            .expect("load")
            .expect("embedded XMP should exist");

        assert_eq!(loaded.color_cast_curve.saturation, [0.0, 0.0, 0.0, 0.0, 0.0]);
    }
}
