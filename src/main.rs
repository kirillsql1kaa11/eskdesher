#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod caption;
mod docx_processor;
mod fonts;
mod rules;
mod theme;
mod xml_tree;

use eframe::egui::{IconData, ViewportBuilder};
use std::sync::Arc;

const APP_ICON_RGBA: &[u8] = include_bytes!("../assets/icon64.rgba");

fn main() -> eframe::Result<()> {
    let icon = IconData {
        rgba: APP_ICON_RGBA.to_vec(),
        width: 64,
        height: 64,
    };

    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("ЕСКДЕШЕР")
            .with_inner_size([460.0, 496.0])
            .with_min_inner_size([420.0, 468.0])
            .with_resizable(true)
            .with_drag_and_drop(true)
            .with_icon(Arc::new(icon)),
        ..Default::default()
    };

    eframe::run_native(
        "ЕСКДЕШЕР",
        options,
        Box::new(|cc| Ok(Box::new(app::EskdesherApp::new(cc)))),
    )
}
