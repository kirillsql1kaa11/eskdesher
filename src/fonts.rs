use eframe::egui::{Context, FontData, FontDefinitions, FontFamily};
use std::path::PathBuf;
use std::sync::Arc;

pub const FAMILY_MEDIUM: &str = "ui-semibold";
pub const FAMILY_BOLD: &str = "ui-bold";

pub fn install_system_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();

    if let Some(bytes) = load_first_existing(&[
        "segoeui.ttf",
        "arial.ttf",
        "tahoma.ttf",
    ]) {
        fonts.font_data.insert(
            "ui-regular".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            family.insert(0, "ui-regular".to_owned());
        }
    }

    if let Some(bytes) = load_first_existing(&[
        "seguisb.ttf",
        "segoeuib.ttf",
        "arialbd.ttf",
    ]) {
        fonts.font_data.insert(
            FAMILY_MEDIUM.to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        fonts.families.insert(
            FontFamily::Name(FAMILY_MEDIUM.into()),
            vec![FAMILY_MEDIUM.to_owned()],
        );
    }

    if let Some(bytes) = load_first_existing(&[
        "segoeuib.ttf",
        "arialbd.ttf",
        "tahomabd.ttf",
    ]) {
        fonts.font_data.insert(
            FAMILY_BOLD.to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        fonts.families.insert(
            FontFamily::Name(FAMILY_BOLD.into()),
            vec![FAMILY_BOLD.to_owned()],
        );
    }

    ctx.set_fonts(fonts);
}

fn load_first_existing(candidates: &[&str]) -> Option<Vec<u8>> {
    let windir = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
    let fonts_dir = PathBuf::from(windir).join("Fonts");
    for name in candidates {
        let path = fonts_dir.join(name);
        if let Ok(bytes) = std::fs::read(&path) {
            return Some(bytes);
        }
    }
    None
}
