use anyhow::Result;
use egui::{ColorImage, TextureHandle};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::thread;

#[derive(Default)]
pub struct IconCache {
    textures: HashMap<PathBuf, TextureHandle>,
    pending: HashMap<PathBuf, Receiver<Option<LoadedImage>>>,
    queue: Vec<PathBuf>,
    max_cache: usize,
    fallback: Option<TextureHandle>,
}

struct LoadedImage {
    pixels: Vec<u8>,
    size: [usize; 2],
}

impl IconCache {
    pub fn new() -> Self {
        Self {
            max_cache: 200,
            ..Default::default()
        }
    }

    pub fn get(
        &mut self,
        ctx: &egui::Context,
        path: Option<&PathBuf>,
    ) -> Option<TextureHandle> {
        let path = match path {
            Some(p) => p.clone(),
            None => return self.ensure_fallback(ctx),
        };

        if let Some(tex) = self.textures.get(&path) {
            return Some(tex.clone());
        }

        if let Some(rx) = self.pending.get(&path) {
            if let Ok(result) = rx.try_recv() {
                if let Some(loaded) = result {
                    let img = ColorImage::from_rgba_unmultiplied(loaded.size, &loaded.pixels);
                    let tex = ctx.load_texture(
                        format!("icon_{:?}", path.file_name().unwrap_or_default()),
                        img,
                        egui::TextureOptions::default(),
                    );
                    self.textures.insert(path.clone(), tex);
                }
                self.pending.remove(&path);
            }
            return self
                .textures
                .get(&path)
                .cloned()
                .or_else(|| self.ensure_fallback(ctx));
        }

        self.queue_load(path);
        self.ensure_fallback(ctx)
    }

    fn queue_load(&mut self, path: PathBuf) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.pending.insert(path.clone(), rx);
        self.queue.push(path.clone());

        thread::spawn(move || {
            let result = load_icon_pixels(&path).ok();
            let _ = tx.send(result);
        });
    }

    fn ensure_fallback(&mut self, ctx: &egui::Context) -> Option<TextureHandle> {
        if self.fallback.is_none() {
            self.fallback = Some(create_fallback_icon(ctx));
        }
        self.fallback.clone()
    }

    pub fn evict_if_needed(&mut self) {
        if self.textures.len() > self.max_cache {
            let extra = self.textures.len() - self.max_cache;
            let keys: Vec<PathBuf> = self.textures.keys().take(extra).cloned().collect();
            for k in keys {
                self.textures.remove(&k);
            }
        }
    }
}

fn create_fallback_icon(ctx: &egui::Context) -> TextureHandle {
    let size = [128usize, 128usize];
    let total = size[0] * size[1];
    let mut pixels = vec![0u8; total * 4];

    let bg = [180u8, 180, 180, 200];
    for i in 0..total {
        let idx = i * 4;
        pixels[idx] = bg[0];
        pixels[idx + 1] = bg[1];
        pixels[idx + 2] = bg[2];
        pixels[idx + 3] = bg[3];
    }

    for y in 32..96 {
        for x in 48..80 {
            let idx = (y * size[0] + x) * 4;
            pixels[idx] = 60;
            pixels[idx + 1] = 60;
            pixels[idx + 2] = 60;
            pixels[idx + 3] = 255;
        }
    }
    for y in 96..112 {
        for x in 32..96 {
            let idx = (y * size[0] + x) * 4;
            pixels[idx] = 80;
            pixels[idx + 1] = 80;
            pixels[idx + 2] = 80;
            pixels[idx + 3] = 255;
        }
    }

    let img = ColorImage::from_rgba_unmultiplied(size, &pixels);
    ctx.load_texture("fallback_icon", img, egui::TextureOptions::default())
}

fn load_icon_pixels(path: &Path) -> Result<LoadedImage> {
    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    match extension.as_str() {
        "icns" => load_icns(path),
        "png" | "jpg" | "jpeg" => load_image_generic(path),
        _ => load_icns(path),
    }
}

fn load_image_generic(path: &Path) -> Result<LoadedImage> {
    let img = image::open(path)?.to_rgba8();
    let (w, h) = img.dimensions();
    Ok(LoadedImage {
        pixels: img.into_raw(),
        size: [w as usize, h as usize],
    })
}

fn load_icns(path: &Path) -> Result<LoadedImage> {
    let mut file = std::fs::File::open(path)?;
    let mut buffer = Vec::new();
    file.read_to_end(&mut buffer)?;

    if buffer.len() < 8 {
        return Err(anyhow::anyhow!("Invalid icns file"));
    }

    if &buffer[0..4] != b"icns" {
        return Err(anyhow::anyhow!("Invalid icns magic"));
    }

    let mut offset = 8;
    let mut best: Option<LoadedImage> = None;
    let mut best_size = 0usize;

    while offset + 8 <= buffer.len() {
        let block_type = &buffer[offset..offset + 4];
        let block_size = u32::from_be_bytes([
            buffer[offset + 4],
            buffer[offset + 5],
            buffer[offset + 6],
            buffer[offset + 7],
        ]) as usize;

        if block_size < 8 {
            break;
        }

        let data_start = offset + 8;
        let data_end = offset + block_size;

        if data_end > buffer.len() {
            break;
        }

        let block_data = &buffer[data_start..data_end];
        let size_hint = icns_icon_size(block_type);

        if let Some(icon_size) = size_hint {
            if icon_size > best_size {
                if let Some(img) = parse_icns_block(block_type, block_data) {
                    best_size = icon_size;
                    best = Some(img);
                }
            }
        }

        offset += block_size;
    }

    best.ok_or_else(|| anyhow::anyhow!("No valid icon in icns"))
}

fn icns_icon_size(block_type: &[u8]) -> Option<usize> {
    let t = std::str::from_utf8(block_type).ok()?;
    Some(match t {
        "icp4" => 16,
        "icp5" => 32,
        "icp6" => 64,
        "ic07" => 128,
        "ic08" => 256,
        "ic09" => 512,
        "ic10" => 1024,
        "ic11" => 32,
        "ic12" => 64,
        "ic13" => 256,
        "ic14" => 512,
        _ => return None,
    })
}

fn parse_icns_block(block_type: &[u8], data: &[u8]) -> Option<LoadedImage> {
    let t = std::str::from_utf8(block_type).ok()?;

    if matches!(
        t,
        "ic07" | "ic08" | "ic09" | "ic10" | "ic11" | "ic12" | "ic13" | "ic14"
    ) {
        if let Ok(img) = image::load_from_memory(data) {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            return Some(LoadedImage {
                pixels: rgba.into_raw(),
                size: [w as usize, h as usize],
            });
        }
    }

    None
}
