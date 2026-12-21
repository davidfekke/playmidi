use gpui::{
    Bounds, Div, Pixels, Role, Stateful, Styled, Svg, canvas, div, fill, point, prelude::*, px,
    rgb, size, svg,
};
use std::{cell::Cell, rc::Rc, sync::Arc};

pub const MINT: u32 = 0x72f5cc;
pub const INK: u32 = 0x10172b;
pub const WHITE: u32 = 0xf3f6ff;
pub const DIM: u32 = 0x9dabca;
pub const RAIL: u32 = 0x43506c;

pub fn button(label: &'static str) -> Stateful<Div> {
    base_button(label).hover(|s| s.bg(rgb(0x28334c)))
}

pub fn primary_button(label: &'static str) -> Stateful<Div> {
    base_button(label).hover(|s| s.bg(rgb(0x96ffdc)))
}

fn base_button(label: &'static str) -> Stateful<Div> {
    div()
        .id(label)
        .role(Role::Button)
        .aria_label(label)
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .cursor_pointer()
        .rounded(px(9.))
        .active(|s| s.opacity(0.72))
}

pub fn icon(path: &str, size: f32, color: u32) -> Svg {
    let data = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round">{path}</svg>"#
    );
    svg()
        .data(data.as_bytes())
        .size(px(size))
        .text_color(rgb(color))
}

pub const FOLDER: &str = r#"<path d="M2 18V6q0-2 2-2h5l2 3h8q2 0 2 2v1M2 19l3-8h17l-3 9H3z"/>"#;
pub const DROP: &str = r#"<path d="M12 2v12m-5-5 5 5 5-5M3 15v3q0 3 3 3h12q3 0 3-3v-3"/>"#;
pub const EXPAND: &str = r#"<path d="M4 9V4h5m6 0h5v5m0 6v5h-5m-6 0H4v-5"/>"#;
pub const COLLAPSE: &str = r#"<path d="M9 4v5H4m16 0h-5V4M4 15h5v5m6 0v-5h5"/>"#;
pub const PLAY: &str =
    r#"<path fill="black" d="M7 4.5Q7 3 8.4 3.8L21 11.3q1 .7 0 1.4L8.4 20.2Q7 21 7 19.5Z"/>"#;
pub const PAUSE: &str = r#"<path fill="black" d="M5.5 4h4v16h-4zm9 0h4v16h-4z"/>"#;
pub const STOP: &str = r#"<rect x="5" y="5" width="14" height="14" rx="2" fill="black"/>"#;
pub const RESTART: &str =
    r#"<path d="M5 5v14" stroke-width="3"/><path fill="black" d="M19 5 8 12l11 7Z"/>"#;
pub const LOOP: &str =
    r#"<path d="M3 11V9a3 3 0 0 1 3-3h14l-4-4m4 4-4 4M21 13v2a3 3 0 0 1-3 3H4l4 4m-4-4 4-4"/>"#;
pub const SOUND: &str = r#"<path d="M3 9h4l5-4v14l-5-4H3zM16 8.5q3 3.5 0 7M19 5q6 7 0 14"/>"#;
pub const MUTED: &str = r#"<path d="M3 9h4l5-4v14l-5-4H3zM17 10l5 5m0-5-5 5"/>"#;

pub fn holly() -> impl IntoElement {
    let rows = [
        "g            g",
        "gggg      gggg",
        " gGGg    gGGg ",
        " gGGgg  ggGGg ",
        "gggggg  gggggg",
        "   ggRR RRg   ",
        "    RrRRRrR   ",
        "    RRRRRRR   ",
        "     RrRRR    ",
        "      RR      ",
    ];
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            for (y, row) in rows.iter().enumerate() {
                for (x, byte) in row.bytes().enumerate() {
                    let color = match byte {
                        b'g' => 0x19b486,
                        b'G' => MINT,
                        b'R' => 0xff4a64,
                        b'r' => 0xffafb0,
                        _ => continue,
                    };
                    let pos = bounds.origin + point(px(x as f32 * 2.), px(y as f32 * 2.));
                    window.paint_quad(fill(Bounds::new(pos, size(px(2.), px(2.))), rgb(color)));
                }
            }
        },
    )
    .w(px(28.))
    .h(px(20.))
}

pub fn clock(time: f64) -> String {
    let t = time as u64;
    format!("{}:{:02}", t / 60, t % 60)
}

#[derive(Clone, Default)]
pub struct Slider(Rc<Cell<Bounds<Pixels>>>);

impl Slider {
    pub fn ratio(&self, x: Pixels) -> f32 {
        let bounds = self.0.get();
        ((x - bounds.left()) / bounds.size.width.max(px(1.))).clamp(0., 1.)
    }

    pub fn render(&self, fraction: f32, peaks: Option<Arc<[f32]>>) -> impl IntoElement + use<> {
        let bounds = self.0.clone();
        canvas(
            move |area, _, _| bounds.set(area),
            move |area, _, window, _| {
                let w = f32::from(area.size.width);
                let y = area.center().y;
                let rect = |x, width, height: f32| {
                    Bounds::new(
                        point(area.left() + px(x), y - px(height * 0.5)),
                        size(px(width), px(height)),
                    )
                };
                let x = w * fraction;
                if let Some(peaks) = peaks {
                    let n = (w / 5.).floor().max(1.) as usize;
                    let stride = w / n as f32;
                    for i in 0..n {
                        let start = i * peaks.len() / n;
                        let end = ((i + 1) * peaks.len() / n).max(start + 1);
                        let level = peaks[start..end].iter().copied().fold(0., f32::max);
                        let height = 4. + 30. * level;
                        let left = i as f32 * stride;
                        let color = if left < x { MINT } else { 0x536483 };
                        window.paint_quad(
                            fill(rect(left, 3., height), rgb(color)).corner_radii(px(1.5)),
                        );
                    }
                    window
                        .paint_quad(fill(rect(x - 1.5, 3., 39.), rgb(MINT)).corner_radii(px(1.5)));
                } else {
                    window.paint_quad(fill(rect(0., w, 5.), rgb(RAIL)).corner_radii(px(3.)));
                    window.paint_quad(fill(rect(0., x, 5.), rgb(MINT)).corner_radii(px(3.)));
                    window
                        .paint_quad(fill(rect(x - 6., 12., 12.), rgb(WHITE)).corner_radii(px(6.)));
                }
            },
        )
        .size_full()
    }
}

pub const PANEL: &str = r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M10 4v16"/>"#;
