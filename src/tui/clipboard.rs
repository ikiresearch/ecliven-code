use arboard::{Clipboard, ImageData};
use base64::Engine as _;

use crate::ai::{ImageInput, MAX_IMAGE_BYTES};

pub(super) enum Paste {
    Image(ImageInput),
    Text(String),
}

pub(super) async fn read(allow_text: bool) -> Result<Paste, String> {
    let task = tokio::task::spawn_blocking(move || {
        let mut clipboard = Clipboard::new().map_err(|e| format!("Clipboard unavailable: {e}"))?;
        match clipboard.get_image() {
            Ok(image) => encode_png(image).map(Paste::Image),
            Err(_) if allow_text => clipboard
                .get_text()
                .map(Paste::Text)
                .map_err(|_| "Copy an image or text first.".to_string()),
            Err(arboard::Error::ContentNotAvailable) => Err("Copy an image first.".to_string()),
            Err(e) => Err(format!("Cannot read clipboard image: {e}")),
        }
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), task)
        .await
        .map_err(|_| "Clipboard timed out. Try /image <path> instead.".to_string())?
        .map_err(|e| format!("Clipboard failed: {e}"))?
}

fn encode_png(image: ImageData<'_>) -> Result<ImageInput, String> {
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, image.width as u32, image.height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .and_then(|mut writer| {
                writer.write_image_data(&image.bytes)?;
                writer.finish()
            })
            .map_err(|e| format!("Cannot encode clipboard image: {e}"))?;
    }
    if png.len() as u64 > MAX_IMAGE_BYTES {
        return Err("Clipboard image exceeds 5 MB. Crop or resize it first.".into());
    }
    Ok(ImageInput {
        name: "clipboard.png".into(),
        media_type: "image/png".into(),
        data: base64::engine::general_purpose::STANDARD.encode(png),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_png_preserves_rgba_pixels() {
        let pixels = [0, 100, 250, 128, 255, 0, 0, 255];
        let image = encode_png(ImageData {
            width: 2,
            height: 1,
            bytes: pixels.as_slice().into(),
        })
        .unwrap();
        assert_eq!(image.media_type, "image/png");
        let png = base64::engine::general_purpose::STANDARD
            .decode(image.data)
            .unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(png))
            .read_info()
            .unwrap();
        let mut output = [0; 8];
        reader.next_frame(&mut output).unwrap();
        assert_eq!(output, pixels);
    }
}
