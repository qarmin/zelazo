use eframe::egui::{self, ScreenshotCallback, ViewportCommand};
use spike_common::Args;
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct Shot {
    requested: bool,
    result: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
}

impl Shot {
    pub fn update(&mut self, ctx: &egui::Context, args: &Args, t: f64) -> bool {
        let Some(path) = &args.screenshot else { return false };
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        if !self.requested && t > 2.0 {
            self.requested = true;
            let slot = self.result.clone();
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(ScreenshotCallback::new(move |img| {
                *slot.lock().expect("lock") = Some(img);
            })));
        }
        let Some(image) = self.result.lock().expect("lock").take() else { return false };
        let [w, h] = image.size;
        let img = image::RgbaImage::from_raw(w as u32, h as u32, image.as_raw().to_vec()).expect("size matches");
        if let Err(e) = img.save(path) {
            eprintln!("cannot save screenshot: {e}");
        }
        true
    }
}
