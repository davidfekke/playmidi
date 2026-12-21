use gpui::{Bounds, Pixels, RenderImage, Window, canvas, fill, point, prelude::*, px, rgb, size};
use image::{Frame, imageops::FilterType};
use std::{sync::Arc, time::Instant};

pub struct Scene {
    landscape: Arc<RenderImage>,
    start: Instant,
}

impl Scene {
    pub fn new() -> Self {
        // Upscale the pixel art once, before GPUI's linear texture sampling.
        let mut pixels = image::load_from_memory(include_bytes!("../assets/noel.png"))
            .expect("embedded landscape")
            .resize_exact(2016, 1008, FilterType::Nearest)
            .into_rgba8();
        for pixel in pixels.pixels_mut() {
            pixel.0.swap(0, 2); // GPUI textures are BGRA.
        }
        Self {
            landscape: Arc::new(RenderImage::new(vec![Frame::new(pixels)])),
            start: Instant::now(),
        }
    }

    pub fn render(&self, lights: [f32; 12], notes: Vec<(f32, u32)>) -> impl IntoElement + use<> {
        let image = self.landscape.clone();
        let time = self.start.elapsed().as_secs_f32();
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                // The center 448 x 180 pixels hold the scene. Extra artwork
                // around it lets the window grow without stretching the sprites.
                let w = f32::from(bounds.size.width);
                let h = f32::from(bounds.size.height);
                let scale = (w / 448.).min(h / 170.).max(w / 672.).max(h / 336.);
                let origin = bounds.center() - point(px(224. * scale), px(90. * scale));
                let mut scene = Painter {
                    origin,
                    scale,
                    window,
                };
                let whole = scene.rect(-112., -78., 672., 336.);
                let _ =
                    scene
                        .window
                        .paint_image(bounds, whole, Default::default(), image, 0, false);
                scene.smoke(time);
                for (age, key) in notes {
                    scene.music_note(age, key);
                }
                scene.illuminate(time, lights);
                scene.snow(time);
            },
        )
        .size_full()
    }
}

struct Painter<'a> {
    origin: gpui::Point<Pixels>,
    scale: f32,
    window: &'a mut Window,
}

impl Painter<'_> {
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(
            self.origin + point(px(self.scale * x), px(self.scale * y)),
            size(px(self.scale * w), px(self.scale * h)),
        )
    }

    fn block(&mut self, x: f32, y: f32, w: f32, h: f32, color: u32, opacity: f32) {
        let rect = self.rect(x.round(), y.round(), w, h);
        self.window
            .paint_quad(fill(rect, rgb(color).alpha(opacity)));
    }

    fn smoke(&mut self, time: f32) {
        for i in 0..15 {
            let age = (time * 0.18 + i as f32 / 15.).fract();
            let x = 142. - age * 20. + 2.8 * (age * 12. - time * 1.6).sin();
            let size = (4. + age * 9.).round();
            self.block(
                x - size * 0.5,
                50. - age * 39. - size,
                size,
                size,
                0xffe9ff,
                0.19 * (1. - age),
            );
        }
    }

    fn music_note(&mut self, age: f32, key: u32) {
        let x = 140. - age * 26. + 5. * (key as f32 + age * 6.).sin();
        let y = 49. - age * 48.;
        let alpha = (age * 8.).min(1.) * (1. - age * age);
        let color = [0xffed94, 0x91ffdc, 0xffc3da, 0xdce9ff][key as usize % 4];
        self.block(x, y - 2., 3., 2., color, alpha);
        self.block(x + 2., y - 7., 1., 5., color, alpha);
        self.block(x + 3., y - 7., 2., 2., color, alpha);
        self.block(x + 5., y - 6., 1., 2., color, alpha);
    }

    fn sparkle(&mut self, x: f32, y: f32, power: f32) {
        let radius = (power * 4.).round();
        if radius < 1. {
            return;
        }
        let length = radius * 2. + 1.;
        self.block(x - radius, y, length, 1., 0xffeda1, power);
        self.block(x, y - radius, 1., length, 0xffffde, power);
    }

    fn illuminate(&mut self, t: f32, notes: [f32; 12]) {
        let peak = notes.into_iter().fold(0.0_f32, f32::max);
        self.sparkle(335., 32., 0.45 + peak * 0.55);
        for (i, (x, y)) in [
            (87., 32.),
            (125., 13.),
            (191., 41.),
            (219., 19.),
            (246., 46.),
            (285., 15.),
            (302., 32.),
            (391., 29.),
            (425., 12.),
            (211., 58.),
            (404., 45.),
            (65., 137.),
        ]
        .into_iter()
        .enumerate()
        {
            self.sparkle(
                x,
                y,
                (t * 1.7 + i as f32 * 13.9).sin().max(0.).powi(6) * 0.55 + notes[i] * 0.45,
            );
        }
        // Follow the five garlands in the artwork. Each pitch class lights
        // several bulbs, while the roof echoes the same chord.
        for (row, (width, y)) in [(11., 50.), (18., 65.), (25., 80.), (32., 98.), (40., 115.)]
            .into_iter()
            .enumerate()
        {
            for i in 0..(4 + 2 * row) {
                let u = i as f32 * 2. / (3 + row * 2) as f32 - 1.;
                let x = 335. + u * width;
                let y = y + 7. * (1. - u * u) + u * if row % 2 == 1 { 3. } else { -3. };
                let power = notes[(i + 5 * row) % 12];
                let twinkle = 0.18 * (1. + (t * 2.8 + x * 3.7).sin());
                self.sparkle(x, y, (power + twinkle).min(1.));
                if power > 0.08 {
                    self.block(x - 2., y - 2., 5., 5., 0xffe79c, 0.42 * power);
                }
            }
        }
        for i in 0..17 {
            let x = 52. + i as f32 * 5.;
            self.sparkle(x, 69. + (x - 92.).abs(), notes[i % 12] * 0.85);
        }
    }

    fn snow(&mut self, time: f32) {
        for i in 0..380_u32 {
            let seed = i.wrapping_mul(2654435761);
            let phase = (seed >> 16) as f32 / 65536.;
            let z = (seed & 255) as f32 / 256.;
            let x = phase * 680. - 116. + (i as f32 + time * (0.5 + z)).sin() * 4.;
            let y =
                (((seed >> 4) & 4095) as f32 / 4096. * 336. + time * (5. + z * 14.)) % 336. - 78.;
            let size = if z > 0.87 { 2. } else { 1. };
            self.block(x, y, size, size, 0xe4fcff, 0.35 + z * 0.55);
        }
    }
}
