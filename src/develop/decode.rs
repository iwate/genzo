use crate::develop::params::{
    ColorCastCurve, DevelopParams, EXPOSURE_RANGE, LensCorrection, NOISE_REDUCTION_RANGE, ToneCurve,
    WhiteBalance,
};
use crate::develop::opcode;
use crate::develop::save;
use crate::ui::{
    info_bar::ExifInfo,
    metadata_modal::{MetadataEntry, extract_all_metadata},
};
use color_eyre::eyre::{Result, eyre};
use image::{DynamicImage, ImageBuffer, Rgb};
use std::{
    ffi::{CStr, CString},
    os::raw::{c_char, c_float, c_int, c_uint, c_void},
    path::{Path, PathBuf},
    slice,
    sync::Arc,
};
use time::OffsetDateTime;

mod ffi {
    use super::{c_char, c_float, c_int, c_uint, c_void};

    #[allow(non_camel_case_types)]
    pub type libraw_data_t = crate::develop::bindings::libraw_data_t;

    #[repr(C)]
    pub struct libraw_processed_image_t {
        pub type_: c_int,
        pub height: u16,
        pub width: u16,
        pub colors: u16,
        pub bits: u16,
        pub data_size: c_uint,
        pub data: [u8; 1],
    }

    #[repr(C)]
    pub struct libraw_imgother_t {
        pub iso_speed: c_float,
        pub shutter: c_float,
        pub aperture: c_float,
        pub focal_len: c_float,
        pub timestamp: i64,
        pub shot_order: c_uint,
        pub gpsdata: [c_uint; 32],
    }

    #[repr(C)]
    pub struct libraw_iparams_t {
        pub guard: [c_char; 4],
        pub make: [c_char; 64],
        pub model: [c_char; 64],
    }

    #[repr(C)]
    pub struct libraw_lensinfo_t {
        pub min_focal: c_float,
        pub max_focal: c_float,
        pub max_ap_4_min_focal: c_float,
        pub max_ap_4_max_focal: c_float,
        pub exif_max_ap: c_float,
        pub lens_make: [c_char; 128],
        pub lens: [c_char; 128],
    }

    pub const LIBRAW_IMAGE_BITMAP: c_int = 2;

    unsafe extern "C" {
        pub fn libraw_init(flags: c_uint) -> *mut libraw_data_t;
        pub fn libraw_open_file(ptr: *mut libraw_data_t, path: *const c_char) -> c_int;
        pub fn libraw_open_buffer(
            ptr: *mut libraw_data_t,
            buffer: *const c_void,
            size: usize,
        ) -> c_int;
        pub fn libraw_unpack(ptr: *mut libraw_data_t) -> c_int;
        pub fn libraw_dcraw_process(ptr: *mut libraw_data_t) -> c_int;
        pub fn libraw_dcraw_make_mem_image(
            ptr: *mut libraw_data_t,
            errc: *mut c_int,
        ) -> *mut libraw_processed_image_t;
        pub fn libraw_dcraw_clear_mem(img: *mut libraw_processed_image_t);
        pub fn libraw_recycle(ptr: *mut libraw_data_t);
        pub fn libraw_close(ptr: *mut libraw_data_t);
        pub fn libraw_strerror(code: c_int) -> *const c_char;

        pub fn libraw_get_iheight(ptr: *mut libraw_data_t) -> c_int;
        pub fn libraw_get_iwidth(ptr: *mut libraw_data_t) -> c_int;
        pub fn libraw_get_imgother(ptr: *mut libraw_data_t) -> *mut libraw_imgother_t;
        pub fn libraw_get_iparams(ptr: *mut libraw_data_t) -> *mut libraw_iparams_t;
        pub fn libraw_get_lensinfo(ptr: *mut libraw_data_t) -> *mut libraw_lensinfo_t;
    }
}

#[derive(Debug)]
pub struct DecodeResult {
    pub image: DynamicImage,
    pub exif: ExifInfo,
    pub metadata: Vec<MetadataEntry>,
    pub exposure: f64,
    pub highlight_recovery: i32,
    pub white_balance: WhiteBalance,
    pub noise_reduction: u32,
    pub rotation: u8,
    pub tone_curve: ToneCurve,
    pub color_cast_curve: ColorCastCurve,
    pub lens_correction: LensCorrection,
}

struct LibRawHandle {
    ptr: *mut ffi::libraw_data_t,
}

impl LibRawHandle {
    fn new() -> Result<Self> {
        let ptr = unsafe { ffi::libraw_init(0) };
        if ptr.is_null() {
            return Err(eyre!("libraw_init returned null"));
        }
        Ok(Self { ptr })
    }

    fn as_ptr(&self) -> *mut ffi::libraw_data_t {
        self.ptr
    }
}

impl Drop for LibRawHandle {
    fn drop(&mut self) {
        unsafe {
            ffi::libraw_recycle(self.ptr);
            ffi::libraw_close(self.ptr);
        }
    }
}

pub fn decode(path: &Path) -> Result<DecodeResult> {
    let path_str = path
        .to_str()
        .ok_or_else(|| eyre!("path is not valid UTF-8"))?;
    let c_path = CString::new(path_str)?;

    let handle = LibRawHandle::new()?;
    let mut saved_params = save::load_params_from_dng(path).ok().flatten();
    if saved_params.is_none() {
        if let Ok(raw) = std::fs::read(path) {
            if let Some(lens) = opcode::parse_lens_correction_from_dng_bytes(&raw) {
                let mut defaults = DevelopParams::default();
                defaults.lens_correction = lens;
                defaults.lens_correction.enabled = true;
                saved_params = Some(defaults);
            }
        }
    }

    check_libraw_error(unsafe { ffi::libraw_open_file(handle.as_ptr(), c_path.as_ptr()) })?;
    check_libraw_error(unsafe { ffi::libraw_unpack(handle.as_ptr()) })?;
    if let Some(saved) = &saved_params {
        apply_develop_params(handle.as_ptr(), saved);
    } else {
        configure_postprocess_params(handle.as_ptr());
    }
    check_libraw_error(unsafe { ffi::libraw_dcraw_process(handle.as_ptr()) })?;

    let mut errc = 0;
    let processed = unsafe { ffi::libraw_dcraw_make_mem_image(handle.as_ptr(), &mut errc) };
    check_libraw_error(errc)?;
    if processed.is_null() {
        return Err(eyre!("libraw_dcraw_make_mem_image returned null"));
    }

    let mut image = to_dynamic_image(processed)?;
    unsafe { ffi::libraw_dcraw_clear_mem(processed) };

    if let Some(saved) = &saved_params {
        apply_tone_curve_postprocess(&mut image, &saved.tone_curve);
        apply_color_cast_curve_postprocess(&mut image, &saved.color_cast_curve);
        apply_lens_correction_postprocess(&mut image, &saved.lens_correction);
    }

    let exif = extract_exif(handle.as_ptr());
    let (exposure, highlight_recovery, white_balance, noise_reduction) =
        extract_auto_adjust(handle.as_ptr());
    let (
        exposure,
        highlight_recovery,
        white_balance,
        noise_reduction,
        rotation,
        tone_curve,
        color_cast_curve,
        lens_correction,
    ) =
        if let Some(saved) = saved_params {
            (
                saved.exposure,
                saved.highlight_recovery,
                saved.white_balance,
                saved.noise_reduction,
                saved.rotation,
                saved.tone_curve,
                saved.color_cast_curve,
                saved.lens_correction,
            )
        } else {
            (
                exposure,
                highlight_recovery,
                white_balance,
                noise_reduction,
                DevelopParams::default().rotation,
                ToneCurve::default(),
                ColorCastCurve::default(),
                LensCorrection::default(),
            )
        };
    let metadata = extract_metadata(path).unwrap_or_default();

    Ok(DecodeResult {
        image,
        exif,
        metadata,
        exposure,
        highlight_recovery,
        white_balance,
        noise_reduction,
        rotation,
        tone_curve,
        color_cast_curve,
        lens_correction,
    })
}

/// Decode with explicit DevelopParams applied to LibRaw processing.
pub fn decode_with_params(path: &Path, params: &DevelopParams) -> Result<DecodeResult> {
    let mut params = params.clone();
    params.clamp_in_place();

    let path_str = path
        .to_str()
        .ok_or_else(|| eyre!("path is not valid UTF-8"))?;
    let c_path = CString::new(path_str)?;

    let handle = LibRawHandle::new()?;

    check_libraw_error(unsafe { ffi::libraw_open_file(handle.as_ptr(), c_path.as_ptr()) })?;
    check_libraw_error(unsafe { ffi::libraw_unpack(handle.as_ptr()) })?;
    apply_develop_params(handle.as_ptr(), &params);
    check_libraw_error(unsafe { ffi::libraw_dcraw_process(handle.as_ptr()) })?;

    let mut errc = 0;
    let processed = unsafe { ffi::libraw_dcraw_make_mem_image(handle.as_ptr(), &mut errc) };
    check_libraw_error(errc)?;
    if processed.is_null() {
        return Err(eyre!("libraw_dcraw_make_mem_image returned null"));
    }

    let mut image = to_dynamic_image(processed)?;
    unsafe { ffi::libraw_dcraw_clear_mem(processed) };

    apply_tone_curve_postprocess(&mut image, &params.tone_curve);
    apply_color_cast_curve_postprocess(&mut image, &params.color_cast_curve);
    apply_lens_correction_postprocess(&mut image, &params.lens_correction);

    // exif and metadata are already populated from the initial file-select decode;
    // skip the expensive re-read on every parameter change.
    Ok(DecodeResult {
        image,
        exif: Default::default(),
        metadata: Vec::new(),
        exposure: params.exposure,
        highlight_recovery: params.highlight_recovery,
        white_balance: params.white_balance.clone(),
        noise_reduction: params.noise_reduction,
        rotation: params.rotation,
        tone_curve: params.tone_curve.clone(),
        color_cast_curve: params.color_cast_curve.clone(),
        lens_correction: params.lens_correction.clone(),
    })
}

pub async fn decode_with_params_async(path: PathBuf, params: DevelopParams) -> Result<DecodeResult> {
    tokio::task::spawn_blocking(move || decode_with_params(&path, &params)).await?
}

/// Decode with params using in-memory RAW bytes to avoid repeated file I/O.
pub fn decode_with_params_from_bytes(raw_bytes: &[u8], params: &DevelopParams) -> Result<DecodeResult> {
    if raw_bytes.is_empty() {
        return Err(eyre!("raw byte buffer is empty"));
    }

    let mut params = params.clone();
    params.clamp_in_place();

    let handle = LibRawHandle::new()?;

    check_libraw_error(unsafe {
        ffi::libraw_open_buffer(handle.as_ptr(), raw_bytes.as_ptr().cast::<c_void>(), raw_bytes.len())
    })?;
    check_libraw_error(unsafe { ffi::libraw_unpack(handle.as_ptr()) })?;
    apply_develop_params(handle.as_ptr(), &params);
    check_libraw_error(unsafe { ffi::libraw_dcraw_process(handle.as_ptr()) })?;

    let mut errc = 0;
    let processed = unsafe { ffi::libraw_dcraw_make_mem_image(handle.as_ptr(), &mut errc) };
    check_libraw_error(errc)?;
    if processed.is_null() {
        return Err(eyre!("libraw_dcraw_make_mem_image returned null"));
    }

    let mut image = to_dynamic_image(processed)?;
    unsafe { ffi::libraw_dcraw_clear_mem(processed) };

    apply_tone_curve_postprocess(&mut image, &params.tone_curve);
    apply_color_cast_curve_postprocess(&mut image, &params.color_cast_curve);
    apply_lens_correction_postprocess(&mut image, &params.lens_correction);

    Ok(DecodeResult {
        image,
        exif: Default::default(),
        metadata: Vec::new(),
        exposure: params.exposure,
        highlight_recovery: params.highlight_recovery,
        white_balance: params.white_balance.clone(),
        noise_reduction: params.noise_reduction,
        rotation: params.rotation,
        tone_curve: params.tone_curve.clone(),
        color_cast_curve: params.color_cast_curve.clone(),
        lens_correction: params.lens_correction.clone(),
    })
}

pub async fn decode_with_params_from_bytes_async(
    raw_bytes: Arc<Vec<u8>>,
    params: DevelopParams,
) -> Result<DecodeResult> {
    tokio::task::spawn_blocking(move || {
        decode_with_params_from_bytes(raw_bytes.as_slice(), &params)
    })
    .await?
}

/// Full-quality decode for export: AHD demosaic, full resolution, with all DevelopParams applied.
pub fn decode_for_export(path: &Path, params: &DevelopParams) -> Result<DecodeResult> {
    let mut params = params.clone();
    params.clamp_in_place();

    let path_str = path
        .to_str()
        .ok_or_else(|| eyre!("path is not valid UTF-8"))?;
    let c_path = CString::new(path_str)?;

    let handle = LibRawHandle::new()?;

    check_libraw_error(unsafe { ffi::libraw_open_file(handle.as_ptr(), c_path.as_ptr()) })?;
    check_libraw_error(unsafe { ffi::libraw_unpack(handle.as_ptr()) })?;
    apply_develop_params(handle.as_ptr(), &params);
    // Override preview speed settings: full resolution + AHD for export quality.
    {
        let data = unsafe { &mut *handle.as_ptr() };
        data.params.half_size = 0;
        data.params.user_qual = 3; // 3 = AHD
    }
    check_libraw_error(unsafe { ffi::libraw_dcraw_process(handle.as_ptr()) })?;

    let mut errc = 0;
    let processed = unsafe { ffi::libraw_dcraw_make_mem_image(handle.as_ptr(), &mut errc) };
    check_libraw_error(errc)?;
    if processed.is_null() {
        return Err(eyre!("libraw_dcraw_make_mem_image returned null"));
    }

    let mut image = to_dynamic_image(processed)?;
    unsafe { ffi::libraw_dcraw_clear_mem(processed) };

    apply_tone_curve_postprocess(&mut image, &params.tone_curve);
    apply_color_cast_curve_postprocess(&mut image, &params.color_cast_curve);
    apply_lens_correction_postprocess(&mut image, &params.lens_correction);

    let exif = extract_exif(handle.as_ptr());
    let metadata = extract_metadata(path).unwrap_or_default();

    Ok(DecodeResult {
        image,
        exif,
        metadata,
        exposure: params.exposure,
        highlight_recovery: params.highlight_recovery,
        white_balance: params.white_balance.clone(),
        noise_reduction: params.noise_reduction,
        rotation: params.rotation,
        tone_curve: params.tone_curve.clone(),
        color_cast_curve: params.color_cast_curve.clone(),
        lens_correction: params.lens_correction.clone(),
    })
}

pub async fn decode_for_export_async(path: PathBuf, params: DevelopParams) -> Result<DecodeResult> {
    tokio::task::spawn_blocking(move || decode_for_export(&path, &params)).await?
}

fn extract_auto_adjust(ptr: *mut ffi::libraw_data_t) -> (f64, i32, WhiteBalance, u32) {
    let data = unsafe { &*ptr };
    let params = &data.params;

    let exposure = if params.exp_correc != 0 && params.exp_shift > 0.0 {
        (params.exp_shift as f64).log2()
    } else {
        0.0
    };

    let pre_mul = data.color.pre_mul;
    // Normalize pre_mul so minimum channel = 1.0 (LibRaw convention).
    let min_mul = pre_mul.iter().copied().fold(f32::MAX, f32::min).max(1e-6);
    let wb = WhiteBalance {
        r: (pre_mul[0] / min_mul).clamp(0.10, 8.0),
        g1: (pre_mul[1] / min_mul).clamp(0.10, 8.0),
        b: (pre_mul[2] / min_mul).clamp(0.10, 8.0),
        g2: (pre_mul[3] / min_mul).clamp(0.10, 8.0),
    };

    let noise_reduction = (params.threshold.max(0.0).round() as u32)
        .clamp(NOISE_REDUCTION_RANGE.min, NOISE_REDUCTION_RANGE.max);
    let exposure =
        exposure.clamp(EXPOSURE_RANGE.min, EXPOSURE_RANGE.max);

    (exposure, params.highlight.clamp(0, 9), wb, noise_reduction)
}

fn configure_postprocess_params(ptr: *mut ffi::libraw_data_t) {
    let data = unsafe { &mut *ptr };

    // Keep LibRaw from applying automatic brightness so later LUT controls are single-source.
    data.params.no_auto_bright = 1;
    // Neutral bright multiplier to avoid additional brightness scaling in LibRaw.
    data.params.bright = 1.0;
    // Preview: half-size (50% resolution) + bilinear demosaic for speed.
    data.params.half_size = 1;
    data.params.user_qual = 1; // 1 = bilinear
}

/// Apply DevelopParams to LibRaw output params before dcraw_process.
fn apply_develop_params(ptr: *mut ffi::libraw_data_t, params: &DevelopParams) {
    let data = unsafe { &mut *ptr };
    let p = &mut data.params;

    // Always set these constants.
    p.no_auto_bright = 1;
    p.bright = 1.0;

    // Exposure shift: 2^exposure_ev.
    if params.exposure != 0.0 {
        p.exp_correc = 1;
        p.exp_shift = (2.0_f32).powf(params.exposure as f32);
    } else {
        p.exp_correc = 0;
        p.exp_shift = 1.0;
    }

    // Highlight recovery.
    p.highlight = params.highlight_recovery;

    // White balance via user_mul (disable camera/auto WB).
    p.use_camera_wb = 0;
    p.use_auto_wb = 0;
    p.user_mul[0] = params.white_balance.r;
    p.user_mul[1] = params.white_balance.g1;
    p.user_mul[2] = params.white_balance.b;
    p.user_mul[3] = params.white_balance.g2;

    // Noise reduction.
    p.threshold = params.noise_reduction as f32;
    p.user_flip = rotation_to_libraw_user_flip(params.rotation);
    // Preview: half-size (50% resolution) + bilinear demosaic for speed.
    p.half_size = 1;
    p.user_qual = 1; // 1 = bilinear
}

fn rotation_to_libraw_user_flip(rotation: u8) -> i32 {
    match rotation % 4 {
        0 => 0,
        1 => 6,
        2 => 3,
        _ => 5,
    }
}

fn extract_metadata(path: &Path) -> Result<Vec<MetadataEntry>> {
    extract_all_metadata(path)
}

pub async fn decode_async(path: PathBuf) -> Result<DecodeResult> {
    tokio::task::spawn_blocking(move || decode(&path)).await?
}

fn to_dynamic_image(processed: *mut ffi::libraw_processed_image_t) -> Result<DynamicImage> {
    let p = unsafe { &*processed };
    if p.type_ != ffi::LIBRAW_IMAGE_BITMAP {
        return Err(eyre!("unsupported processed image format: {}", p.type_));
    }

    let width = p.width as u32;
    let height = p.height as u32;
    let colors = p.colors as usize;
    let bits = p.bits as usize;

    if colors != 3 {
        return Err(eyre!("unsupported color count: {}", colors));
    }

    let pixel_count = (width as usize) * (height as usize);

    if bits == 8 {
        let data_len = pixel_count * colors;
        let raw = unsafe { slice::from_raw_parts(p.data.as_ptr(), data_len) }.to_vec();
        let img = ImageBuffer::<Rgb<u8>, _>::from_raw(width, height, raw)
            .ok_or_else(|| eyre!("failed to build rgb8 image"))?;
        Ok(DynamicImage::ImageRgb8(img))
    } else if bits == 16 {
        let data_len = pixel_count * colors;
        let ptr = p.data.as_ptr() as *const u16;
        let raw = unsafe { slice::from_raw_parts(ptr, data_len) }.to_vec();
        let img = ImageBuffer::<Rgb<u16>, _>::from_raw(width, height, raw)
            .ok_or_else(|| eyre!("failed to build rgb16 image"))?;
        Ok(DynamicImage::ImageRgb16(img))
    } else {
        Err(eyre!("unsupported bit depth: {}", bits))
    }
}

fn apply_tone_curve_postprocess(image: &mut DynamicImage, curve: &ToneCurve) {
    if !curve.enabled {
        return;
    }

    match image {
        DynamicImage::ImageRgb8(img) => {
            let lut = build_tone_curve_lut_u8(curve);
            for px in img.pixels_mut() {
                px.0[0] = lut[px.0[0] as usize];
                px.0[1] = lut[px.0[1] as usize];
                px.0[2] = lut[px.0[2] as usize];
            }
        }
        DynamicImage::ImageRgb16(img) => {
            let lut = build_tone_curve_lut_u16(curve);
            for px in img.pixels_mut() {
                px.0[0] = lut[px.0[0] as usize];
                px.0[1] = lut[px.0[1] as usize];
                px.0[2] = lut[px.0[2] as usize];
            }
        }
        _ => {}
    }
}

fn build_tone_curve_lut_u8(curve: &ToneCurve) -> [u8; 256] {
    let mut lut = [0_u8; 256];
    for (i, out) in lut.iter_mut().enumerate() {
        let x = i as f32 / 255.0;
        let y = interpolate_curve_y(curve, x);
        *out = (y * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    lut
}

fn build_tone_curve_lut_u16(curve: &ToneCurve) -> Vec<u16> {
    let mut lut = vec![0_u16; 65_536];
    for (i, out) in lut.iter_mut().enumerate() {
        let x = i as f32 / 65_535.0;
        let y = interpolate_curve_y(curve, x);
        *out = (y * 65_535.0).round().clamp(0.0, 65_535.0) as u16;
    }
    lut
}

fn interpolate_curve_y(curve: &ToneCurve, x: f32) -> f32 {
    interpolate_linear_5(ToneCurve::FIXED_X, curve.points, x, 0.0, 1.0)
}

fn interpolate_linear_5(xs: [f32; 5], ys: [f32; 5], x: f32, y_min: f32, y_max: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);

    for seg in 0..(xs.len() - 1) {
        let x0 = xs[seg];
        let x1 = xs[seg + 1];
        if x >= x0 && x <= x1 {
            let y0 = ys[seg].clamp(y_min, y_max);
            let y1 = ys[seg + 1].clamp(y_min, y_max);
            let t = if (x1 - x0).abs() < f32::EPSILON {
                0.0
            } else {
                (x - x0) / (x1 - x0)
            };
            return (y0 + (y1 - y0) * t).clamp(y_min, y_max);
        }
    }

    ys[ys.len() - 1].clamp(y_min, y_max)
}

/// Convert HSL back to RGB (0-1 range)
fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (f32, f32, f32) {
    if s < f32::EPSILON {
        (l, l, l)
    } else {
        let c = if l < 0.5 {
            l * s * 2.0
        } else {
            (2.0 - l * 2.0) * s
        };
        let h = (h * 6.0) % 6.0;
        let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
        let m = l - c / 2.0;

        let (r, g, b) = match h.floor() as i32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };

        ((r + m).clamp(0.0, 1.0), (g + m).clamp(0.0, 1.0), (b + m).clamp(0.0, 1.0))
    }
}

fn apply_color_cast_curve_postprocess(image: &mut DynamicImage, curve: &ColorCastCurve) {
    if !curve.enabled {
        return;
    }

    match image {
        DynamicImage::ImageRgb8(img) => {
            for px in img.pixels_mut() {
                let r = px.0[0] as f32 / 255.0;
                let g = px.0[1] as f32 / 255.0;
                let b = px.0[2] as f32 / 255.0;

                let (r_out, g_out, b_out) = apply_color_cast_to_rgb(r, g, b, curve);
                if (r_out - r).abs() < f32::EPSILON
                    && (g_out - g).abs() < f32::EPSILON
                    && (b_out - b).abs() < f32::EPSILON
                {
                    continue;
                }

                px.0[0] = (r_out * 255.0).round().clamp(0.0, 255.0) as u8;
                px.0[1] = (g_out * 255.0).round().clamp(0.0, 255.0) as u8;
                px.0[2] = (b_out * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
        DynamicImage::ImageRgb16(img) => {
            for px in img.pixels_mut() {
                let r = px.0[0] as f32 / 65535.0;
                let g = px.0[1] as f32 / 65535.0;
                let b = px.0[2] as f32 / 65535.0;

                let (r_out, g_out, b_out) = apply_color_cast_to_rgb(r, g, b, curve);
                if (r_out - r).abs() < f32::EPSILON
                    && (g_out - g).abs() < f32::EPSILON
                    && (b_out - b).abs() < f32::EPSILON
                {
                    continue;
                }

                px.0[0] = (r_out * 65535.0).round().clamp(0.0, 65535.0) as u16;
                px.0[1] = (g_out * 65535.0).round().clamp(0.0, 65535.0) as u16;
                px.0[2] = (b_out * 65535.0).round().clamp(0.0, 65535.0) as u16;
            }
        }
        _ => {}
    }
}

fn apply_lens_correction_postprocess(image: &mut DynamicImage, correction: &LensCorrection) {
    if correction.is_effectively_neutral() {
        return;
    }

    match image {
        DynamicImage::ImageRgb8(img) => {
            let src = img.clone();
            let w = src.width();
            let h = src.height();
            let max_dim = f64::from(w.max(h));
            if max_dim <= 1.0 {
                return;
            }

            let half_span = max_dim / 2.0;
            let cx = (f64::from(w) - 1.0) / 2.0 + correction.cx * half_span;
            let cy = (f64::from(h) - 1.0) / 2.0 + correction.cy * half_span;

            for y in 0..h {
                for x in 0..w {
                    let nx = (f64::from(x) - cx) / half_span;
                    let ny = (f64::from(y) - cy) / half_span;
                    let r2 = nx * nx + ny * ny;
                    let r4 = r2 * r2;
                    let r6 = r4 * r2;
                    let r8 = r4 * r4;
                    let factor =
                        1.0 + correction.k0 * r2 + correction.k1 * r4 + correction.k2 * r6 + correction.k3 * r8;
                    let sx = cx + (nx * factor) * half_span;
                    let sy = cy + (ny * factor) * half_span;
                    img.put_pixel(x, y, sample_bilinear_u8(&src, sx, sy));
                }
            }
        }
        DynamicImage::ImageRgb16(img) => {
            let src = img.clone();
            let w = src.width();
            let h = src.height();
            let max_dim = f64::from(w.max(h));
            if max_dim <= 1.0 {
                return;
            }

            let half_span = max_dim / 2.0;
            let cx = (f64::from(w) - 1.0) / 2.0 + correction.cx * half_span;
            let cy = (f64::from(h) - 1.0) / 2.0 + correction.cy * half_span;

            for y in 0..h {
                for x in 0..w {
                    let nx = (f64::from(x) - cx) / half_span;
                    let ny = (f64::from(y) - cy) / half_span;
                    let r2 = nx * nx + ny * ny;
                    let r4 = r2 * r2;
                    let r6 = r4 * r2;
                    let r8 = r4 * r4;
                    let factor =
                        1.0 + correction.k0 * r2 + correction.k1 * r4 + correction.k2 * r6 + correction.k3 * r8;
                    let sx = cx + (nx * factor) * half_span;
                    let sy = cy + (ny * factor) * half_span;
                    img.put_pixel(x, y, sample_bilinear_u16(&src, sx, sy));
                }
            }
        }
        _ => {}
    }
}

fn sample_bilinear_u8(src: &ImageBuffer<Rgb<u8>, Vec<u8>>, x: f64, y: f64) -> Rgb<u8> {
    let w = src.width();
    let h = src.height();
    if x < 0.0 || y < 0.0 || x > f64::from(w - 1) || y > f64::from(h - 1) {
        return Rgb([0, 0, 0]);
    }

    let x0 = x.floor() as u32;
    let y0 = y.floor() as u32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = (x - f64::from(x0)) as f32;
    let ty = (y - f64::from(y0)) as f32;

    let p00 = src.get_pixel(x0, y0).0;
    let p10 = src.get_pixel(x1, y0).0;
    let p01 = src.get_pixel(x0, y1).0;
    let p11 = src.get_pixel(x1, y1).0;

    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let mut out = [0_u8; 3];
    for c in 0..3 {
        let top = lerp(p00[c] as f32, p10[c] as f32, tx);
        let bot = lerp(p01[c] as f32, p11[c] as f32, tx);
        let v = lerp(top, bot, ty).round().clamp(0.0, 255.0);
        out[c] = v as u8;
    }
    Rgb(out)
}

fn sample_bilinear_u16(src: &ImageBuffer<Rgb<u16>, Vec<u16>>, x: f64, y: f64) -> Rgb<u16> {
    let w = src.width();
    let h = src.height();
    if x < 0.0 || y < 0.0 || x > f64::from(w - 1) || y > f64::from(h - 1) {
        return Rgb([0, 0, 0]);
    }

    let x0 = x.floor() as u32;
    let y0 = y.floor() as u32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = (x - f64::from(x0)) as f32;
    let ty = (y - f64::from(y0)) as f32;

    let p00 = src.get_pixel(x0, y0).0;
    let p10 = src.get_pixel(x1, y0).0;
    let p01 = src.get_pixel(x0, y1).0;
    let p11 = src.get_pixel(x1, y1).0;

    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let mut out = [0_u16; 3];
    for c in 0..3 {
        let top = lerp(p00[c] as f32, p10[c] as f32, tx);
        let bot = lerp(p01[c] as f32, p11[c] as f32, tx);
        let v = lerp(top, bot, ty).round().clamp(0.0, 65535.0);
        out[c] = v as u16;
    }
    Rgb(out)
}

fn interpolate_color_cast_amount(curve: &ColorCastCurve, x: f32) -> f32 {
    interpolate_linear_5(ColorCastCurve::FIXED_X, curve.amount, x, 0.0, 1.0)
}

fn interpolate_color_cast_saturation(curve: &ColorCastCurve, x: f32) -> f32 {
    interpolate_linear_5(ColorCastCurve::FIXED_X, curve.saturation, x, 0.0, 1.0)
}

fn apply_color_cast_to_rgb(r: f32, g: f32, b: f32, curve: &ColorCastCurve) -> (f32, f32, f32) {
    let tonal_x = rgb_luma(r, g, b);
    let target_hue = interpolate_color_cast_hue(curve, tonal_x) / 360.0;
    let amount = interpolate_color_cast_amount(curve, tonal_x);
    let tint_saturation = interpolate_color_cast_saturation(curve, tonal_x);
    let strength = (amount.clamp(0.0, 1.0) * tint_saturation.clamp(0.0, 1.0)).clamp(0.0, 1.0);

    if strength < f32::EPSILON {
        return (r, g, b);
    }

    let (tint_r, tint_g, tint_b) = hsl_to_rgb(target_hue, 1.0, tonal_x.clamp(0.0, 1.0));

    (
        lerp_channel(r, tint_r, strength),
        lerp_channel(g, tint_g, strength),
        lerp_channel(b, tint_b, strength),
    )
}

fn interpolate_color_cast_hue(curve: &ColorCastCurve, x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    let xs = ColorCastCurve::FIXED_X;
    let ys = curve.hue_degrees;

    for seg in 0..(xs.len() - 1) {
        let x0 = xs[seg];
        let x1 = xs[seg + 1];
        if x >= x0 && x <= x1 {
            let y0 = normalize_hue_degrees(ys[seg]);
            let y1 = normalize_hue_degrees(ys[seg + 1]);
            let t = if (x1 - x0).abs() < f32::EPSILON {
                0.0
            } else {
                (x - x0) / (x1 - x0)
            };
            return normalize_hue_degrees(y0 + shortest_hue_delta_degrees(y0, y1) * t);
        }
    }

    normalize_hue_degrees(ys[ys.len() - 1])
}

fn normalize_hue_degrees(h: f32) -> f32 {
    h.rem_euclid(360.0)
}

fn shortest_hue_delta_degrees(from: f32, to: f32) -> f32 {
    (to - from + 540.0).rem_euclid(360.0) - 180.0
}

fn rgb_luma(r: f32, g: f32, b: f32) -> f32 {
    (0.2126 * r + 0.7152 * g + 0.0722 * b).clamp(0.0, 1.0)
}

fn lerp_channel(from: f32, to: f32, t: f32) -> f32 {
    (from + (to - from) * t.clamp(0.0, 1.0)).clamp(0.0, 1.0)
}

fn extract_exif(ptr: *mut ffi::libraw_data_t) -> ExifInfo {
    let width = unsafe { ffi::libraw_get_iwidth(ptr) }.max(0) as u32;
    let height = unsafe { ffi::libraw_get_iheight(ptr) }.max(0) as u32;

    let imgother = unsafe { ffi::libraw_get_imgother(ptr) };
    let iparams = unsafe { ffi::libraw_get_iparams(ptr) };
    let lensinfo = unsafe { ffi::libraw_get_lensinfo(ptr) };

    let (iso, shutter_speed, aperture, date_time) = if imgother.is_null() {
        (None, None, None, None)
    } else {
        let other = unsafe { &*imgother };
        (
            if other.iso_speed > 0.0 {
                Some(other.iso_speed.round() as u32)
            } else {
                None
            },
            format_shutter(other.shutter),
            format_aperture(other.aperture),
            format_timestamp(other.timestamp),
        )
    };

    ExifInfo {
        date_time,
        width,
        height,
        iso,
        shutter_speed,
        aperture,
        camera_model: if iparams.is_null() {
            None
        } else {
            c_char_array_to_string(unsafe { (&(*iparams).model).as_ptr() })
        },
        lens: if lensinfo.is_null() {
            None
        } else {
            c_char_array_to_string(unsafe { (&(*lensinfo).lens).as_ptr() })
        },
    }
}

fn check_libraw_error(code: i32) -> Result<()> {
    if code == 0 {
        Ok(())
    } else {
        let message = unsafe {
            let p = ffi::libraw_strerror(code);
            if p.is_null() {
                format!("LibRaw error {}", code)
            } else {
                CStr::from_ptr(p).to_string_lossy().to_string()
            }
        };
        Err(eyre!(message))
    }
}

fn c_char_array_to_string(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    let s = unsafe { CStr::from_ptr(ptr) }.to_string_lossy().trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

fn format_shutter(value: f32) -> Option<String> {
    if value <= 0.0 {
        return None;
    }
    if value < 1.0 {
        Some(format!("1/{:.0}s", 1.0 / value))
    } else {
        Some(format!("{:.1}s", value))
    }
}

fn format_aperture(value: f32) -> Option<String> {
    if value <= 0.0 {
        None
    } else {
        Some(format!("f/{:.1}", value))
    }
}

fn format_timestamp(unix_seconds: i64) -> Option<String> {
    if unix_seconds <= 0 {
        return None;
    }

    let dt = OffsetDateTime::from_unix_timestamp(unix_seconds).ok()?;
    Some(format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        dt.year(),
        dt.month() as u8,
        dt.day(),
        dt.hour(),
        dt.minute(),
        dt.second()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::develop::params::{ColorCastCurve, ToneCurve};
    use image::{DynamicImage, ImageBuffer, Rgb};

    #[test]
    fn shutter_is_formatted_for_fraction_and_seconds() {
        assert_eq!(format_shutter(0.004), Some("1/250s".to_string()));
        assert_eq!(format_shutter(1.5), Some("1.5s".to_string()));
        assert_eq!(format_shutter(0.0), None);
    }

    #[test]
    fn aperture_is_formatted() {
        assert_eq!(format_aperture(2.8), Some("f/2.8".to_string()));
        assert_eq!(format_aperture(0.0), None);
    }

    #[test]
    fn timestamp_is_formatted() {
        assert_eq!(
            format_timestamp(1_710_512_400),
            Some("2024-03-15 14:20:00".to_string())
        );
        assert_eq!(format_timestamp(0), None);
    }

    #[test]
    fn decode_returns_error_for_missing_file() {
        let result = decode(Path::new("./tests/assets/does_not_exist.dng"));
        assert!(result.is_err());
    }

    #[test]
    fn decode_dng_returns_valid_exif() {
        let path = Path::new("tests/assets/img.dng");
        if !path.exists() {
            return; // skip if no test DNG
        }
        let result = decode(path).expect("decode should succeed");
        assert!(result.exif.width > 0);
        assert!(result.exif.height > 0);
    }

    #[test]
    fn decode_with_params_succeeds_on_dng() {
        let path = Path::new("tests/assets/img.dng");
        if !path.exists() {
            return;
        }
        let params = DevelopParams::default();
        let result = decode_with_params(path, &params).expect("decode_with_params should succeed");
        // exif/metadata are intentionally empty in decode_with_params (ParamChange path);
        // only the image dimensions and applied params are asserted here.
        assert!(result.image.width() > 0 && result.image.height() > 0);
        assert_eq!(result.exposure, params.exposure);
        assert_eq!(result.highlight_recovery, params.highlight_recovery);
        assert_eq!(result.noise_reduction, params.noise_reduction);
        assert_eq!(result.rotation, params.rotation);
    }

    #[test]
    fn decode_with_params_applies_param_values() {
        let path = Path::new("tests/assets/img.dng");
        if !path.exists() {
            return;
        }
        use crate::develop::params::WhiteBalance;
        let params = DevelopParams {
            exposure: 1.0,
            highlight_recovery: 3,
            white_balance: WhiteBalance { r: 2.0, g1: 1.0, b: 1.5, g2: 1.0 },
            noise_reduction: 100,
            rotation: 3,
            tone_curve: Default::default(),
            color_cast_curve: Default::default(),
            lens_correction: Default::default(),
        };
        let result = decode_with_params(path, &params).expect("decode");
        // Result should reflect the applied params.
        assert!((result.exposure - 1.0).abs() < 1e-9);
        assert_eq!(result.highlight_recovery, 3);
        assert_eq!(result.noise_reduction, 100);
        assert_eq!(result.rotation, 3);
    }

    #[test]
    fn decode_uses_embedded_xmp_params_on_initial_load() {
        let src = Path::new("tests/assets/img.dng");
        if !src.exists() {
            return;
        }

        let original = std::fs::read(src).expect("read source dng");
        let mut tmp = tempfile::Builder::new()
            .suffix(".dng")
            .tempfile()
            .expect("tempfile");
        use std::io::Write;
        tmp.write_all(&original).expect("write temp dng");

        use crate::develop::params::WhiteBalance;
        let params = DevelopParams {
            exposure: 0.9,
            highlight_recovery: 4,
            white_balance: WhiteBalance { r: 2.2, g1: 1.0, b: 1.6, g2: 1.0 },
            noise_reduction: 120,
            rotation: 2,
            tone_curve: Default::default(),
            color_cast_curve: Default::default(),
            lens_correction: Default::default(),
        };

        crate::develop::save::save_params_to_dng(tmp.path(), &params)
            .expect("save embedded xmp");

        let result = decode(tmp.path()).expect("decode should succeed");
        assert!((result.exposure - params.exposure).abs() < 1e-9);
        assert_eq!(result.highlight_recovery, params.highlight_recovery);
        assert_eq!(result.noise_reduction, params.noise_reduction);
        assert_eq!(result.white_balance, params.white_balance);
        assert_eq!(result.rotation, params.rotation);
    }

    #[test]
    fn rotation_to_libraw_flip_mapping_is_expected() {
        assert_eq!(rotation_to_libraw_user_flip(0), 0);
        assert_eq!(rotation_to_libraw_user_flip(1), 6);
        assert_eq!(rotation_to_libraw_user_flip(2), 3);
        assert_eq!(rotation_to_libraw_user_flip(3), 5);
        assert_eq!(rotation_to_libraw_user_flip(4), 0);
    }

    #[test]
    fn tone_curve_postprocess_is_noop_when_disabled() {
        let mut img = DynamicImage::ImageRgb8(
            ImageBuffer::from_pixel(1, 1, Rgb([64_u8, 128_u8, 255_u8]))
        );
        let curve = ToneCurve {
            points: [0.0, 0.1, 0.4, 0.8, 1.0],
            enabled: false,
        };

        apply_tone_curve_postprocess(&mut img, &curve);
        let px = img.to_rgb8().get_pixel(0, 0).0;
        assert_eq!(px, [64_u8, 128_u8, 255_u8]);
    }

    #[test]
    fn tone_curve_postprocess_applies_enabled_curve() {
        let mut img = DynamicImage::ImageRgb8(
            ImageBuffer::from_pixel(1, 1, Rgb([64_u8, 128_u8, 192_u8]))
        );
        let curve = ToneCurve {
            // Mild S-curve like response
            points: [0.0, 0.18, 0.5, 0.86, 1.0],
            enabled: true,
        };

        let before = img.to_rgb8().get_pixel(0, 0).0;
        apply_tone_curve_postprocess(&mut img, &curve);
        let after = img.to_rgb8().get_pixel(0, 0).0;

        assert_ne!(before, after);
    }

    #[test]
    fn color_cast_curve_postprocess_positive_amount_blends_toward_target_hue() {
        let mut img = DynamicImage::ImageRgb8(
            ImageBuffer::from_pixel(1, 1, Rgb([255_u8, 0_u8, 0_u8]))
        );
        let curve = ColorCastCurve {
            hue_degrees: [180.0, 180.0, 180.0, 180.0, 180.0],
            amount: [1.0, 1.0, 1.0, 1.0, 1.0],
            saturation: [1.0, 1.0, 1.0, 1.0, 1.0],
            enabled: true,
        };

        apply_color_cast_curve_postprocess(&mut img, &curve);
        let px = img.to_rgb8().get_pixel(0, 0).0;
        assert!(px[1] > px[0]);
        assert!(px[2] > px[0]);
    }

    #[test]
    fn color_cast_curve_postprocess_zero_amount_is_noop() {
        let mut img = DynamicImage::ImageRgb8(
            ImageBuffer::from_pixel(1, 1, Rgb([0_u8, 255_u8, 0_u8]))
        );
        let curve = ColorCastCurve {
            hue_degrees: [180.0, 180.0, 180.0, 180.0, 180.0],
            amount: [0.0, 0.0, 0.0, 0.0, 0.0],
            saturation: [1.0, 1.0, 1.0, 1.0, 1.0],
            enabled: true,
        };

        apply_color_cast_curve_postprocess(&mut img, &curve);
        let px = img.to_rgb8().get_pixel(0, 0).0;
        assert_eq!(px, [0_u8, 255_u8, 0_u8]);
    }

    #[test]
    fn color_cast_curve_postprocess_tints_grayscale_uniformly() {
        let mut img = DynamicImage::ImageRgb8(
            ImageBuffer::from_pixel(1, 1, Rgb([32_u8, 32_u8, 32_u8]))
        );
        let curve = ColorCastCurve {
            hue_degrees: [180.0, 180.0, 180.0, 180.0, 180.0],
            amount: [1.0, 1.0, 1.0, 1.0, 1.0],
            saturation: [1.0, 1.0, 1.0, 1.0, 1.0],
            enabled: true,
        };

        apply_color_cast_curve_postprocess(&mut img, &curve);
        let px = img.to_rgb8().get_pixel(0, 0).0;
        assert!(px[1] > px[0]);
        assert!(px[2] > px[0]);
    }
}
