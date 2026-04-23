use color_eyre::eyre::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(dead_code)]
pub struct ParamRange<T> {
    pub min: T,
    pub max: T,
    pub default: T,
    pub step: T,
    pub large_step: T,
}

pub const EXPOSURE_RANGE: ParamRange<f64> = ParamRange {
    min: -2.0,
    max: 3.0,
    default: 0.0,
    step: 0.1,
    large_step: 0.5,
};

pub const HIGHLIGHT_RECOVERY_RANGE: ParamRange<i32> = ParamRange {
    min: 0,
    max: 9,
    default: 0,
    step: 1,
    large_step: 3,
};

pub const WHITE_BALANCE_RANGE: ParamRange<f32> = ParamRange {
    min: 0.10,
    max: 8.00,
    default: 1.0,
    step: 0.01,
    large_step: 0.10,
};

pub const NOISE_REDUCTION_RANGE: ParamRange<u32> = ParamRange {
    min: 0,
    max: 1000,
    default: 0,
    step: 10,
    large_step: 100,
};

pub const TONE_CURVE_RANGE: ParamRange<f32> = ParamRange {
    min: 0.0,
    max: 1.0,
    default: 0.5,
    step: 0.01,
    large_step: 0.10,
};

pub const COLOR_CAST_CURVE_AMOUNT_RANGE: ParamRange<f32> = ParamRange {
    min: 0.0,
    max: 1.0,
    default: 0.0,
    step: 0.01,
    large_step: 0.10,
};

pub const COLOR_CAST_CURVE_HUE_RANGE: ParamRange<f32> = ParamRange {
    min: 0.0,
    max: 360.0,
    default: 0.0,
    step: 1.0,
    large_step: 10.0,
};

pub const COLOR_CAST_CURVE_SATURATION_RANGE: ParamRange<f32> = ParamRange {
    min: 0.0,
    max: 1.0,
    default: 0.0,
    step: 0.01,
    large_step: 0.10,
};

pub const LENS_CORR_K_RANGE: ParamRange<f64> = ParamRange {
    min: -2.0,
    max: 2.0,
    default: 0.0,
    step: 0.001,
    large_step: 0.01,
};

pub const LENS_CORR_CENTER_RANGE: ParamRange<f64> = ParamRange {
    min: -1.0,
    max: 1.0,
    default: 0.0,
    step: 0.001,
    large_step: 0.01,
};

pub const JPEG_QUALITY_RANGE: ParamRange<u8> = ParamRange {
    min: 1,
    max: 100,
    default: 85,
    step: 1,
    large_step: 5,
};

pub const PNG_COMPRESSION_RANGE: ParamRange<u8> = ParamRange {
    min: 0,
    max: 9,
    default: 6,
    step: 1,
    large_step: 2,
};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum ExportFormat {
    Jpeg,
    Png,
}

impl ExportFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Jpeg => "JPG",
            Self::Png => "PNG",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Jpeg => Self::Png,
            Self::Png => Self::Jpeg,
        }
    }

    pub fn prev(self) -> Self {
        self.next()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExportParams {
    pub output_dir: String,
    pub file_name: String,
    pub format: ExportFormat,
    pub jpeg_quality: u8,
    pub png_compression: u8,
    pub overwrite_confirmed: bool,
}

impl Default for ExportParams {
    fn default() -> Self {
        Self {
            output_dir: ".".to_string(),
            file_name: "export".to_string(),
            format: ExportFormat::Jpeg,
            jpeg_quality: JPEG_QUALITY_RANGE.default,
            png_compression: PNG_COMPRESSION_RANGE.default,
            overwrite_confirmed: false,
        }
    }
}

impl ExportParams {
    pub fn from_source_path(path: &Path, format: ExportFormat) -> Self {
        let output_dir = path
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| ".".to_string());

        let file_name = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "export".to_string());

        Self {
            output_dir,
            file_name,
            format,
            ..Self::default()
        }
    }

    pub fn clamp_in_place(&mut self) {
        self.jpeg_quality = self
            .jpeg_quality
            .clamp(JPEG_QUALITY_RANGE.min, JPEG_QUALITY_RANGE.max);
        self.png_compression = self
            .png_compression
            .clamp(PNG_COMPRESSION_RANGE.min, PNG_COMPRESSION_RANGE.max);
    }
}

/// Tone curve with 5 fixed x-coordinates: [0.0, 0.25, 0.5, 0.75, 1.0].
/// Only y-values (range [0,1]) are editable.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ToneCurve {
    /// Y-values for the 5 fixed control points. x-values are always [0, 0.25, 0.5, 0.75, 1.0].
    pub points: [f32; 5],
    /// Whether tone curve is enabled.
    pub enabled: bool,
}

impl Default for ToneCurve {
    fn default() -> Self {
        Self {
            // Linear curve by default: y = x for all points.
            points: [0.0, 0.25, 0.5, 0.75, 1.0],
            enabled: false,
        }
    }
}

impl ToneCurve {
    /// Fixed x-coordinates for the 5 control points.
    pub const FIXED_X: [f32; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];

    /// Linear curve: y = x for all points.
    pub fn linear() -> Self {
        Self {
            points: [0.0, 0.25, 0.5, 0.75, 1.0],
            enabled: false,
        }
    }
}

/// Color cast curve with 5 fixed x-coordinates: [0.0, 0.25, 0.5, 0.75, 1.0].
/// Each point stores target hue in degrees [0,360], amount [0,1], and tint saturation [0,1].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ColorCastCurve {
    /// Hue targets in degrees for fixed brightness bins.
    pub hue_degrees: [f32; 5],
    /// Blend amount for fixed brightness bins.
    pub amount: [f32; 5],
    /// Tint saturation per point. 0 keeps original chroma, 1 applies full tint chroma.
    #[serde(default = "default_color_cast_curve_saturation")]
    pub saturation: [f32; 5],
    /// Whether color cast curve is enabled.
    pub enabled: bool,
}

fn default_color_cast_curve_saturation() -> [f32; 5] {
    [COLOR_CAST_CURVE_SATURATION_RANGE.default; 5]
}

impl Default for ColorCastCurve {
    fn default() -> Self {
        Self {
            hue_degrees: [0.0, 0.0, 0.0, 0.0, 0.0],
            amount: [0.0, 0.0, 0.0, 0.0, 0.0],
            saturation: default_color_cast_curve_saturation(),
            enabled: false,
        }
    }
}

impl ColorCastCurve {
    /// Fixed x-coordinates for the 5 control points (brightness values).
    pub const FIXED_X: [f32; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];

    /// Neutral curve: no color cast across all points.
    pub fn neutral() -> Self {
        Self::default()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LensCorrection {
    pub enabled: bool,
    pub k0: f64,
    pub k1: f64,
    pub k2: f64,
    pub k3: f64,
    pub cx: f64,
    pub cy: f64,
}

impl Default for LensCorrection {
    fn default() -> Self {
        Self::neutral()
    }
}

impl LensCorrection {
    pub fn neutral() -> Self {
        Self {
            enabled: false,
            k0: LENS_CORR_K_RANGE.default,
            k1: LENS_CORR_K_RANGE.default,
            k2: LENS_CORR_K_RANGE.default,
            k3: LENS_CORR_K_RANGE.default,
            cx: LENS_CORR_CENTER_RANGE.default,
            cy: LENS_CORR_CENTER_RANGE.default,
        }
    }

    pub fn is_effectively_neutral(&self) -> bool {
        !self.enabled
            || (self.k0.abs() <= f64::EPSILON
                && self.k1.abs() <= f64::EPSILON
                && self.k2.abs() <= f64::EPSILON
                && self.k3.abs() <= f64::EPSILON
                && self.cx.abs() <= f64::EPSILON
                && self.cy.abs() <= f64::EPSILON)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WhiteBalance {
    pub r: f32,
    pub g1: f32,
    pub b: f32,
    pub g2: f32,
}

impl Default for WhiteBalance {
    fn default() -> Self {
        Self {
            r: WHITE_BALANCE_RANGE.default,
            g1: WHITE_BALANCE_RANGE.default,
            b: WHITE_BALANCE_RANGE.default,
            g2: WHITE_BALANCE_RANGE.default,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DevelopParams {
    #[serde(default = "default_exposure")]
    pub exposure: f64,
    #[serde(default = "default_highlight_recovery")]
    pub highlight_recovery: i32,
    #[serde(default)]
    pub white_balance: WhiteBalance,
    #[serde(default = "default_noise_reduction")]
    pub noise_reduction: u32,
    #[serde(default)]
    pub tone_curve: ToneCurve,
    #[serde(default)]
    pub color_cast_curve: ColorCastCurve,
    #[serde(default)]
    pub lens_correction: LensCorrection,
}

fn default_exposure() -> f64 {
    EXPOSURE_RANGE.default
}

fn default_highlight_recovery() -> i32 {
    HIGHLIGHT_RECOVERY_RANGE.default
}

fn default_noise_reduction() -> u32 {
    NOISE_REDUCTION_RANGE.default
}

fn default_color_cast_curve() -> ColorCastCurve {
    ColorCastCurve::default()
}

fn default_lens_correction() -> LensCorrection {
    LensCorrection::default()
}

impl Default for DevelopParams {
    fn default() -> Self {
        Self {
            exposure: default_exposure(),
            highlight_recovery: default_highlight_recovery(),
            white_balance: WhiteBalance::default(),
            noise_reduction: default_noise_reduction(),
            tone_curve: ToneCurve::default(),
            color_cast_curve: default_color_cast_curve(),
            lens_correction: default_lens_correction(),
        }
    }
}

impl DevelopParams {
    pub fn to_yaml(&self) -> Result<String> {
        Ok(serde_yaml::to_string(self)?)
    }

    pub fn from_yaml(yaml: &str) -> Result<Self> {
        Ok(serde_yaml::from_str(yaml)?)
    }

    pub fn clamp_in_place(&mut self) {
        if self.exposure.is_nan() || self.exposure.is_infinite() {
            self.exposure = EXPOSURE_RANGE.default;
        } else {
            self.exposure = self.exposure.clamp(EXPOSURE_RANGE.min, EXPOSURE_RANGE.max);
        }

        self.highlight_recovery = self
            .highlight_recovery
            .clamp(HIGHLIGHT_RECOVERY_RANGE.min, HIGHLIGHT_RECOVERY_RANGE.max);

        let clamp_wb = |v: f32| {
            if v.is_nan() || v.is_infinite() {
                WHITE_BALANCE_RANGE.default
            } else {
                v.clamp(WHITE_BALANCE_RANGE.min, WHITE_BALANCE_RANGE.max)
            }
        };
        self.white_balance.r = clamp_wb(self.white_balance.r);
        self.white_balance.g1 = clamp_wb(self.white_balance.g1);
        self.white_balance.b = clamp_wb(self.white_balance.b);
        self.white_balance.g2 = clamp_wb(self.white_balance.g2);

        self.noise_reduction = self
            .noise_reduction
            .clamp(NOISE_REDUCTION_RANGE.min, NOISE_REDUCTION_RANGE.max);

        // Clamp tone curve y-values to [0, 1]
        for y in &mut self.tone_curve.points {
            if y.is_nan() || y.is_infinite() {
                *y = 0.5;
            } else {
                *y = y.clamp(0.0, 1.0);
            }
        }

        for h in &mut self.color_cast_curve.hue_degrees {
            if h.is_nan() || h.is_infinite() {
                *h = COLOR_CAST_CURVE_HUE_RANGE.default;
            } else {
                *h = h.clamp(COLOR_CAST_CURVE_HUE_RANGE.min, COLOR_CAST_CURVE_HUE_RANGE.max);
            }
        }

        for a in &mut self.color_cast_curve.amount {
            if a.is_nan() || a.is_infinite() {
                *a = COLOR_CAST_CURVE_AMOUNT_RANGE.default;
            } else {
                *a = a.clamp(COLOR_CAST_CURVE_AMOUNT_RANGE.min, COLOR_CAST_CURVE_AMOUNT_RANGE.max);
            }
        }

        for s in &mut self.color_cast_curve.saturation {
            if s.is_nan() || s.is_infinite() {
                *s = COLOR_CAST_CURVE_SATURATION_RANGE.default;
            } else {
                *s = s.clamp(
                    COLOR_CAST_CURVE_SATURATION_RANGE.min,
                    COLOR_CAST_CURVE_SATURATION_RANGE.max,
                );
            }
        }

        let clamp_k = |v: f64| {
            if v.is_nan() || v.is_infinite() {
                LENS_CORR_K_RANGE.default
            } else {
                v.clamp(LENS_CORR_K_RANGE.min, LENS_CORR_K_RANGE.max)
            }
        };
        let clamp_center = |v: f64| {
            if v.is_nan() || v.is_infinite() {
                LENS_CORR_CENTER_RANGE.default
            } else {
                v.clamp(LENS_CORR_CENTER_RANGE.min, LENS_CORR_CENTER_RANGE.max)
            }
        };

        self.lens_correction.k0 = clamp_k(self.lens_correction.k0);
        self.lens_correction.k1 = clamp_k(self.lens_correction.k1);
        self.lens_correction.k2 = clamp_k(self.lens_correction.k2);
        self.lens_correction.k3 = clamp_k(self.lens_correction.k3);
        self.lens_correction.cx = clamp_center(self.lens_correction.cx);
        self.lens_correction.cy = clamp_center(self.lens_correction.cy);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_values_are_expected() {
        let params = DevelopParams::default();
        assert_eq!(params.exposure, 0.0);
        assert_eq!(params.highlight_recovery, 0);
        assert_eq!(params.white_balance, WhiteBalance { r: 1.0, g1: 1.0, b: 1.0, g2: 1.0 });
        assert_eq!(params.noise_reduction, 0);
        assert_eq!(params.tone_curve, ToneCurve::default());
        assert_eq!(params.tone_curve.points, [0.0, 0.25, 0.5, 0.75, 1.0]);
        assert!(!params.tone_curve.enabled);
        assert_eq!(params.color_cast_curve, ColorCastCurve::default());
        assert_eq!(params.color_cast_curve.hue_degrees, [0.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(params.color_cast_curve.amount, [0.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(params.color_cast_curve.saturation, [0.0, 0.0, 0.0, 0.0, 0.0]);
        assert!(!params.color_cast_curve.enabled);
        assert_eq!(params.lens_correction, LensCorrection::neutral());
    }

    #[test]
    fn yaml_round_trip_works() {
        let original = DevelopParams {
            exposure: 0.5,
            highlight_recovery: 2,
            white_balance: WhiteBalance { r: 2.46, g1: 1.0, b: 1.74, g2: 1.0 },
            noise_reduction: 0,
            tone_curve: ToneCurve {
                points: [0.0, 0.2, 0.6, 0.8, 1.0],
                enabled: true,
            },
            color_cast_curve: ColorCastCurve {
                hue_degrees: [190.0, 190.0, 30.0, 30.0, 30.0],
                amount: [0.30, 0.20, 0.10, 0.10, 0.20],
                saturation: [0.50, 0.40, 0.30, 0.20, 0.10],
                enabled: true,
            },
            lens_correction: LensCorrection {
                enabled: true,
                k0: 0.01,
                k1: -0.02,
                k2: 0.03,
                k3: 0.04,
                cx: -0.1,
                cy: 0.2,
            },
        };
        let yaml = original.to_yaml().expect("serialize should work");
        let decoded = DevelopParams::from_yaml(&yaml).expect("deserialize should work");
        assert_eq!(original, decoded);
    }

    #[test]
    fn yaml_partial_uses_defaults() {
        let yaml = "exposure: 1.0\n";
        let decoded = DevelopParams::from_yaml(yaml).expect("deserialize should work");
        assert_eq!(decoded.exposure, 1.0);
        assert_eq!(decoded.white_balance, WhiteBalance::default());
        assert_eq!(decoded.noise_reduction, 0);
        assert_eq!(decoded.tone_curve, ToneCurve::default());
    }

    #[test]
    fn yaml_unknown_field_is_ignored() {
        let yaml = "exposure: 0.1\nunknown_field: 42\n";
        let decoded = DevelopParams::from_yaml(yaml).expect("deserialize should work");
        assert_eq!(decoded.exposure, 0.1);
    }

    #[test]
    fn clamp_in_place_clamps_out_of_range() {
        let mut params = DevelopParams {
            exposure: 10.0,
            highlight_recovery: -5,
            white_balance: WhiteBalance { r: 0.0, g1: 100.0, b: 1.0, g2: 1.0 },
            noise_reduction: 9999,
            tone_curve: ToneCurve {
                points: [-0.5, 0.2, 0.5, 1.5, 2.0],
                enabled: true,
            },
            color_cast_curve: ColorCastCurve {
                hue_degrees: [-30.0, 40.0, 400.0, f32::NAN, f32::INFINITY],
                amount: [-2.0, 0.2, 0.5, 2.0, f32::NEG_INFINITY],
                saturation: [-1.0, 0.2, 0.5, 2.0, f32::NAN],
                enabled: true,
            },
            lens_correction: LensCorrection {
                enabled: true,
                k0: -3.0,
                k1: 3.0,
                k2: f64::INFINITY,
                k3: f64::NEG_INFINITY,
                cx: -2.0,
                cy: 2.0,
            },
        };
        params.clamp_in_place();
        assert_eq!(params.exposure, EXPOSURE_RANGE.max);
        assert_eq!(params.highlight_recovery, HIGHLIGHT_RECOVERY_RANGE.min);
        assert!((params.white_balance.r - WHITE_BALANCE_RANGE.min).abs() < 1e-5);
        assert!((params.white_balance.g1 - WHITE_BALANCE_RANGE.max).abs() < 1e-3);
        assert_eq!(params.noise_reduction, NOISE_REDUCTION_RANGE.max);
        // Tone curve points should be clamped to [0, 1]
        assert_eq!(params.tone_curve.points[0], 0.0);
        assert_eq!(params.tone_curve.points[1], 0.2);
        assert_eq!(params.tone_curve.points[2], 0.5);
        assert_eq!(params.tone_curve.points[3], 1.0);
        assert_eq!(params.tone_curve.points[4], 1.0);
        assert_eq!(params.color_cast_curve.saturation[0], 0.0);
        assert_eq!(params.color_cast_curve.saturation[1], 0.2);
        assert_eq!(params.color_cast_curve.saturation[2], 0.5);
        assert_eq!(params.color_cast_curve.saturation[3], 1.0);
        assert_eq!(params.color_cast_curve.saturation[4], 0.0);
        assert_eq!(params.lens_correction.k0, LENS_CORR_K_RANGE.min);
        assert_eq!(params.lens_correction.k1, LENS_CORR_K_RANGE.max);
        assert_eq!(params.lens_correction.k2, LENS_CORR_K_RANGE.default);
        assert_eq!(params.lens_correction.k3, LENS_CORR_K_RANGE.default);
        assert_eq!(params.lens_correction.cx, LENS_CORR_CENTER_RANGE.min);
        assert_eq!(params.lens_correction.cy, LENS_CORR_CENTER_RANGE.max);
    }

    #[test]
    fn clamp_rejects_nan_inf() {
        let mut params = DevelopParams {
            exposure: f64::NAN,
            highlight_recovery: 0,
            white_balance: WhiteBalance { r: f32::INFINITY, g1: 1.0, b: 1.0, g2: 1.0 },
            noise_reduction: 0,
            tone_curve: ToneCurve {
                points: [f32::NAN, f32::INFINITY, 0.5, f32::NEG_INFINITY, 0.75],
                enabled: true,
            },
            color_cast_curve: ColorCastCurve {
                hue_degrees: [f32::NAN, f32::INFINITY, 180.0, f32::NEG_INFINITY, 30.0],
                amount: [f32::NAN, f32::INFINITY, 0.5, f32::NEG_INFINITY, 0.3],
                saturation: [f32::NAN, f32::INFINITY, 0.8, f32::NEG_INFINITY, 0.3],
                enabled: true,
            },
            lens_correction: LensCorrection {
                enabled: true,
                k0: f64::NAN,
                k1: f64::INFINITY,
                k2: -0.5,
                k3: f64::NEG_INFINITY,
                cx: f64::NAN,
                cy: f64::INFINITY,
            },
        };
        params.clamp_in_place();
        assert_eq!(params.exposure, EXPOSURE_RANGE.default);
        assert_eq!(params.white_balance.r, WHITE_BALANCE_RANGE.default);
        // NaN and Inf should become 0.5 (default for curve point)
        assert_eq!(params.tone_curve.points[0], 0.5);
        assert_eq!(params.tone_curve.points[1], 0.5);
        assert_eq!(params.tone_curve.points[2], 0.5);
        assert_eq!(params.tone_curve.points[3], 0.5);
        assert_eq!(params.tone_curve.points[4], 0.75);
        assert_eq!(params.color_cast_curve.hue_degrees[0], 0.0);
        assert_eq!(params.color_cast_curve.hue_degrees[1], 0.0);
        assert_eq!(params.color_cast_curve.hue_degrees[2], 180.0);
        assert_eq!(params.color_cast_curve.hue_degrees[3], 0.0);
        assert_eq!(params.color_cast_curve.hue_degrees[4], 30.0);
        assert_eq!(params.color_cast_curve.amount[0], 0.0);
        assert_eq!(params.color_cast_curve.amount[1], 0.0);
        assert_eq!(params.color_cast_curve.amount[2], 0.5);
        assert_eq!(params.color_cast_curve.amount[3], 0.0);
        assert_eq!(params.color_cast_curve.amount[4], 0.3);
        assert_eq!(params.color_cast_curve.saturation[0], 0.0);
        assert_eq!(params.color_cast_curve.saturation[1], 0.0);
        assert_eq!(params.color_cast_curve.saturation[2], 0.8);
        assert_eq!(params.color_cast_curve.saturation[3], 0.0);
        assert_eq!(params.color_cast_curve.saturation[4], 0.3);
        assert_eq!(params.lens_correction.k0, LENS_CORR_K_RANGE.default);
        assert_eq!(params.lens_correction.k1, LENS_CORR_K_RANGE.default);
        assert_eq!(params.lens_correction.k2, -0.5);
        assert_eq!(params.lens_correction.k3, LENS_CORR_K_RANGE.default);
        assert_eq!(params.lens_correction.cx, LENS_CORR_CENTER_RANGE.default);
        assert_eq!(params.lens_correction.cy, LENS_CORR_CENTER_RANGE.default);
    }

    #[test]
    fn export_defaults_are_expected() {
        let params = ExportParams::default();
        assert_eq!(params.format, ExportFormat::Jpeg);
        assert_eq!(params.jpeg_quality, 85);
        assert_eq!(params.png_compression, 6);
        assert!(!params.overwrite_confirmed);
    }

    #[test]
    fn export_clamp_applies_limits() {
        let mut params = ExportParams {
            output_dir: ".".to_string(),
            file_name: "x".to_string(),
            format: ExportFormat::Png,
            jpeg_quality: 0,
            png_compression: 99,
            overwrite_confirmed: false,
        };

        params.clamp_in_place();
        assert_eq!(params.jpeg_quality, JPEG_QUALITY_RANGE.min);
        assert_eq!(params.png_compression, PNG_COMPRESSION_RANGE.max);
    }
}
