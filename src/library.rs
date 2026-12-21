//! Discover songs once at startup and on refresh. Audio is loaded only on selection.
use super::{Player, controls::*, display_title, is_midi};
use gpui::{
    Context, FontWeight, Role, ScrollStrategy, UniformListScrollHandle, Window, div, prelude::*,
    px, rgb, uniform_list,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub const WIDTH: f32 = 280.;
const NOTE: &str = r#"<path d="M9 17V6l11-2v11M9 9l11-2"/><ellipse cx="6" cy="17.5" rx="3" ry="2.5"/><ellipse cx="17" cy="15.5" rx="3" ry="2.5"/>"#;
const REFRESH: &str =
    r#"<path d="M3 11a9 9 0 0 1 16-5l2 3m0-6v6h-6M21 13a9 9 0 0 1-16 5l-2-3m0 6v-6h6"/>"#;

pub struct Entry {
    pub path: PathBuf,
    pub title: String,
    source: String,
}

fn assets_folder() -> PathBuf {
    let Ok(exe) = std::env::current_exe() else {
        return PathBuf::from("assets");
    };
    let dir = exe.parent().unwrap();
    // Accept a user-editable folder beside a .app, then its bundled copy.
    if dir.ends_with("Contents/MacOS") {
        if let Some(parent) = dir.ancestors().nth(3) {
            let adjacent = parent.join("assets");
            if adjacent.is_dir() {
                return adjacent;
            }
        }
        return dir.parent().unwrap().join("Resources/assets");
    }
    let adjacent = dir.join("assets");
    if adjacent.is_dir() {
        return adjacent;
    }
    // Cargo binaries can be launched from outside the project directory.
    for ancestor in dir.ancestors() {
        if ancestor.ends_with("target")
            && let Some(project) = ancestor.parent()
            && project.join("Cargo.toml").is_file()
        {
            return project.join("assets");
        }
    }
    let local = PathBuf::from("assets");
    if local.is_dir() { local } else { adjacent }
}

fn scan(folder: &Path) -> io::Result<Vec<Entry>> {
    let mut songs = Vec::new();
    for entry in fs::read_dir(folder.canonicalize()?)? {
        let path = entry?.path();
        if !is_midi(&path) || !path.is_file() {
            continue;
        }
        let name = display_title(&path);
        let (source, title) = name.split_once(" - ").unwrap_or(("MIDI file", &name));
        songs.push(Entry {
            path,
            title: title.to_owned(),
            source: source.to_owned(),
        });
    }
    songs.sort_by_cached_key(|song| (song.title.to_lowercase(), song.path.clone()));
    Ok(songs)
}

pub struct Library {
    pub open: bool,
    pub songs: Vec<Entry>,
    pub current: PathBuf,
    scroll: UniformListScrollHandle,
}

impl Library {
    pub fn new(window: &Window) -> Self {
        let folder = assets_folder();
        let mut library = Self {
            open: !Self::compact(window),
            songs: scan(&folder).unwrap_or_default(),
            current: folder.join("Deck the Halls.mid"),
            scroll: UniformListScrollHandle::default(),
        };
        library.select(&library.current.clone());
        library
    }

    pub fn compact(window: &Window) -> bool {
        window.viewport_size().width < px(WIDTH + 670.)
    }

    pub fn select(&mut self, path: &Path) {
        self.current = path.canonicalize().unwrap_or_else(|_| path.to_owned());
        if let Some(index) = self.songs.iter().position(|song| song.path == self.current) {
            self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        }
    }
}

impl Player {
    pub(super) fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let count = self.library.songs.len();
        div()
            .occlude()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(px(WIDTH))
            .h_full()
            .overflow_hidden()
            .bg(rgb(0x0c1325))
            .border_r_1()
            .border_color(rgb(0x28334c))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .h(px(56.))
                    .pl(px(20.))
                    .pr(px(12.))
                    .gap(px(9.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(17.))
                    .child("Songs")
                    .child(
                        div()
                            .bg(rgb(0x212c45))
                            .rounded_full()
                            .px(px(8.))
                            .text_size(px(12.))
                            .line_height(px(20.))
                            .text_color(rgb(0xc1cce4))
                            .child(count.to_string()),
                    )
                    .child(div().flex_1())
                    .child(
                        button("Refresh library")
                            .size(px(32.))
                            .child(icon(REFRESH, 17., DIM))
                            .on_click(cx.listener(|this, _, _, cx| {
                                match scan(&assets_folder()) {
                                    Ok(songs) => {
                                        this.library.songs = songs;
                                        this.library.select(&this.library.current.clone());
                                    }
                                    Err(_) => this.alert("Couldn’t read the assets folder."),
                                }
                                cx.notify();
                            })),
                    ),
            )
            .when(count == 0, |el| {
                el.child(
                    div()
                        .px(px(20.))
                        .py(px(12.))
                        .text_color(rgb(DIM))
                        .text_size(px(14.))
                        .child("Add .mid or .midi files to the assets folder, then refresh."),
                )
            })
            .when(count > 0, |el| {
                el.child(
                    uniform_list(
                        "library-songs",
                        count,
                        cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                            range.map(|ix| this.song_row(ix, cx)).collect()
                        }),
                    )
                    .track_scroll(&self.library.scroll)
                    .flex_1()
                    .min_h_0(),
                )
            })
    }

    fn song_row(&self, ix: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let song = &self.library.songs[ix];
        let selected = song.path == self.library.current;
        let color = if selected { MINT } else { WHITE };
        let path = song.path.clone();
        div().w_full().h(px(53.)).px(px(10.)).py(px(1.)).child(
            div()
                .id(("song", ix))
                .role(Role::Button)
                .aria_label(format!("Play {}", display_title(&path)))
                .aria_selected(selected)
                .size_full()
                .flex()
                .items_center()
                .px(px(10.))
                .gap(px(12.))
                .rounded(px(9.))
                .cursor_pointer()
                .when(selected, |el| el.bg(rgb(0x15353e)))
                .hover(move |style| style.bg(rgb(if selected { 0x19454a } else { 0x1b2740 })))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.load(std::slice::from_ref(&path));
                    if Library::compact(window) {
                        this.library.open = false;
                    }
                    cx.notify();
                }))
                .child(
                    if selected && self.song.playing {
                        icon(SOUND, 18., MINT)
                    } else {
                        icon(NOTE, 18., if selected { MINT } else { DIM })
                    }
                    .flex_shrink_0(),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(color))
                                .text_size(px(14.))
                                .line_height(px(20.))
                                .child(song.title.clone()),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_color(rgb(DIM))
                                .text_size(px(12.))
                                .line_height(px(17.))
                                .child(song.source.clone()),
                        ),
                ),
        )
    }
}
