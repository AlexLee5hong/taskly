use super::*;
use eframe::egui::{
    text::{CCursor, CCursorRange, LayoutJob},
    Id as WidgetId,
};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

// egui-winit consumes Ctrl+V even when there is no text to paste.
static PASTE: AtomicBool = AtomicBool::new(false);
/// 当前帧号 + 图片纹理缓存（按 key 记录最后一次被用到的帧）。
const FRAME: &str = "note-image-frame";
const IMAGES: &str = "note-image-textures";
type Images = std::collections::HashMap<u128, (TextureHandle, u64)>;
#[cfg(windows)]
pub(super) fn watch_paste(raw: *const std::ffi::c_void) -> bool {
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL},
        WindowsAndMessaging::{MSG, WM_KEYDOWN},
    };
    // SAFETY: winit passes a live MSG for the duration of the callback.
    unsafe {
        let msg = &*raw.cast::<MSG>();
        if msg.message == WM_KEYDOWN
            && msg.wParam == b'V' as usize
            && msg.lParam & (1 << 30) == 0
            && GetKeyState(VK_CONTROL as i32) < 0
        {
            PASTE.store(true, Ordering::Relaxed);
        }
    }
    false
}

pub(super) fn begin_frame(ctx: &Context) {
    let paste = PASTE.swap(false, Ordering::Relaxed)
        && ctx.input(|i| i.focused && !i.events.iter().any(|e| matches!(e, Event::Paste(_))));
    let target = ctx.memory(|m| m.focused());
    ctx.data_mut(|d| d.insert_temp(WidgetId::new("picture-paste"), target.filter(|_| paste)));
    // 图片纹理只服务「当前正在看的任务」：每帧给用到的留标记，连续一帧没用上就释放，
    // 否则每贴一张截图都会永久占住一份全尺寸 RGBA。
    let frame = ctx.data(|d| d.get_temp::<u64>(eframe::egui::Id::new(FRAME)).unwrap_or(0)) + 1;
    ctx.data_mut(|d| {
        d.insert_temp(eframe::egui::Id::new(FRAME), frame);
        d.get_temp_mut_or_default::<Images>(eframe::egui::Id::new(IMAGES))
            .retain(|_, (_, seen)| *seen + 1 >= frame);
    });
}

fn links(s: &str) -> Vec<std::ops::Range<usize>> {
    linkify::LinkFinder::new()
        .links(s)
        .filter(|l| l.as_str().starts_with("https://") || l.as_str().starts_with("http://"))
        .map(|l| l.start()..l.end())
        .collect()
}

fn layout(ui: &Ui, s: &str, width: f32) -> std::sync::Arc<Galley> {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    let base = TextFormat {
        font_id: TextStyle::Body.resolve(ui.style()),
        color: ui.visuals().text_color(),
        ..Default::default()
    };
    let mut start = 0;
    for range in links(s) {
        job.append(&s[start..range.start], 0., base.clone());
        start = range.end;
        job.append(
            &s[range],
            0.,
            TextFormat {
                color: accent(ui),
                underline: Stroke::new(1_f32, accent(ui)),
                ..base.clone()
            },
        );
    }
    job.append(&s[start..], 0., base);
    ui.fonts(|f| f.layout_job(job))
}

fn save_png(dir: &Path, img: arboard::ImageData<'_>) -> model::Result<u128> {
    if img.width == 0 || img.height == 0 || img.width.saturating_mul(img.height) > 25_000_000 {
        return Err("图片尺寸不支持（上限 2500 万像素）".into());
    }
    std::fs::create_dir_all(dir)?;
    let key = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let mut file = std::fs::File::create_new(dir.join(format!("{key}.png")))?;
    use image::ImageEncoder;
    image::codecs::png::PngEncoder::new(&mut file).write_image(
        &img.bytes,
        img.width as u32,
        img.height as u32,
        image::ExtendedColorType::Rgba8,
    )?;
    file.sync_all()?;
    Ok(key)
}

fn picture(ui: &mut Ui, dir: &Path, key: u128) -> bool {
    let frame = ui
        .ctx()
        .data(|d| d.get_temp::<u64>(eframe::egui::Id::new(FRAME)).unwrap_or(0));
    let texture = ui
        .ctx()
        .data_mut(|d| {
            let images = d.get_temp_mut_or_default::<Images>(eframe::egui::Id::new(IMAGES));
            let (handle, seen) = images.get_mut(&key)?;
            *seen = frame;
            Some(handle.clone())
        })
        .or_else(|| {
            let img = image::open(dir.join(format!("{key}.png")))
                .ok()?
                .into_rgba8();
            let pixels = ColorImage::from_rgba_unmultiplied(
                [img.width() as usize, img.height() as usize],
                &img,
            );
            let handle = ui
                .ctx()
                .load_texture(key.to_string(), pixels, TextureOptions::LINEAR);
            ui.ctx().data_mut(|d| {
                d.get_temp_mut_or_default::<Images>(eframe::egui::Id::new(IMAGES))
                    .insert(key, (handle.clone(), frame));
            });
            Some(handle)
        });
    let Some(texture) = texture else {
        return ui
            .horizontal(|ui| {
                ui.colored_label(ui.visuals().error_fg_color, "图片无法加载");
                ui.small_button("移除").clicked()
            })
            .inner;
    };
    let size = texture.size_vec2();
    let size = size * (ui.available_width() / size.x).min(1.);
    let r = ui.add(
        Image::new((texture.id(), size))
            .corner_radius(5.)
            .sense(Sense::click()),
    );
    let mut removed = false;
    r.on_hover_text("右键移除图片").context_menu(|ui| {
        if ui.button("移除图片").clicked() {
            ui.close_menu();
            removed = true;
        }
    });
    removed
}

fn paragraph(t: &mut Task, i: usize) -> &mut String {
    if i == 0 {
        &mut t.notes
    } else {
        &mut t.pictures[i - 1].1
    }
}
fn insert(t: &mut Task, i: usize, key: u128, selection: std::ops::Range<usize>) {
    let text = paragraph(t, i);
    let tail = text.chars().skip(selection.end).collect();
    text.truncate(
        text.char_indices()
            .nth(selection.start)
            .map_or(text.len(), |(b, _)| b),
    );
    t.pictures.insert(i, (key, tail));
}
fn remove(t: &mut Task, i: usize) {
    let (_, tail) = t.pictures.remove(i);
    let before = paragraph(t, i);
    if !before.is_empty() && !tail.is_empty() {
        before.push('\n');
    }
    before.push_str(&tail);
}

pub(super) fn editor(ui: &mut Ui, t: &mut Task, db: &Store) {
    let dir = db.path.with_file_name("pictures");
    let root = ui.make_persistent_id(("rich-notes", t.id));
    let mut error = ui
        .data_mut(|d| d.get_temp::<String>(root))
        .unwrap_or_default();
    let count = t.pictures.len();
    for i in 0..=count {
        let key = if i == 0 { 0 } else { t.pictures[i - 1].0 };
        if i > 0 && picture(ui, &dir, key) {
            remove(t, i - 1);
            break;
        }
        let id = root.with(key);
        let text = paragraph(t, i);
        let out = TextEdit::multiline(text)
            .id(id)
            .frame(false)
            .desired_width(f32::INFINITY)
            .desired_rows(if count == 0 { 5 } else { 1 })
            .hint_text(if count == 0 {
                "添加描述，可粘贴链接或截图"
            } else {
                ""
            })
            .layouter(&mut layout)
            .show(ui);
        if let Some(pos) = out.response.hover_pos() {
            let cursor = out
                .galley
                .cursor_from_pos(pos - out.galley_pos)
                .ccursor
                .index;
            let byte = text
                .char_indices()
                .nth(cursor)
                .map_or(text.len(), |(b, _)| b);
            if let Some(url) = links(text).into_iter().find(|r| r.contains(&byte)) {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                if out.response.clicked() {
                    ui.ctx().open_url(OpenUrl::new_tab(&text[url]));
                }
            }
        }
        let shortcut = ui
            .data_mut(|d| d.get_temp::<Option<WidgetId>>(WidgetId::new("picture-paste")))
            .flatten()
            == Some(id);
        if shortcut {
            let end = text.chars().count();
            let range = out
                .cursor_range
                .map_or(end..end, |c| c.as_sorted_char_range());
            let result = arboard::Clipboard::new()
                .and_then(|mut cb| cb.get_image())
                .map_err(|_| "剪贴板中没有可读取的图片".to_string())
                .and_then(|img| save_png(&dir, img).map_err(|e| e.to_string()));
            match result {
                Ok(new_key) => {
                    error.clear();
                    insert(t, i, new_key, range);
                    let next = root.with(new_key);
                    let mut state = eframe::egui::text_edit::TextEditState::default();
                    state
                        .cursor
                        .set_char_range(Some(CCursorRange::one(CCursor::new(0))));
                    state.store(ui.ctx(), next);
                    ui.memory_mut(|m| m.request_focus(next));
                    ui.ctx().request_repaint();
                    break;
                }
                Err(e) => error = e,
            }
        }
    }
    if !error.is_empty()
        && ui
            .button(RichText::new(&error).color(ui.visuals().error_fg_color))
            .clicked()
    {
        error.clear();
    }
    ui.data_mut(|d| d.insert_temp(root, error));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mixed_links() {
        let s = "查看 https://example.com/a?x=1&y=2 和 http://example.org/page";
        assert_eq!(
            links(s).into_iter().map(|r| &s[r]).collect::<Vec<_>>(),
            ["https://example.com/a?x=1&y=2", "http://example.org/page"]
        );
    }
    #[test]
    fn picture_roundtrip() {
        let mut t = Task {
            notes: "前文选中后文".into(),
            ..Default::default()
        };
        let old = serde_json::to_string(&t).unwrap();
        assert!(!old.contains("pictures"));
        t = serde_json::from_str(&old).unwrap();
        let dir = std::env::temp_dir().join(format!("taskly-img-{}", std::process::id()));
        let key = save_png(
            &dir,
            arboard::ImageData {
                width: 1,
                height: 1,
                bytes: vec![1, 2, 3, 255].into(),
            },
        )
        .unwrap();
        let file = dir.join(format!("{key}.png"));
        assert_eq!(
            image::open(&file).unwrap().into_rgba8().as_raw(),
            &[1, 2, 3, 255]
        );
        insert(&mut t, 0, key, 2..4);
        t = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
        assert_eq!(t.notes, "前文");
        assert_eq!(t.pictures, [(key, "后文".to_string())]);
        remove(&mut t, 0);
        assert_eq!(t.notes, "前文\n后文");
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
