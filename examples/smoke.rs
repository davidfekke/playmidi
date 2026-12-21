//! Run with `cargo run --example smoke` in a desktop session with an audio device.
//! GPUI needs the process main thread, so use a standalone test.
// This module is also the binary crate root, where windows_subsystem applies.
#[allow(dead_code, unused_attributes)]
#[path = "../src/main.rs"]
mod player;
use gpui::{
    App, Bounds, ExternalPaths, MouseButton, TitlebarOptions, Window, WindowBounds, WindowOptions,
    point, prelude::*, px, size,
};
use gpui::{FileDropEvent, InputEvent, MouseDownEvent, MouseMoveEvent, MouseUpEvent};
use player::Player;
use std::path::PathBuf;

fn main() {
    gpui_platform::application().run(|cx| {
        let windows = [0., 280.].map(|offset| {
            (
                offset,
                cx.open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                            None,
                            size(px(896. + offset), px(650.)),
                            cx,
                        ))),
                        show: false,
                        focus: false,
                        titlebar: Some(TitlebarOptions {
                            appears_transparent: cx.platform_info().is_mac(),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    |w, cx| cx.new(|cx| Player::new(w, cx)),
                ),
            )
        });
        cx.spawn(async move |cx| {
            for (offset, window) in windows {
                let win = window.await.unwrap();
                let player = win.entity(cx).unwrap();
                cx.update_window(win.into(), |_, w, cx| {
                    let click_at = |w: &mut Window, cx: &mut App, x: f32, y: f32| {
                        let position = point(px(x), px(y));
                        w.draw(cx).clear(cx);
                        w.dispatch_event(
                            MouseMoveEvent {
                                position,
                                ..Default::default()
                            }
                            .to_platform_input(),
                            cx,
                        );
                        w.dispatch_event(
                            MouseDownEvent {
                                position,
                                button: MouseButton::Left,
                                click_count: 1,
                                ..Default::default()
                            }
                            .to_platform_input(),
                            cx,
                        );
                        w.dispatch_event(
                            MouseUpEvent {
                                position,
                                button: MouseButton::Left,
                                click_count: 1,
                                ..Default::default()
                            }
                            .to_platform_input(),
                            cx,
                        );
                    };
                    let click = |w: &mut Window, cx: &mut App, x: f32, y: f32| {
                        click_at(w, cx, x + offset, y);
                    };
                    println!("Viewport {:?}", w.viewport_size());
                    let wide = offset > 0.;
                    assert_eq!(player.read(cx).library.open, wide);
                    w.draw(cx).clear(cx);
                    w.render_to_image()
                        .unwrap()
                        .save(format!("target/library-{offset}.png"))
                        .unwrap();
                    click(w, cx, 768., 595.);
                    let level = player.read(cx).level;
                    println!("Volume after click: {level}");
                    assert!((level - 0.5).abs() < 0.03);
                    click(w, cx, 692., 595.);
                    assert!(player.read(cx).muted);
                    click(w, cx, 448., 529.);
                    assert!((player.read(cx).song.position() - 32.).abs() < 0.1);
                    click(w, cx, 64., 595.);
                    assert!(player.read(cx).looping);
                    click(w, cx, 862., 384.);
                    assert!(player.read(cx).expanded);
                    click(w, cx, 862., 618.);
                    assert!(!player.read(cx).expanded);
                    println!("Volume, mute, seek, loop and visualizer controls passed");
                    let toggle = if cx.platform_info().is_mac() {
                        143.
                    } else {
                        62.
                    };
                    if wide {
                        click_at(w, cx, toggle, 27.);
                        assert!(!player.read(cx).library.open);
                    }
                    click_at(w, cx, toggle, 27.);
                    assert!(player.read(cx).library.open);
                    let count = player.read(cx).library.songs.len();
                    assert!(count > 0);
                    player.update(cx, |view, _| view.library.songs.clear());
                    click_at(w, cx, 250., 80.);
                    assert_eq!(player.read(cx).library.songs.len(), count);
                    w.draw(cx).clear(cx);
                    w.render_to_image()
                        .unwrap()
                        .save(format!("target/open-{offset}.png"))
                        .unwrap();
                    for ix in 0..count.min(2) {
                        if ix > 0 && !wide {
                            click_at(w, cx, toggle, 27.);
                        }
                        let path = player.read(cx).library.songs[ix].path.clone();
                        click_at(w, cx, 106., 136. + 53. * ix as f32);
                        let view = player.read(cx);
                        assert_eq!(view.library.current, path);
                        assert_eq!(view.library.open, wide);
                        assert!(view.song.playing && view.muted && view.looping);
                        assert_eq!(view.level, level);
                    }
                    w.draw(cx).clear(cx);
                    w.render_to_image()
                        .unwrap()
                        .save(format!("target/selected-{offset}.png"))
                        .unwrap();
                    println!("Library toggle, refresh and track selection passed ({count} songs)");
                    player.update(cx, |view, _| view.song.title.clear());
                    let position = point(px(311.), px(244.));
                    let paths = ExternalPaths(
                        [PathBuf::from("assets/Deck the Halls.mid")]
                            .into_iter()
                            .collect(),
                    );
                    w.draw(cx).clear(cx);
                    w.dispatch_event(
                        FileDropEvent::Entered { position, paths }.to_platform_input(),
                        cx,
                    );
                    w.draw(cx).clear(cx);
                    w.dispatch_event(FileDropEvent::Submit { position }.to_platform_input(), cx);
                    assert_eq!(player.read(cx).song.title, "Deck the Halls");
                    assert!(
                        player
                            .read(cx)
                            .library
                            .current
                            .ends_with("Deck the Halls.mid")
                    );
                    assert!(player.read(cx).song.playing);
                    click(w, cx, 448., 595.);
                    assert!(!player.read(cx).song.playing);
                    click(w, cx, 448., 595.);
                    assert!(player.read(cx).song.playing);
                    player.update(cx, |view, _| {
                        view.song.seek(view.song.duration);
                        view.tick();
                        assert!(view.song.playing);
                        assert!(view.song.position() < 0.1);
                        view.load(&[PathBuf::from("Cargo.toml")]);
                        assert!(view.message.is_some());
                        assert!(view.song.playing);
                    });
                    click(w, cx, 522., 595.);
                    assert!(!player.read(cx).song.playing);
                    assert!(player.read(cx).song.position() < 0.01);
                    println!(
                        "File drop, autoplay, pause, resume, repeat, rejected file and stop passed"
                    );
                })
                .unwrap();
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    })
}
