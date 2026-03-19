use color_eyre::eyre::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(dead_code)]
pub struct ParamRange<T> {
    pub min: T,
    pub max: T,
    pub default: T,
    pub step: T,
    pub large_step: T,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DevelopParams {
    #[serde(default = "default_exposure")]
    pub exposure: f64,
    #[serde(default = "default_highlight_recovery")]
    pub highlight_recovery: i32,
    #[serde(default = "default_temperature")]
    pub temperature: u32,
    #[serde(default = "default_tint")]
    pub tint: i32,
    #[serde(default = "default_noise_reduction")]
    pub noise_reduction: u32,

    #[serde(default)]
    pub contrast: i32,
    #[serde(default)]
    pub shadows: i32,
    #[serde(default)]
    pub saturation: i32,
    #[serde(default)]
    pub vibrance: i32,
    #[serde(default = "default_sharpening")]
    pub sharpening_amount: u32,
}

fn default_exposure() -> f64 {
    0.0
}

fn default_highlight_recovery() -> i32 {
    0
}

fn default_temperature() -> u32 {
    5500
}

fn default_tint() -> i32 {
    0
}

fn default_noise_reduction() -> u32 {
    0
}

fn default_sharpening() -> u32 {
    25
}

impl Default for DevelopParams {
    fn default() -> Self {
        Self {
            exposure: default_exposure(),
            highlight_recovery: default_highlight_recovery(),
            temperature: default_temperature(),
            tint: default_tint(),
            noise_reduction: default_noise_reduction(),
            contrast: 0,
            shadows: 0,
            saturation: 0,
            vibrance: 0,
            sharpening_amount: default_sharpening(),
        }
    }
}

#[allow(dead_code)]
impl DevelopParams {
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

    pub const TEMPERATURE_RANGE: ParamRange<u32> = ParamRange {
        min: 2000,
        max: 9000,
        default: 5500,
        step: 100,
        large_step: 500,
    };

    pub const TINT_RANGE: ParamRange<i32> = ParamRange {
        min: -150,
        max: 150,
        default: 0,
        step: 1,
        large_step: 10,
    };

    pub const NOISE_REDUCTION_RANGE: ParamRange<u32> = ParamRange {
        min: 0,
        max: 1000,
        default: 0,
        step: 10,
        large_step: 100,
    };

    pub fn to_yaml(&self) -> Result<String> {
        Ok(serde_yaml::to_string(self)?)
    }

    pub fn from_yaml(yaml: &str) -> Result<Self> {
        Ok(serde_yaml::from_str(yaml)?)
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
        assert_eq!(params.temperature, 5500);
        assert_eq!(params.tint, 0);
        assert_eq!(params.noise_reduction, 0);
        assert_eq!(params.sharpening_amount, 25);
    }

    #[test]
    fn yaml_round_trip_works() {
        let original = DevelopParams {
            exposure: 0.5,
            highlight_recovery: 2,
            ..DevelopParams::default()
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
        assert_eq!(decoded.temperature, 5500);
        assert_eq!(decoded.sharpening_amount, 25);
    }

    #[test]
    fn yaml_unknown_field_is_ignored() {
        let yaml = "exposure: 0.1\nunknown_field: 42\n";
        let decoded = DevelopParams::from_yaml(yaml).expect("deserialize should work");
        assert_eq!(decoded.exposure, 0.1);
    }
}
