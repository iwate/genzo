use crate::develop::params::{ExportFormat, ExportParams};
use color_eyre::eyre::{Result, eyre};
use image::{DynamicImage, ImageEncoder, codecs::jpeg::JpegEncoder, codecs::png::{CompressionType, FilterType, PngEncoder}};
use std::{
    fs::{self, File},
    io::BufWriter,
    path::{Path, PathBuf},
};

pub fn build_output_path(params: &ExportParams) -> Result<PathBuf> {
    let output_dir = params.output_dir.trim();
    let file_name = params.file_name.trim();

    if output_dir.is_empty() {
        return Err(eyre!("output directory is empty"));
    }
    if file_name.is_empty() {
        return Err(eyre!("output file name is empty"));
    }

    let mut output_path = PathBuf::from(output_dir).join(file_name);
    output_path.set_extension(params.format.extension());
    Ok(output_path)
}

pub fn export_image(path: &Path, image: &DynamicImage, params: &ExportParams) -> Result<()> {
    let mut params = params.clone();
    params.clamp_in_place();

    let parent = path
        .parent()
        .ok_or_else(|| eyre!("invalid output path"))?;
    fs::create_dir_all(parent)?;

    let file = File::create(path)?;
    let mut writer = BufWriter::new(file);

    match params.format {
        ExportFormat::Jpeg => {
            let rgb = image.to_rgb8();
            let (width, height) = rgb.dimensions();
            let encoder = JpegEncoder::new_with_quality(&mut writer, params.jpeg_quality);
            encoder.write_image(rgb.as_raw(), width, height, image::ColorType::Rgb8.into())?;
        }
        ExportFormat::Png => {
            let rgba = image.to_rgba8();
            let (width, height) = rgba.dimensions();
            let compression = compression_type(params.png_compression);
            let encoder = PngEncoder::new_with_quality(&mut writer, compression, FilterType::Adaptive);
            encoder.write_image(rgba.as_raw(), width, height, image::ColorType::Rgba8.into())?;
        }
    }

    Ok(())
}

pub async fn export_image_async(path: PathBuf, image: std::sync::Arc<DynamicImage>, params: ExportParams) -> Result<()> {
    tokio::task::spawn_blocking(move || export_image(&path, &image, &params)).await?
}

fn compression_type(level: u8) -> CompressionType {
    match level {
        0..=2 => CompressionType::Fast,
        3..=7 => CompressionType::Default,
        _ => CompressionType::Best,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    #[test]
    fn output_path_uses_selected_format_extension() {
        let params = ExportParams {
            output_dir: "/tmp".to_string(),
            file_name: "sample.raw".to_string(),
            format: ExportFormat::Png,
            ..ExportParams::default()
        };

        let path = build_output_path(&params).expect("path should be built");
        assert_eq!(path.extension().and_then(|s| s.to_str()), Some("png"));
    }

    #[test]
    fn export_writes_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let output = dir.path().join("out.jpg");
        let img = DynamicImage::ImageRgba8(ImageBuffer::from_fn(8, 8, |_, _| {
            Rgba([255, 0, 0, 255])
        }));
        let params = ExportParams {
            format: ExportFormat::Jpeg,
            jpeg_quality: 85,
            ..ExportParams::default()
        };

        export_image(&output, &img, &params).expect("export should succeed");
        assert!(output.exists());
    }
}
