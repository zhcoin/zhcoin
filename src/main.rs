mod app;
mod apps;
mod icons;

use app::Launchpad;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([800.0, 600.0])
            .with_title("Launchpad")
            .with_transparent(true),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        "Launchpad",
        options,
        Box::new(|cc| Ok(Box::new(Launchpad::new(cc)))),
    )
}
