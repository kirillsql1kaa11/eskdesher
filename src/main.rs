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
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 4 && args[1] == "--convert" {
        if let Err(err) = run_cli_convert(&args[2], &args[3]) {
            eprintln!("{err}");
            std::process::exit(1);
        }
        return Ok(());
    }

    let icon = IconData {
        rgba: APP_ICON_RGBA.to_vec(),
        width: 64,
        height: 64,
    };

    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("ЕСКДЕШЕР")
            .with_inner_size([452.0, 512.0])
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

fn run_cli_convert(input_path: &str, output_path: &str) -> Result<(), String> {
    let bytes = std::fs::read(input_path)
        .map_err(|err| format!("Не удалось прочитать {input_path}: {err}"))?;
    let result = docx_processor::convert_docx_bytes(&bytes, &rules::EskdRules::default())?;
    std::fs::write(output_path, &result.output_bytes)
        .map_err(|err| format!("Не удалось записать {output_path}: {err}"))?;
    Ok(())
}
