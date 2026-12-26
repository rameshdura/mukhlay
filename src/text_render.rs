use cosmic_text::{
    fontdb, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Wrap,
};
use eframe::egui;
use std::sync::Arc;

pub const MUKTA_BYTES: &[u8] = include_bytes!("../assets/fonts/Mukta-Regular.ttf");

pub struct ShapedTextRenderer {
    font_system: FontSystem,
    swash_cache: SwashCache,
}

impl ShapedTextRenderer {
    pub fn new() -> Self {
        let source = fontdb::Source::Binary(Arc::new(MUKTA_BYTES.to_vec()));
        let font_system = FontSystem::new_with_locale_and_db(
            "ne-NP".to_string(),
            {
                let mut db = fontdb::Database::new();
                db.load_font_source(source);
                db
            },
        );
        let swash_cache = SwashCache::new();
        Self {
            font_system,
            swash_cache,
        }
    }

    pub fn render_to_color_image(
        &mut self,
        text: &str,
        max_width_px: f32,
        font_size_px: f32,
        text_color: egui::Color32,
    ) -> egui::ColorImage {
        let line_height = (font_size_px * 1.4).ceil();
        let metrics = Metrics::new(font_size_px, line_height);
        let mut buffer = Buffer::new(&mut self.font_system, metrics);

        let width = max_width_px.max(64.0);
        buffer.set_size(&mut self.font_system, Some(width), None);
        buffer.set_wrap(&mut self.font_system, Wrap::Word);

        let attrs = Attrs::new().family(Family::Name("Mukta"));
        buffer.set_text(&mut self.font_system, text, attrs, Shaping::Advanced);
        buffer.shape_until_scroll(&mut self.font_system, false);

        let total_lines = buffer.layout_runs().count().max(1);
        let img_w = width.ceil() as usize;
        let img_h = ((total_lines as f32 * line_height) + 8.0).ceil() as usize;
        let mut pixels = vec![egui::Color32::TRANSPARENT; img_w * img_h];

        let ct_color = Color::rgba(text_color.r(), text_color.g(), text_color.b(), text_color.a());
        buffer.draw(
            &mut self.font_system,
            &mut self.swash_cache,
            ct_color,
            |x, y, w, h, color| {
                let a = color.a() as u32;
                if a == 0 || w != 1 || h != 1 {
                    return;
                }
                if x >= 0 && y >= 0 && (x as usize) < img_w && (y as usize) < img_h {
                    let idx = (y as usize) * img_w + (x as usize);
                    let dst = pixels[idx];
                    let inv_a = 255 - a;
                    let r = ((color.r() as u32 * a + dst.r() as u32 * inv_a) / 255) as u8;
                    let g = ((color.g() as u32 * a + dst.g() as u32 * inv_a) / 255) as u8;
                    let b = ((color.b() as u32 * a + dst.b() as u32 * inv_a) / 255) as u8;
                    let out_a = (a + (dst.a() as u32 * inv_a) / 255).min(255) as u8;
                    pixels[idx] = egui::Color32::from_rgba_unmultiplied(r, g, b, out_a);
                }
            },
        );

        egui::ColorImage {
            size: [img_w, img_h],
            pixels,
        }
    }
}
