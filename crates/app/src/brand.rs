use std::sync::{Arc, OnceLock};

use gpui::{Image, ImageFormat};

const MARK_PNG: &[u8] = include_bytes!("../../../assets/brand/strata-mark-256.png");
const ICON_PNG: &[u8] = include_bytes!("../../../assets/brand/strata-icon-256.png");

pub fn mark() -> Arc<Image> {
    static MARK: OnceLock<Arc<Image>> = OnceLock::new();
    MARK.get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Png, MARK_PNG.to_vec()))).clone()
}

pub fn icon() -> Arc<Image> {
    static ICON: OnceLock<Arc<Image>> = OnceLock::new();
    ICON.get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Png, ICON_PNG.to_vec()))).clone()
}
