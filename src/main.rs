#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod audio;
mod controls;
mod library;
mod midi;
mod output;
mod scene;

use audio::Song;
use controls::*;
use gpui::{
    App, Bounds, Context, ExternalPaths, FocusHandle, FontWeight, KeyBinding, KeyDownEvent, Menu,
    MenuItem, MouseButton, PathPromptOptions, Role, TitlebarOptions, Window, WindowBounds,
    WindowOptions, actions, div, point, prelude::*, px, rgb, rgba, size,
};
use library::Library;
use scene::Scene;
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

actions!(
    player,
    [Open, Quit, Close, PlayPause, Stop, Repeat, Visualizer]
);

#[derive(Clone, Copy)]
enum Drag {
    Seek(f32),
    Volume,
}

pub(crate) struct Player {
    focus: FocusHandle,
    pub(crate) song: Song,
    pub(crate) library: Library,
    scene: Scene,
    seek: Slider,
    volume: Slider,
    drag: Option<Drag>,
    pub(crate) level: f32,
    pub(crate) muted: bool,
    pub(crate) looping: bool,
    pub(crate) expanded: bool,
    pub(crate) message: Option<(String, Instant)>,
}

impl Player {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut song = Song::load("Deck the Halls".into(), audio::DEMO).expect("embedded demo");
        song.volume(0.75);
        let mut player = Self {
            focus,
            song,
            library: Library::new(window),
            scene: Scene::new(),
            seek: Slider::default(),
            volume: Slider::default(),
            drag: None,
            level: 0.75,
            muted: false,
            looping: false,
            expanded: false,
            message: None,
        };
        if let Some(path) = std::env::args_os().nth(1) {
            player.load(&[path.into()]);
        }
        cx.spawn(async |this, cx| {
            // Keep transport and looping active even when the window is minimized.
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(33))
                    .await;
                if this
                    .update(cx, |player, cx| {
                        player.tick();
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        player
    }

    pub(crate) fn tick(&mut self) {
        if self
            .message
            .as_ref()
            .is_some_and(|(_, until)| Instant::now() >= *until)
        {
            self.message = None;
        }
        if self.song.device_lost() {
            self.alert("Audio output was disconnected. Press Play to reconnect.");
        }
        if self.song.playing && self.song.position() >= self.song.duration {
            self.song.pause();
            self.song.seek(0.);
            if self.looping {
                self.play_pause();
            }
        }
    }

    fn alert(&mut self, text: impl ToString) {
        self.message = Some((text.to_string(), Instant::now() + Duration::from_secs(5)));
    }

    pub(crate) fn load(&mut self, paths: &[PathBuf]) {
        let Some(path) = paths.iter().find(|p| is_midi(p)) else {
            self.alert("Choose a .mid or .midi file.");
            return;
        };
        let Ok(bytes) = std::fs::read(path) else {
            self.alert("Couldn't open this file. Check its location and permissions.");
            return;
        };
        match Song::load(display_title(path), &bytes) {
            Ok(mut song) => {
                song.volume(self.gain());
                self.song = song;
                self.library.select(path);
                self.drag = None;
                self.message = None;
                self.play_pause();
            }
            Err(e) => self.alert(e),
        }
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        let dialog = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open MIDI".into()),
        });
        cx.spawn(async move |this, cx| {
            let result = dialog.await;
            let _ = this.update(cx, |player, cx| {
                match result {
                    Ok(Ok(Some(paths))) => player.load(&paths),
                    Ok(Ok(None)) => return,
                    _ => player.alert("Couldn’t open the file picker."),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn play_pause(&mut self) {
        if self.song.playing {
            self.song.pause();
        } else if let Err(e) = self.song.play() {
            self.alert(e);
        }
    }

    fn stop(&mut self) {
        self.song.pause();
        self.song.seek(0.);
        self.drag = None;
    }

    fn gain(&self) -> f32 {
        if self.muted { 0. } else { self.level }
    }

    fn set_level(&mut self, value: f32) {
        self.muted = false;
        self.level = value.clamp(0., 1.);
        self.song.volume(self.level);
    }

    fn mute(&mut self) {
        if self.level == 0. {
            self.set_level(0.75);
        } else {
            self.muted = !self.muted;
            self.song.volume(self.gain());
        }
    }

    fn move_drag(&mut self, x: gpui::Pixels, release: bool) {
        match self.drag {
            Some(Drag::Seek(_)) => {
                let progress = self.seek.ratio(x);
                if release {
                    self.song.seek(progress as f64 * self.song.duration);
                } else {
                    self.drag = Some(Drag::Seek(progress));
                }
            }
            Some(Drag::Volume) => self.set_level(self.volume.ratio(x)),
            None => return,
        }
        if release {
            self.drag = None;
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if key.modifiers.platform || key.modifiers.control || key.modifiers.alt {
            return;
        }
        match key.key.as_str() {
            "left" => self.song.seek(self.song.position() - 5.),
            "right" => self.song.seek(self.song.position() + 5.),
            "up" => self.set_level(self.gain() + 0.05),
            "down" => self.set_level(self.gain() - 0.05),
            "m" if !event.is_held => self.mute(),
            "escape" if self.expanded => self.expanded = false,
            "escape" if Library::compact(window) => self.library.open = false,
            _ => return,
        }
        cx.notify();
    }

    fn header(&self, drawer: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .relative()
            .h(px(54.))
            .flex_shrink_0()
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(MouseButton::Left, |event, window, _| {
                if event.click_count == 2 {
                    window.zoom_window();
                } else {
                    window.start_window_move();
                }
            })
            .gap(px(9.))
            .child(holly())
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(17.))
                    .child("Merry MIDI"),
            )
            .when(!self.expanded && drawer, |el| {
                let open = self.library.open;
                let color = if open { MINT } else { WHITE };
                el.child(
                    button("Toggle library")
                        .absolute()
                        .left(px(if cx.platform_info().is_mac() {
                            92.
                        } else {
                            17.
                        }))
                        .h(px(32.))
                        .px(px(11.))
                        .gap(px(8.))
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(color))
                        .when(open, |el| el.bg(rgb(0x19373e)))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.library.open = !this.library.open;
                            cx.notify();
                        }))
                        .child(icon(PANEL, 18., color))
                        .child("Library"),
                )
            })
            .child(
                button("Open MIDI")
                    .absolute()
                    .right(px(17.))
                    .px(px(13.))
                    .h(px(32.))
                    .bg(rgb(0x202c46))
                    .border_1()
                    .border_color(rgb(0x34405b))
                    .gap(px(8.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(13.))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, _, cx| this.open(cx)))
                    .child(icon(FOLDER, 17., WHITE))
                    .child("Open MIDI"),
            )
    }

    fn artwork(&self, time: f64, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .relative()
            .flex_1()
            .w_full()
            .overflow_hidden()
            .child(
                self.scene
                    .render(self.song.lights(time), self.song.rising_notes(time)),
            )
            .child(
                button(if self.expanded {
                    "Show controls"
                } else {
                    "Expand visualizer"
                })
                .absolute()
                .bottom(px(14.))
                .right(px(16.))
                .size(px(34.))
                .bg(rgba(0x09132dc0))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.expanded = !this.expanded;
                    cx.notify();
                }))
                .child(icon(
                    if self.expanded { COLLAPSE } else { EXPAND },
                    19.,
                    WHITE,
                )),
            )
            .when_some(self.message.as_ref(), |el, (text, _)| {
                el.child(
                    div()
                        .absolute()
                        .bottom(px(15.))
                        .left(px(18.))
                        .px_4()
                        .py_2()
                        .bg(rgba(0x241429f5))
                        .rounded_lg()
                        .text_color(rgb(0xffc3c3))
                        .text_size(px(14.))
                        .child(text.clone()),
                )
            })
    }

    fn track_info(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let title = self.song.title.clone();
        let tracks = self.song.tracks;
        let label = if tracks == 1 { "track" } else { "tracks" };
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(24.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(25.))
                            .line_height(px(30.))
                            .font_weight(FontWeight::BOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(9.))
                            .text_size(px(13.))
                            .text_color(rgb(DIM))
                            .child(
                                div()
                                    .rounded(px(4.))
                                    .bg(rgb(0x19373e))
                                    .text_color(rgb(MINT))
                                    .text_size(px(11.))
                                    .line_height(px(18.))
                                    .font_weight(FontWeight::BOLD)
                                    .px(px(6.))
                                    .child("MIDI"),
                            )
                            .child(format!("{tracks} {label}"))
                            .child("·")
                            .child(format!("{} BPM", self.song.bpm)),
                    ),
            )
            .child(
                button("Choose a MIDI file")
                    .border_1()
                    .border_dashed()
                    .border_color(rgb(0x435270))
                    .h(px(42.))
                    .px(px(17.))
                    .gap(px(9.))
                    .text_size(px(14.))
                    .text_color(rgb(0xbcc9e0))
                    .on_click(cx.listener(|this, _, _, cx| this.open(cx)))
                    .child(icon(DROP, 18., DIM))
                    .child("Drop a MIDI file here"),
            )
    }

    fn timeline(&self, position: f64, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let progress = (position / self.song.duration).clamp(0., 1.) as f32;
        div()
            .flex()
            .items_center()
            .gap(px(18.))
            .h(px(42.))
            .text_size(px(13.))
            .text_color(rgb(0xc1cde4))
            .child(clock(position))
            .child(
                div()
                    .id("seek")
                    .flex_1()
                    .h_full()
                    .cursor_pointer()
                    .role(Role::Slider)
                    .aria_label("Playback position")
                    .aria_numeric_value(position)
                    .aria_min_numeric_value(0.)
                    .aria_max_numeric_value(self.song.duration)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                            this.drag = Some(Drag::Seek(this.seek.ratio(event.position.x)));
                            cx.notify();
                        }),
                    )
                    .child(self.seek.render(progress, Some(self.song.peaks.clone()))),
            )
            .child(clock(self.song.duration.ceil()))
    }

    fn transport(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let playing = self.song.playing;
        let color = if self.looping { MINT } else { 0xbdc9e2 };
        let gain = self.gain();
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div().flex_1().flex().items_center().child(
                    button("Loop")
                        .gap(px(8.))
                        .h(px(36.))
                        .px(px(10.))
                        .ml(px(-10.))
                        .text_size(px(14.))
                        .text_color(rgb(color))
                        .font_weight(FontWeight::MEDIUM)
                        .when(self.looping, |b| b.bg(rgb(0x18353e)))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.looping = !this.looping;
                            cx.notify();
                        }))
                        .child(icon(LOOP, 19., color))
                        .child("Loop"),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(22.))
                    .child(
                        button("Restart")
                            .size(px(42.))
                            .rounded_full()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.song.seek(0.);
                                cx.notify();
                            }))
                            .child(icon(RESTART, 24., WHITE)),
                    )
                    .child(
                        primary_button(if playing { "Pause" } else { "Play" })
                            .size(px(62.))
                            .rounded_full()
                            .bg(rgb(MINT))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.play_pause();
                                cx.notify();
                            }))
                            .child(icon(if playing { PAUSE } else { PLAY }, 27., INK)),
                    )
                    .child(
                        button("Stop")
                            .size(px(42.))
                            .rounded_full()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.stop();
                                cx.notify();
                            }))
                            .child(icon(STOP, 22., WHITE)),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(9.))
                    .child(
                        button(if gain == 0. { "Unmute" } else { "Mute" })
                            .size(px(32.))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.mute();
                                cx.notify();
                            }))
                            .child(icon(if gain == 0. { MUTED } else { SOUND }, 21., WHITE)),
                    )
                    .child(
                        div()
                            .id("volume")
                            .w(px(100.))
                            .h(px(30.))
                            .cursor_pointer()
                            .role(Role::Slider)
                            .aria_label("Volume")
                            .aria_numeric_value((gain * 100.) as f64)
                            .aria_min_numeric_value(0.)
                            .aria_max_numeric_value(100.)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                                    this.drag = Some(Drag::Volume);
                                    this.move_drag(event.position.x, false);
                                    cx.notify();
                                }),
                            )
                            .child(self.volume.render(gain, None)),
                    )
                    .child(
                        div()
                            .w(px(38.))
                            .text_right()
                            .text_color(rgb(DIM))
                            .text_size(px(13.))
                            .child(format!("{}%", (gain * 100.).round())),
                    ),
            )
    }

    fn playback_panel(&self, time: f64, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(self.artwork(time, cx))
            .when(!self.expanded, |el| {
                el.child(
                    div()
                        .h(px(236.))
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .justify_between()
                        .px(px(32.))
                        .pt(px(22.))
                        .pb(px(24.))
                        .child(self.track_info(cx))
                        .child(self.timeline(time, cx))
                        .child(self.transport(cx)),
                )
            })
    }
}

impl Render for Player {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let drawer = Library::compact(window);
        let show_library = !self.expanded && (!drawer || self.library.open);
        let time = match self.drag {
            Some(Drag::Seek(fraction)) => fraction as f64 * self.song.duration,
            _ => self.song.position().min(self.song.duration),
        };
        div()
            .id("player")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Open, _, cx| this.open(cx)))
            .on_action(cx.listener(|this, _: &PlayPause, _, _| this.play_pause()))
            .on_action(cx.listener(|this, _: &Stop, _, _| this.stop()))
            .on_action(cx.listener(|this, _: &Repeat, _, _| this.looping = !this.looping))
            .on_action(cx.listener(|this, _: &Visualizer, _, _| this.expanded = !this.expanded))
            .on_action(|_: &Close, win, _| win.remove_window())
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                if this.drag.is_some() {
                    this.move_drag(
                        event.position.x,
                        event.pressed_button != Some(MouseButton::Left),
                    );
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseUpEvent, _, _| {
                    this.move_drag(event.position.x, true)
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseUpEvent, _, _| {
                    this.move_drag(event.position.x, true)
                }),
            )
            .on_drop(cx.listener(|this, files: &ExternalPaths, _, cx| {
                this.load(files.paths());
                cx.notify();
            }))
            .size_full()
            .bg(rgb(INK))
            .text_color(rgb(WHITE))
            .flex()
            .flex_col()
            .relative()
            .child(self.header(drawer, cx))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .when(show_library && !drawer, |el| el.child(self.sidebar(cx)))
                    .child(self.playback_panel(time, cx))
                    .when(show_library && drawer, |el| {
                        el.child(
                            div()
                                .absolute()
                                .inset_0()
                                .occlude()
                                .bg(rgba(0x030b1b99))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.library.open = false;
                                        cx.notify();
                                    }),
                                ),
                        )
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .top_0()
                                .h_full()
                                .child(self.sidebar(cx)),
                        )
                    }),
            )
            .when(cx.has_active_drag(), |el| {
                el.child(
                    div()
                        .absolute()
                        .inset(px(8.))
                        .border_2()
                        .border_dashed()
                        .border_color(rgb(MINT))
                        .rounded_xl()
                        .bg(rgba(0x0b142bda))
                        .flex()
                        .flex_col()
                        .gap_3()
                        .items_center()
                        .justify_center()
                        .text_size(px(22.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(icon(DROP, 38., MINT))
                        .child("Drop a MIDI file to play"),
                )
            })
    }
}

fn display_title(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let title = stem
        .replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if title.is_empty() {
        stem.into_owned()
    } else {
        title
    }
}

fn is_midi(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mid") || ext.eq_ignore_ascii_case("midi"))
}

fn main() {
    let app = gpui_platform::application();
    // The OS can deliver a file before the first window is ready.
    let (sender, receiver) = async_channel::unbounded::<Vec<PathBuf>>();
    app.on_open_urls(move |urls| {
        let paths = urls
            .into_iter()
            .filter_map(|s| url::Url::parse(&s).ok()?.to_file_path().ok())
            .collect();
        let _ = sender.try_send(paths);
    });
    app.run(move |cx: &mut App| {
        let mac = cx.platform_info().is_mac();
        cx.bind_keys([
            KeyBinding::new(if mac { "cmd-o" } else { "ctrl-o" }, Open, None),
            KeyBinding::new(if mac { "cmd-q" } else { "ctrl-q" }, Quit, None),
            KeyBinding::new(if mac { "cmd-w" } else { "ctrl-w" }, Close, None),
            KeyBinding::new("space", PlayPause, None),
            KeyBinding::new("s", Stop, None),
            KeyBinding::new("l", Repeat, None),
            KeyBinding::new("v", Visualizer, None),
        ]);
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.set_menus([
            Menu::new("Merry MIDI").items([MenuItem::action("Quit Merry MIDI", Quit)]),
            Menu::new("File").items([
                MenuItem::action("Open MIDI…", Open),
                MenuItem::action("Close", Close),
            ]),
            Menu::new("Playback").items([
                MenuItem::action("Play / Pause", PlayPause),
                MenuItem::action("Stop", Stop),
                MenuItem::action("Loop", Repeat),
                MenuItem::action("Toggle Visualizer", Visualizer),
            ]),
        ]);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let bounds = Bounds::centered(None, size(px(896. + library::WIDTH), px(650.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(670.), px(515.))),
                app_owns_titlebar_drag: mac,
                titlebar: Some(TitlebarOptions {
                    title: Some("Merry MIDI".into()),
                    appears_transparent: mac,
                    traffic_light_position: mac.then(|| point(px(20.), px(20.))),
                }),
                ..Default::default()
            },
            move |window, cx| {
                cx.new(|cx: &mut Context<Player>| {
                    cx.spawn(async move |view, cx| {
                        while let Ok(paths) = receiver.recv().await {
                            if view
                                .update(cx, |this, cx| {
                                    this.load(&paths);
                                    cx.notify();
                                })
                                .is_err()
                            {
                                break;
                            }
                        }
                    })
                    .detach();
                    Player::new(window, cx)
                })
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_both_midi_extensions_and_keeps_dots_in_titles() {
        assert!(is_midi(Path::new("Snow.MID")));
        assert!(is_midi(Path::new("Snow.mIdI")));
        assert!(!is_midi(Path::new("Snow.mid.zip")));
        assert_eq!(
            display_title(Path::new("Music/Deck__the_Halls_v1.2.mid")),
            "Deck the Halls v1.2"
        );
    }
}
