#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod discord;
mod patcher;
mod pe;

fn make_icon() -> Option<eframe::egui::IconData> {
    let raw_svg = include_str!("../logo.svg");
    let tree = resvg::usvg::Tree::from_str(raw_svg, &resvg::usvg::Options::default()).ok()?;
    let size = tree.size();
    let target = 64u32;
    let scale = target as f32 / size.width().max(size.height());
    let w = (size.width() * scale) as u32;
    let h = (size.height() * scale) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Some(eframe::egui::IconData {
        rgba: pixmap.data().to_vec(),
        width: w,
        height: h,
    })
}

fn main() -> eframe::Result {
    let icon = make_icon();

    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_inner_size([480.0, 480.0])
        .with_resizable(false)
        .with_decorations(false)
        .with_transparent(true)
        .with_title("Phoenix Patcher");

    if let Some(icon_data) = icon {
        viewport = viewport.with_icon(std::sync::Arc::new(icon_data));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Phoenix Patcher",
        options,
        Box::new(|cc| Ok(Box::new(app::PhoenixPatcherApp::new(cc)))),
    )
}
