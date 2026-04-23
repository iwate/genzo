use crate::develop::params::LensCorrection;

const TIFF_MAGIC: u16 = 42;
const BIG_TIFF_MAGIC: u16 = 43;
const OPCODE_LIST2_TAG: u16 = 51009;
const OPCODE_WARP_RECTILINEAR_ID: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ByteOrder {
    Little,
    Big,
}

pub fn parse_lens_correction_from_dng_bytes(bytes: &[u8]) -> Option<LensCorrection> {
    let (order, first_ifd_offset) = parse_header(bytes)?;
    let (_, value_offset, value_count) = find_ifd_entry(bytes, first_ifd_offset, order, OPCODE_LIST2_TAG)?;

    let count = usize::try_from(value_count).ok()?;
    let data = resolve_value_bytes(bytes, value_offset, count)?;
    parse_opcode_list2(data)
}

fn parse_opcode_list2(data: &[u8]) -> Option<LensCorrection> {
    let mut idx = 0usize;
    let opcode_count = read_u32_be(data, &mut idx)? as usize;

    for _ in 0..opcode_count {
        let opcode_id = read_u32_be(data, &mut idx)?;
        let _version = read_u32_be(data, &mut idx)?;
        let _flags = read_u32_be(data, &mut idx)?;
        let param_bytes = read_u32_be(data, &mut idx)? as usize;
        let params_end = idx.checked_add(param_bytes)?;
        if params_end > data.len() {
            return None;
        }

        if opcode_id == OPCODE_WARP_RECTILINEAR_ID {
            let mut pidx = idx;
            let plane_count = read_u32_be(data, &mut pidx)? as usize;
            if plane_count == 0 {
                return None;
            }

            let mut first_plane = [0.0_f64; 6];
            for plane in 0..plane_count {
                let k0 = read_f64_be(data, &mut pidx)?;
                let k1 = read_f64_be(data, &mut pidx)?;
                let k2 = read_f64_be(data, &mut pidx)?;
                let k3 = read_f64_be(data, &mut pidx)?;
                let t0 = read_f64_be(data, &mut pidx)?;
                let t1 = read_f64_be(data, &mut pidx)?;
                if plane == 0 {
                    first_plane = [k0, k1, k2, k3, t0, t1];
                }
            }

            let cx = read_f64_be(data, &mut pidx)?;
            let cy = read_f64_be(data, &mut pidx)?;
            let _ = first_plane[4];
            let _ = first_plane[5];

            return Some(LensCorrection {
                enabled: true,
                k0: first_plane[0],
                k1: first_plane[1],
                k2: first_plane[2],
                k3: first_plane[3],
                cx,
                cy,
            });
        }

        idx = params_end;
    }

    None
}

fn parse_header(bytes: &[u8]) -> Option<(ByteOrder, u32)> {
    if bytes.len() < 8 {
        return None;
    }
    let order = match &bytes[0..2] {
        b"II" => ByteOrder::Little,
        b"MM" => ByteOrder::Big,
        _ => return None,
    };

    let magic = read_u16(bytes, 2, order)?;
    if magic == BIG_TIFF_MAGIC || magic != TIFF_MAGIC {
        return None;
    }

    let ifd = read_u32(bytes, 4, order)?;
    if ifd == 0 {
        return None;
    }
    Some((order, ifd))
}

fn find_ifd_entry(
    bytes: &[u8],
    mut ifd_offset: u32,
    order: ByteOrder,
    tag: u16,
) -> Option<(u16, u32, u32)> {
    while ifd_offset != 0 {
        let base = usize::try_from(ifd_offset).ok()?;
        let count = usize::from(read_u16(bytes, base, order)?);
        let entries_start = base.checked_add(2)?;

        for i in 0..count {
            let entry_off = entries_start.checked_add(i.checked_mul(12)?)?;
            let t = read_u16(bytes, entry_off, order)?;
            let typ = read_u16(bytes, entry_off + 2, order)?;
            let value_count = read_u32(bytes, entry_off + 4, order)?;
            let value_or_offset = read_u32(bytes, entry_off + 8, order)?;

            if t == tag {
                return Some((typ, value_or_offset, value_count));
            }
        }

        let next_ptr_off = entries_start.checked_add(count.checked_mul(12)?)?;
        ifd_offset = read_u32(bytes, next_ptr_off, order)?;
    }

    None
}

fn resolve_value_bytes<'a>(bytes: &'a [u8], value_or_offset: u32, count: usize) -> Option<&'a [u8]> {
    if count <= 4 {
        return None;
    }
    let start = usize::try_from(value_or_offset).ok()?;
    let end = start.checked_add(count)?;
    bytes.get(start..end)
}

fn read_u16(bytes: &[u8], offset: usize, order: ByteOrder) -> Option<u16> {
    let b = bytes.get(offset..offset + 2)?;
    Some(match order {
        ByteOrder::Little => u16::from_le_bytes([b[0], b[1]]),
        ByteOrder::Big => u16::from_be_bytes([b[0], b[1]]),
    })
}

fn read_u32(bytes: &[u8], offset: usize, order: ByteOrder) -> Option<u32> {
    let b = bytes.get(offset..offset + 4)?;
    Some(match order {
        ByteOrder::Little => u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        ByteOrder::Big => u32::from_be_bytes([b[0], b[1], b[2], b[3]]),
    })
}

fn read_u32_be(data: &[u8], idx: &mut usize) -> Option<u32> {
    let end = idx.checked_add(4)?;
    let b = data.get(*idx..end)?;
    *idx = end;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn read_f64_be(data: &[u8], idx: &mut usize) -> Option<f64> {
    let end = idx.checked_add(8)?;
    let b = data.get(*idx..end)?;
    *idx = end;
    Some(f64::from_bits(u64::from_be_bytes([
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
    ])))
}
