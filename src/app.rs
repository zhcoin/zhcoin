use crate::apps::{launch_app, AppLibrary};
use crate::icons::IconCache;
use egui::{Color32, ColorImage, Rounding, Stroke, Vec2};
use std::time::{Duration, Instant};

const CELL_WIDTH: f32 = 120.0;
const CELL_HEIGHT: f32 = 130.0;
const CELL_GAP_X: f32 = 30.0;
const CELL_GAP_Y: f32 = 40.0;
const ICON_SIZE: f32 = 96.0;
const PADDING: f32 = 60.0;
const SEARCH_HEIGHT: f32 = 70.0;
const PAGE_INDICATOR_HEIGHT: f32 = 50.0;

pub struct Launchpad {
    library: AppLibrary,
    icons: IconCache,
    search_query: String,
    current_page: usize,
    total_pages: usize,
    grid_cols: usize,
    grid_rows: usize,
    page_transition: f32,
    last_frame: Instant,
    hovered_app: Option<usize>,
    press_animation: Vec<(usize, f32, Instant)>,
    show_intro: f32,
    bg_texture: Option<egui::TextureHandle>,
}

impl Launchpad {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        if let Some(storage) = cc.storage {
            let _: Option<String> = eframe::get_value(storage, eframe::APP_KEY);
        }

        let fonts = egui::FontDefinitions::default();
        cc.egui_ctx.set_fonts(fonts);

        Self {
            library: AppLibrary::new(),
            icons: IconCache::new(),
            search_query: String::new(),
            current_page: 0,
            total_pages: 1,
            grid_cols: 7,
            grid_rows: 5,
            page_transition: 0.0,
            last_frame: Instant::now(),
            hovered_app: None,
            press_animation: Vec::new(),
            show_intro: 0.0,
            bg_texture: None,
        }
    }

    fn visible_apps(&self) -> Vec<usize> {
        if self.search_query.trim().is_empty() {
            (0..self.library.apps.len()).collect()
        } else {
            self.library.search(&self.search_query)
        }
    }

    fn recalc_pages(&mut self, available_width: f32, available_height: f32) {
        let usable_width = available_width - PADDING * 2.0;
        let usable_height = available_height - PADDING - SEARCH_HEIGHT - PAGE_INDICATOR_HEIGHT;

        let cols = ((usable_width + CELL_GAP_X) / (CELL_WIDTH + CELL_GAP_X)).floor() as usize;
        let rows = ((usable_height + CELL_GAP_Y) / (CELL_HEIGHT + CELL_GAP_Y)).floor() as usize;

        self.grid_cols = cols.max(3);
        self.grid_rows = rows.max(2);

        let visible = self.visible_apps();
        let per_page = self.grid_cols * self.grid_rows;
        self.total_pages = ((visible.len() as f32) / (per_page as f32)).ceil() as usize;
        self.total_pages = self.total_pages.max(1);

        if self.current_page >= self.total_pages {
            self.current_page = self.total_pages - 1;
        }
    }

    fn update_animations(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;

        if self.show_intro < 1.0 {
            self.show_intro = (self.show_intro + dt * 3.0).min(1.0);
        }

        self.page_transition = (self.page_transition - dt * 4.0).max(0.0);

        self.press_animation.retain(|(_, _, start)| {
            now.duration_since(*start).as_secs_f32() < 0.3
        });

        self.icons.evict_if_needed();
    }

    fn draw_background(&mut self, ctx: &egui::Context) {
        let panel_rect = ctx.screen_rect();
        let painter = ctx.layer_painter(egui::LayerId::background());

        painter.rect_filled(
            panel_rect,
            Rounding::ZERO,
            egui::Color32::from_rgba_unmultiplied(30, 30, 45, 245),
        );

        if self.bg_texture.is_none() {
            let tex = create_wallpaper_texture(ctx, panel_rect.width() as usize, panel_rect.height() as usize);
            self.bg_texture = Some(tex);
        }

        if let Some(tex) = &self.bg_texture {
            painter.image(
                tex.id(),
                panel_rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 180),
            );
        }
    }

    fn draw_search_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let available = ui.available_width();
            let search_width = (available * 0.4).min(400.0).max(280.0);
            let left_margin = (available - search_width) / 2.0;

            ui.add_space(left_margin);

            let mut frame = egui::Frame::window(ui.style());
            frame.fill = egui::Color32::from_rgba_unmultiplied(60, 60, 80, 160);
            frame.stroke = Stroke::new(1.0, Color32::from_rgba_unmultiplied(120, 120, 140, 100));
            frame.rounding = Rounding::same(10.0);
            frame.inner_margin = egui::Margin::symmetric(16.0, 10.0);

            frame.show(ui, |ui| {
                ui.set_min_width(search_width);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;

                    ui.add(
                        egui::Label::new("🔍").sense(egui::Sense::click()),
                    );

                    let response = ui.add(
                        egui::TextEdit::singleline(&mut self.search_query)
                            .hint_text("搜索应用")
                            .desired_width(search_width - 60.0)
                            .frame(false)
                            .text_color(Color32::WHITE),
                    );

                    if response.changed() {
                        self.current_page = 0;
                    }

                    if !self.search_query.is_empty() {
                        if ui.button("✕").clicked() {
                            self.search_query.clear();
                            self.current_page = 0;
                        }
                    }
                });
            });
        });
    }

    fn draw_app_grid(&mut self, ui: &mut egui::Ui) {
        let visible = self.visible_apps();
        let per_page = self.grid_cols * self.grid_rows;
        let start = self.current_page * per_page;
        let end = (start + per_page).min(visible.len());
        let page_indices = &visible[start..end];

        let available = ui.available_size();
        let total_grid_width = (self.grid_cols as f32) * CELL_WIDTH + ((self.grid_cols - 1) as f32) * CELL_GAP_X;
        let total_grid_height = (self.grid_rows as f32) * CELL_HEIGHT + ((self.grid_rows - 1) as f32) * CELL_GAP_Y;

        let left_margin = (available.x - total_grid_width) / 2.0;
        let top_margin = ((available.y - PAGE_INDICATOR_HEIGHT) - total_grid_height) / 2.0;

        ui.add_space(top_margin.max(0.0));

        let (_id, rect) = ui.allocate_space(Vec2::new(available.x, total_grid_height));

        let painter = ui.painter_at(rect);

        for (idx_on_page, app_idx) in page_indices.iter().enumerate() {
            let col = idx_on_page % self.grid_cols;
            let row = idx_on_page / self.grid_cols;

            let x = left_margin + (col as f32) * (CELL_WIDTH + CELL_GAP_X);
            let y = (row as f32) * (CELL_HEIGHT + CELL_GAP_Y);

            let cell_rect = egui::Rect::from_min_size(
                rect.min + egui::vec2(x, y),
                Vec2::new(CELL_WIDTH, CELL_HEIGHT),
            );

            let app = &self.library.apps[*app_idx];
            let is_hovered = ui.input(|i| i.pointer.hover_pos())
                .map(|p| cell_rect.contains(p))
                .unwrap_or(false);

            let scale = if is_hovered { 1.08 } else { 1.0 };
            let icon_rect_size = ICON_SIZE * scale;
            let icon_pos = cell_rect.min + egui::vec2(
                (CELL_WIDTH - icon_rect_size) / 2.0,
                0.0,
            );
            let icon_rect = egui::Rect::from_min_size(
                icon_pos,
                Vec2::new(icon_rect_size, icon_rect_size),
            );

            let response = ui.interact(cell_rect, egui::Id::new(("app", app_idx)), egui::Sense::click());

            if response.hovered() {
                self.hovered_app = Some(*app_idx);
                painter.rect_filled(
                    cell_rect,
                    Rounding::same(16.0),
                    Color32::from_rgba_unmultiplied(255, 255, 255, 30),
                );
            }

            if response.clicked() {
                let _ = launch_app(&app.path);
                self.press_animation.push((*app_idx, 0.0, Instant::now()));
            }

            if let Some(tex) = self.icons.get(ui.ctx(), app.icon_path.as_ref()) {
                painter.image(
                    tex.id(),
                    icon_rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            }

            let label_rect = egui::Rect::from_min_size(
                cell_rect.min + egui::vec2(0.0, ICON_SIZE + 8.0),
                Vec2::new(CELL_WIDTH, 24.0),
            );

            let label_text = truncate_label(app.label(), CELL_WIDTH - 10.0, ui.style());
            painter.text(
                label_rect.center(),
                egui::Align2::CENTER_CENTER,
                &label_text,
                egui::FontId::proportional(13.0),
                Color32::WHITE,
            );
        }
    }

    fn draw_page_indicator(&mut self, ui: &mut egui::Ui) {
        if self.total_pages <= 1 {
            ui.add_space(PAGE_INDICATOR_HEIGHT);
            return;
        }

        ui.horizontal_centered(|ui| {
            let available = ui.available_width();
            let dot_size = 8.0;
            let gap = 14.0;
            let total_width = (self.total_pages as f32) * dot_size + ((self.total_pages - 1) as f32) * gap;
            let margin = (available - total_width) / 2.0;

            ui.add_space(margin);

            for i in 0..self.total_pages {
                let is_active = i == self.current_page;
                let color = if is_active {
                    Color32::WHITE
                } else {
                    Color32::from_rgba_unmultiplied(200, 200, 220, 180)
                };

                let dot_rect = egui::Rect::from_min_size(
                    ui.cursor().min,
                    Vec2::new(dot_size, dot_size),
                );

                let response = ui.allocate_rect(
                    egui::Rect::from_min_size(
                        dot_rect.min - egui::vec2(4.0, 4.0),
                        Vec2::new(dot_size + 8.0, dot_size + 8.0),
                    ),
                    egui::Sense::click(),
                );

                ui.painter().circle_filled(
                    dot_rect.center(),
                    dot_size / 2.0,
                    color,
                );

                if response.clicked() {
                    self.current_page = i;
                    self.page_transition = 1.0;
                }

                ui.add_space(gap);
            }
        });
    }

    fn handle_keyboard(&mut self, ctx: &egui::Context) {
        ctx.input(|i| {
            if i.key_pressed(egui::Key::ArrowLeft) && self.current_page > 0 {
                self.current_page -= 1;
                self.page_transition = 1.0;
            }
            if i.key_pressed(egui::Key::ArrowRight) && self.current_page < self.total_pages - 1 {
                self.current_page += 1;
                self.page_transition = 1.0;
            }
            if i.key_pressed(egui::Key::Escape) {
                self.search_query.clear();
            }
            if i.key_pressed(egui::Key::F5) {
                self.library.refresh();
            }
        });
    }
}

impl eframe::App for Launchpad {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.update_animations();
        self.handle_keyboard(ctx);

        self.draw_background(ctx);

        let available = ctx.screen_rect().size();
        self.recalc_pages(available.x, available.y);

        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                ui.add_space(30.0);
                self.draw_search_bar(ui);
                ui.add_space(20.0);

                self.draw_app_grid(ui);
                ui.add_space(10.0);
                self.draw_page_indicator(ui);

                ui.vertical_centered(|ui| {
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new(
                            format!("共 {} 个应用 · 第 {} / {} 页 · 按 ← → 翻页 · F5 刷新",
                                self.library.apps.len(),
                                self.current_page + 1,
                                self.total_pages,
                            ),
                        )
                        .color(Color32::from_rgba_unmultiplied(220, 220, 240, 180))
                        .small(),
                    );
                });
            });

        ctx.request_repaint_after(Duration::from_millis(16));
    }
}

fn truncate_label(text: &str, max_width: f32, _style: &egui::Style) -> String {
    let _font_id = egui::FontId::proportional(13.0);
    let char_width = 7.5f32;
    let max_chars = (max_width / char_width) as usize;

    if text.chars().count() <= max_chars {
        return text.to_string();
    }

    let mut result: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    result.push('…');
    result
}

fn create_wallpaper_texture(ctx: &egui::Context, width: usize, height: usize) -> egui::TextureHandle {
    let w = width.max(100);
    let h = height.max(100);
    let total = w * h;
    let mut pixels = vec![0u8; total * 4];

    for y in 0..h {
        for x in 0..w {
            let t = y as f32 / h as f32;
            let gradient_r = (40.0 + 30.0 * (1.0 - t)) as u8;
            let gradient_g = (40.0 + 30.0 * (1.0 - t)) as u8;
            let gradient_b = (70.0 + 60.0 * (1.0 - t)) as u8;

            let wave = (
                ((x as f32 / 80.0).sin() * 20.0)
                + ((y as f32 / 100.0).cos() * 20.0)
            ) as i32;

            let idx = (y * w + x) * 4;
            pixels[idx] = (gradient_r as i32 + wave).clamp(0, 255) as u8;
            pixels[idx + 1] = (gradient_g as i32 + wave).clamp(0, 255) as u8;
            pixels[idx + 2] = (gradient_b as i32 + wave).clamp(0, 255) as u8;
            pixels[idx + 3] = 255;
        }
    }

    let img = ColorImage::from_rgba_unmultiplied([w, h], &pixels);
    ctx.load_texture("launchpad_bg", img, egui::TextureOptions::default())
}
