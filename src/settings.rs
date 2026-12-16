use super::*;
use ::image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use std::{io::Cursor, path::Path, sync::Arc};

const COLORS: [Color32; 6] = [
    Color32::from_rgb(65, 91, 137),
    Color32::from_rgb(98, 78, 158),
    Color32::from_rgb(162, 72, 107),
    Color32::from_rgb(167, 91, 48),
    Color32::from_rgb(42, 119, 111),
    Color32::from_rgb(72, 101, 81),
];
const SIZE: u32 = 112;

// 限制解码开销，居中裁切并只保存小图；不依赖原图路径或保留 EXIF。
fn thumbnail(bytes: &[u8]) -> model::Result<Arc<[u8]>> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    if !matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::Jpeg)) {
        return Err("请选择 PNG 或 JPEG 图片".into());
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 << 20);
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;
    if decoder.total_bytes() > 96 << 20 {
        return Err("分辨率过高，请换一张较小的图片".into());
    }
    let orientation = decoder.orientation()?;
    let mut photo = DynamicImage::from_decoder(decoder)?;
    photo.apply_orientation(orientation);
    let (w, h) = (photo.width(), photo.height());
    let side = w.min(h);
    let square = photo.crop_imm((w - side) / 2, (h - side) / 2, side, side);
    let small = square.thumbnail_exact(SIZE, SIZE).into_rgba8();
    let mut png = Cursor::new(Vec::new());
    small.write_to(&mut png, ImageFormat::Png)?;
    Ok(png.into_inner().into())
}

fn texture(ctx: &Context, png: &[u8]) -> Option<TextureHandle> {
    let reader = ImageReader::with_format(Cursor::new(png), ImageFormat::Png);
    if reader.into_dimensions().ok()? != (SIZE, SIZE) {
        return None;
    }
    let img = ::image::load_from_memory_with_format(png, ImageFormat::Png)
        .ok()?
        .into_rgba8();
    let color = ColorImage::from_rgba_unmultiplied([SIZE as usize; 2], &img);
    Some(ctx.load_texture("profile-photo", color, TextureOptions::LINEAR))
}

fn display_name(p: &Preferences) -> &str {
    match p.name.trim() {
        "" => "Taskly",
        name => name,
    }
}

fn avatar(ui: &Ui, rect: Rect, p: &Preferences, photo: Option<&TextureHandle>) {
    let radius = rect.width() / 2.;
    if let Some(photo) = photo {
        Image::from_texture(photo)
            .corner_radius(radius)
            .paint_at(ui, rect);
    } else {
        let color = COLORS[p.avatar_color % COLORS.len()];
        ui.painter().circle_filled(rect.center(), radius, color);
        let initial = display_name(p)
            .chars()
            .next()
            .unwrap_or('T')
            .to_ascii_uppercase();
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            initial,
            FontId::proportional(radius * 1.15),
            Color32::WHITE,
        );
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Profile,
    General,
    About,
}

pub(super) struct Dialog {
    page: Page,
    draft: Preferences,
    photo: Option<TextureHandle>,
    #[cfg(windows)]
    startup: std::io::Result<bool>,
    #[cfg(windows)]
    enable_startup: bool,
    error: String,
}

impl Dialog {
    fn new(p: &Preferences, photo: Option<TextureHandle>) -> Self {
        #[cfg(windows)]
        let startup = settings_windows::startup();
        Self {
            page: Page::Profile,
            draft: p.clone(),
            photo,
            #[cfg(windows)]
            enable_startup: *startup.as_ref().unwrap_or(&false),
            #[cfg(windows)]
            startup,
            error: String::new(),
        }
    }

    fn load_photo(&mut self, ctx: &Context, path: &Path) -> model::Result<()> {
        if path.metadata()?.len() > 12 << 20 {
            return Err("图片不能超过 12 MB".into());
        }
        let png = thumbnail(&std::fs::read(path)?)?;
        let handle = texture(ctx, &png).ok_or("无法生成头像预览")?;
        self.draft.avatar = Some(png);
        self.photo = Some(handle);
        Ok(())
    }

    fn profile(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(68.), Sense::hover());
            avatar(ui, rect, &self.draft, self.photo.as_ref());
            ui.add_space(10.);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    #[cfg(windows)]
                    if ui.button("选择图片").clicked() {
                        match settings_windows::choose_photo() {
                            Ok(Some(path)) => self.import(ui.ctx(), &path),
                            Ok(None) => (),
                            Err(e) => self.error = e.to_string(),
                        }
                    }
                    if ui
                        .add_enabled(self.draft.avatar.is_some(), Button::new("使用文字头像"))
                        .clicked()
                    {
                        self.photo = None;
                        self.draft.avatar = None;
                        self.error.clear();
                    }
                });
                ui.colored_label(dim(ui), "可拖入 PNG / JPG，最大 12 MB，自动居中裁剪");
            });
        });
        if let Some(path) = ui.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone())) {
            self.import(ui.ctx(), &path);
        }
        ui.add_space(10.);
        ui.label("用户名称");
        ui.add(
            TextEdit::singleline(&mut self.draft.name)
                .char_limit(24)
                .desired_width(f32::INFINITY)
                .hint_text("留空使用 Taskly，最多 24 个字符"),
        );
        ui.add_space(6.);
        ui.horizontal(|ui| {
            ui.label("文字头像底色");
            for (i, color) in COLORS.into_iter().enumerate() {
                let (r, res) = ui.allocate_exact_size(Vec2::splat(26.), Sense::click());
                ui.painter().circle_filled(r.center(), 10., color);
                if self.photo.is_none() && self.draft.avatar_color == i {
                    ui.painter()
                        .circle_stroke(r.center(), 12.5, Stroke::new(1.5_f32, ink(ui)));
                }
                if res
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("切换为此颜色的文字头像")
                    .clicked()
                {
                    self.draft.avatar_color = i;
                    self.draft.avatar = None;
                    self.photo = None;
                    self.error.clear();
                }
            }
        });
    }

    fn import(&mut self, ctx: &Context, path: &Path) {
        self.error = match self.load_photo(ctx, path) {
            Ok(()) => String::new(),
            Err(e) => format!("头像导入失败：{e}"),
        };
    }

    fn general(&mut self, ui: &mut Ui) {
        #[cfg(windows)]
        match &self.startup {
            Ok(_) => {
                ui.checkbox(&mut self.enable_startup, "开机自动运行 Taskly");
                ui.colored_label(dim(ui), "登录当前 Windows 账户后启动，保存时生效。");
            }
            Err(e) => {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    format!("无法读取开机启动项：{e}"),
                );
            }
        }
        #[cfg(not(windows))]
        ui.colored_label(dim(ui), "开机自动运行仅支持 Windows");
        ui.add_space(4.);
        ui.horizontal(|ui| {
            ui.label("启动时打开");
            ComboBox::from_id_salt("home-view")
                .width(156.)
                .selected_text(self.draft.home.name())
                .show_ui(ui, |ui| {
                    for v in [
                        View::Inbox,
                        View::Today,
                        View::Week,
                        View::All,
                        View::Calendar,
                        View::Matrix,
                        View::Focus,
                        View::Stats,
                        View::Notes,
                    ] {
                        ui.selectable_value(&mut self.draft.home, v.clone(), v.name());
                    }
                });
        });
        ui.separator();
        ui.checkbox(&mut self.draft.hide_counts, "隐藏侧边栏任务数量");
        ui.checkbox(&mut self.draft.hide_completed, "隐藏列表底部的已完成分组");
        ui.colored_label(dim(ui), "仍可在「已完成」中查看全部完成记录。");
    }

    fn about(&self, ui: &mut Ui, path: &Path) {
        ui.horizontal(|ui| {
            ui.heading("Taskly");
            ui.colored_label(accent(ui), concat!("v", env!("CARGO_PKG_VERSION")));
        });
        ui.label("任务、日历与番茄专注。个人资料和任务只保存在本机。");
        ui.add_space(6.);
        ui.colored_label(dim(ui), "数据文件");
        ui.add(Label::new(path.display().to_string()).wrap());
        if ui.button("复制数据文件路径").clicked() {
            ui.ctx().copy_text(path.display().to_string());
        }
        ui.separator();
        ui.colored_label(
            dim(ui),
            "Ctrl + ,   设置      Ctrl + K   搜索      Esc   取消设置",
        );
    }
}

impl App {
    fn avatar_texture(&self, ctx: &Context) -> Option<&TextureHandle> {
        self.avatar
            .get_or_init(|| {
                self.data
                    .preferences
                    .avatar
                    .as_deref()
                    .and_then(|png| texture(ctx, png))
            })
            .as_ref()
    }

    pub(super) fn open_settings(&mut self, ctx: &Context) {
        self.search.close();
        self.drag = None;
        self.matrix_drag = None;
        self.settings = Some(Dialog::new(
            &self.data.preferences,
            self.avatar_texture(ctx).cloned(),
        ));
    }

    pub(super) fn profile_button(&mut self, ui: &mut Ui) {
        let (r, res) = ui.allocate_exact_size(Vec2::splat(34.), Sense::click());
        avatar(
            ui,
            r.shrink(3.),
            &self.data.preferences,
            self.avatar_texture(ui.ctx()),
        );
        if res
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(format!(
                "{} · 个人资料",
                display_name(&self.data.preferences)
            ))
            .clicked()
        {
            self.open_settings(ui.ctx());
        }
    }

    pub(super) fn settings_button(&mut self, ui: &mut Ui) {
        let (r, res) = ui.allocate_exact_size(Vec2::splat(34.), Sense::click());
        let active = self.settings.is_some() || res.hovered();
        if active {
            ui.painter().rect_filled(r, 7., hover(ui));
        }
        let stroke = Stroke::new(1.5_f32, if active { ink(ui) } else { dim(ui) });
        let c = r.center();
        let mut teeth = Vec::with_capacity(32);
        for tooth in 0..8 {
            for (offset, radius) in [(-0.31, 6.8), (-0.18, 9.), (0.18, 9.), (0.31, 6.8)] {
                let angle = (tooth as f32 + offset) * std::f32::consts::FRAC_PI_4;
                teeth.push(c + Vec2::angled(angle) * radius);
            }
        }
        ui.painter().add(Shape::closed_line(teeth, stroke));
        ui.painter().circle_stroke(c, 2.8, stroke);
        if res
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("设置  Ctrl+,")
            .clicked()
        {
            self.open_settings(ui.ctx());
        }
    }

    fn apply_settings(&mut self, mut dialog: Dialog) {
        #[cfg(windows)]
        if dialog
            .startup
            .as_ref()
            .is_ok_and(|old| *old != dialog.enable_startup)
        {
            if let Err(e) = settings_windows::set_startup(dialog.enable_startup) {
                dialog.error = format!("无法修改开机启动项：{e}");
                dialog.page = Page::General;
                self.settings = Some(dialog);
                return;
            }
        }
        dialog.draft.name = dialog.draft.name.trim().to_owned();
        self.data.preferences = dialog.draft;
        self.avatar = Default::default();
    }

    pub(super) fn settings_window(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.settings.take() else {
            return;
        };
        let mut cancel = false;
        let mut apply = false;
        let response = Modal::new("taskly-settings".into())
            .frame(
                Frame::window(&ctx.style())
                    .inner_margin(22)
                    .corner_radius(14),
            )
            .show(ctx, |ui| {
                ui.set_width(448.);
                ui.horizontal(|ui| {
                    ui.heading("设置");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        cancel = ui
                            .add(Button::new("×").frame(false))
                            .on_hover_text("关闭，不保存")
                            .clicked();
                    });
                });
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut dialog.page, Page::Profile, "个人资料");
                    ui.selectable_value(&mut dialog.page, Page::General, "通用");
                    ui.selectable_value(&mut dialog.page, Page::About, "关于");
                });
                ui.separator();
                ScrollArea::vertical()
                    .id_salt("settings-body")
                    .max_height(256.)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(8.);
                        match dialog.page {
                            Page::Profile => dialog.profile(ui),
                            Page::General => dialog.general(ui),
                            Page::About => dialog.about(ui, &self.db.path),
                        }
                    });
                if !dialog.error.is_empty() {
                    ui.add(
                        Label::new(RichText::new(&dialog.error).color(ui.visuals().error_fg_color))
                            .truncate(),
                    )
                    .on_hover_text(&dialog.error);
                }
                ui.separator();
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    apply = ui
                        .add_sized([80., 32.], primary(ui, RichText::new("保存")))
                        .clicked();
                    cancel |= ui.add_sized([72., 32.], Button::new("取消")).clicked();
                });
            });
        if apply {
            self.apply_settings(dialog);
        } else if !cancel && !response.should_close() {
            self.settings = Some(dialog);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_data_keeps_original_defaults() {
        let data: Data = serde_json::from_str(r#"{"seq":1,"lists":[],"tasks":[]}"#).unwrap();
        assert!(data.preferences == Preferences::default());
        assert_eq!(display_name(&data.preferences), "Taskly");
        assert_eq!(data.preferences.home, View::Inbox);
    }

    #[test]
    fn avatar_crops_center_and_rejects_bad_input() {
        let mut photo = ::image::RgbImage::new(360, 120);
        for (x, _, pixel) in photo.enumerate_pixels_mut() {
            if (120..240).contains(&x) {
                *pixel = ::image::Rgb([220, 20, 20]);
            }
        }
        for format in [ImageFormat::Jpeg, ImageFormat::Png] {
            let mut bytes = Cursor::new(Vec::new());
            photo.write_to(&mut bytes, format).unwrap();
            let png = thumbnail(bytes.get_ref()).unwrap();
            let img = ::image::load_from_memory(&png).unwrap().into_rgb8();
            assert_eq!(img.dimensions(), (SIZE, SIZE));
            assert!(img.get_pixel(4, 8)[0] > 190);
        }
        assert!(thumbnail(b"not a photo").is_err());
        assert!(thumbnail(b"\x89PNG\r\n\x1a\n").is_err());
    }

    fn frame(app: &mut App, ctx: &Context, events: Vec<Event>) -> FullOutput {
        let input = RawInput {
            events,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960., 570.))),
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            SidePanel::left("rail")
                .exact_width(44.)
                .resizable(false)
                .frame(Frame::new().inner_margin(Margin::symmetric(5, 14)))
                .show(ctx, |ui| {
                    app.profile_button(ui);
                    ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                        app.settings_button(ui);
                        app.skin_button(ui);
                    });
                });
            app.settings_window(ctx);
            app.skin_window(ctx);
        })
    }

    fn click(app: &mut App, ctx: &Context, at: Pos2) {
        let _ = frame(app, ctx, vec![Event::PointerMoved(at)]);
        for pressed in [true, false] {
            let _ = frame(
                app,
                ctx,
                vec![
                    Event::PointerMoved(at),
                    Event::PointerButton {
                        pos: at,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
    }

    fn label(app: &mut App, ctx: &Context, text: &str) -> Pos2 {
        let _ = frame(app, ctx, vec![]);
        let out = frame(app, ctx, vec![]);
        let pos = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == text => Some(t.pos + t.galley.size() * 0.5),
                _ => None,
            })
            .unwrap_or_else(|| panic!("未显示：{text}"));
        assert!((0.0..570.).contains(&pos.y));
        pos
    }

    #[test]
    fn rail_skin_switch_scroll_and_reopen() {
        let path = std::env::temp_dir().join(format!(
            "taskly-skin-{}-{}.json",
            std::process::id(),
            Local::now().timestamp_nanos_opt().unwrap()
        ));
        let (db, data) = open(&path).unwrap();
        let mut app = App::new(db, data);
        let ctx = Context::default();
        configure(&ctx);
        let _ = frame(&mut app, &ctx, vec![]);
        click(&mut app, &ctx, pos2(22., 497.));
        assert!(app.skins_open && app.settings.is_none());
        for (name, skin) in [
            ("晴蓝", Skin::Blue),
            ("暗夜", Skin::Night),
            ("春季", Skin::Spring),
        ] {
            let at = label(&mut app, &ctx, name);
            click(&mut app, &ctx, at);
            assert_eq!(app.data.preferences.skin, skin);
            assert_eq!(ctx.style().visuals.panel_fill, skin.palette().0);
            assert_eq!(ctx.style().visuals.dark_mode, skin.palette().2);
        }
        let at = pos2(480., 285.);
        let _ = frame(
            &mut app,
            &ctx,
            vec![
                Event::PointerMoved(at),
                Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    delta: vec2(0., -450.),
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        for _ in 0..12 {
            let _ = frame(&mut app, &ctx, vec![]);
        }
        let city = label(&mut app, &ctx, "广州");
        click(&mut app, &ctx, city);
        assert_eq!(app.data.preferences.skin, Skin::Guangzhou);
        let close = label(&mut app, &ctx, "×");
        click(&mut app, &ctx, close);
        assert!(!app.modal_open());
        assert_eq!(app.view, View::Inbox);
        save(&app.db, &app.data).unwrap();
        drop(app);
        let (db, data) = open(&path).unwrap();
        assert_eq!(data.preferences.skin, Skin::Guangzhou);
        drop(db);
        std::fs::remove_file(path.with_extension("lock")).unwrap();
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn gear_dialog_cancel_and_save_then_reopen() {
        let path = std::env::temp_dir().join(format!(
            "taskly-prefs-{}-{}.json",
            std::process::id(),
            Local::now().timestamp_nanos_opt().unwrap()
        ));
        let (db, data) = open(&path).unwrap();
        let mut app = App::new(db, data);
        let ctx = Context::default();
        configure(&ctx);
        let _ = frame(&mut app, &ctx, vec![]);
        click(&mut app, &ctx, pos2(22., 539.));
        app.settings.as_mut().unwrap().draft.name = "未保存".into();
        for text in ["通用", "隐藏侧边栏任务数量", "关于", "取消"] {
            let at = label(&mut app, &ctx, text);
            click(&mut app, &ctx, at);
        }
        assert!(app.settings.is_none());
        assert!(app.data.preferences == Preferences::default());
        let _ = frame(&mut app, &ctx, vec![]);
        click(&mut app, &ctx, pos2(22., 31.));
        let dialog = app.settings.as_mut().unwrap();
        dialog.draft.name = "  李明  ".into();
        dialog.draft.home = View::Today;
        let mut bytes = Cursor::new(Vec::new());
        ::image::RgbImage::new(40, 30)
            .write_to(&mut bytes, ImageFormat::Png)
            .unwrap();
        dialog.draft.avatar = Some(thumbnail(bytes.get_ref()).unwrap());
        for text in ["通用", "隐藏列表底部的已完成分组", "保存"] {
            let at = label(&mut app, &ctx, text);
            click(&mut app, &ctx, at);
        }
        assert!(app.settings.is_none());
        assert_eq!(app.view, View::Inbox);
        save(&app.db, &app.data).unwrap();
        drop(app);
        let (db, data) = open(&path).unwrap();
        let app = App::new(db, data);
        assert_eq!(app.view, View::Today);
        assert_eq!(app.data.preferences.name, "李明");
        assert!(app.data.preferences.hide_completed);
        assert!(app.avatar_texture(&ctx).is_some());
        drop(app);
        std::fs::remove_file(path.with_extension("lock")).unwrap();
        std::fs::remove_file(path).unwrap();
    }
}
