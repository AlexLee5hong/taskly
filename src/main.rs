#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod boards;
#[cfg(windows)]
mod desktop_alert;
mod detail;
mod export;
mod focus;
mod rich_notes;
mod schedule;
mod search;
mod settings;
#[cfg(windows)]
mod settings_windows;
mod stats;
mod task_menu;
mod theme;
use theme::*;
mod model;
#[cfg(test)]
mod tests;
use chrono::{Local, NaiveDate, NaiveDateTime};
use eframe::egui::*;
use model::{Id, *};
use std::collections::BTreeSet;
mod skins;
#[cfg(test)]
const FMT: &str = "%Y-%m-%d %H:%M";
fn main() -> model::Result<()> {
    let dir =
        std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into()))
            .join("Taskly");
    std::fs::create_dir_all(&dir)?;
    let (db, data) = open(&dir.join("taskly.json"))?;
    let mut wgpu_options = eframe::egui_wgpu::WgpuConfiguration::default();
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut wgpu_options.wgpu_setup {
        setup.instance_descriptor.backends = wgpu::Backends::DX12;
    }
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        wgpu_options,
        #[cfg(windows)]
        event_loop_builder: Some(Box::new(|builder| {
            use winit::platform::windows::EventLoopBuilderExtWindows;
            builder.with_msg_hook(rich_notes::watch_paste);
        })),
        viewport: ViewportBuilder::default()
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!(
                "../assets/taskly.png"
            ))?)
            .with_inner_size([1190., 770.])
            .with_min_inner_size([960., 570.])
            .with_maximized(true),
        ..Default::default()
    };
    eframe::run_native(
        "Taskly",
        options,
        Box::new(move |cc| {
            let ctx = &cc.egui_ctx;
            let mut fonts = FontDefinitions::default();
            for path in [
                "C:/Windows/Fonts/msyh.ttc",
                "C:/Windows/Fonts/simhei.ttf",
                "C:/Windows/Fonts/simsun.ttc",
            ] {
                // 借用模式（Cow::Borrowed）：epaint 内部对 owned 数据会 clone 一份给 ab_glyph，
                // 20MB 的字体文件会因此变成两份。mmap + 'static 切片可以省掉整份拷贝。
                if let Some(bytes) = mmap_font(path) {
                    fonts
                        .font_data
                        .insert("cn".into(), FontData::from_static(bytes).into());
                    for family in fonts.families.values_mut() {
                        family.push("cn".into());
                    }
                    break;
                }
            }
            ctx.set_fonts(fonts);
            apply_skin(ctx, data.preferences.skin);
            Ok(Box::new(App::new(db, data)))
        }),
    )?;
    Ok(())
}
/// 把系统字体以只读内存映射的方式借给 epaint：既不复制字节，也不占进程私有内存
/// （页是文件后备的，可被系统回收）。映射需要活到进程结束，因此直接泄漏。
fn mmap_font(path: &str) -> Option<&'static [u8]> {
    let file = std::fs::File::open(path).ok()?;
    match unsafe { memmap2::Mmap::map(&file) } {
        Ok(map) => Some(Box::leak(Box::new(map))),
        Err(_) => Some(Box::leak(std::fs::read(path).ok()?.into_boxed_slice())),
    }
}
struct App {
    db: Store,
    data: Data,
    view: View,
    calendar: boards::Calendar,
    selected: Id,
    new: String,
    list: String,
    child: String,
    picker: Option<schedule::Picker>,
    delete: Id,
    #[cfg(windows)]
    alerts: Option<desktop_alert::Service>,
    notice: Id,
    attention_at: Option<NaiveDateTime>,
    dirty: bool,
    error: String,
    rename: String,
    menu: task_menu::MenuState,
    search: search::Search,
    settings: Option<settings::Dialog>,
    skins_open: bool,
    avatar: std::cell::OnceCell<Option<TextureHandle>>,
    /// 番茄专注页的计时状态（记录本身存在 data.sessions 里）。
    focus: focus::Timer,
    /// 当前拖拽任务及鼠标按下起点；独立于 egui 控件 drag_started 状态。
    drag: Option<(Id, Pos2)>,
    /// 四象限里正在拖拽的任务与按下起点，跨帧保存到松手为止。
    matrix_drag: Option<(Id, Pos2)>,
    /// 四个象限各自的「添加任务」输入草稿。
    matrix_drafts: [String; 4],
    /// 四象限是否显示各象限顶部的快捷新增输入框，默认关闭。
    matrix_show_add: bool,
    /// 列表页签 / 四象限是否在任务行显示日期（截止 / 开始时间），默认关闭。
    show_dates: bool,
    /// 统计页当前分页：总览 / 任务 / 专注。
    stats_tab: stats::Tab,
    /// 底部短暂提示：文案与出现时刻。
    toast: Option<(String, std::time::Instant)>,
    /// 启动时窗口最大化校正的截止时刻（见 `ensure_startup_maximized`）。
    #[cfg(windows)]
    startup_maximize_until: Option<std::time::Instant>,
}
#[cfg(test)]
fn stamp(d: Option<NaiveDateTime>) -> String {
    d.map(|x| x.format(FMT).to_string()).unwrap_or_default()
}
#[cfg(test)]
fn read_date(s: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(s.trim(), FMT)
        .ok()
        .filter(|d| (1900..=9900).contains(&chrono::Datelike::year(d)))
}
fn input(ui: &mut Ui, s: &mut String, hint: &str) -> bool {
    Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .corner_radius(5)
        .inner_margin(Margin::symmetric(4, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                let click = ui
                    .add(Button::new(RichText::new("＋").color(dim(ui))).frame(false))
                    .on_hover_text(hint)
                    .clicked();
                let r = ui.add(
                    TextEdit::singleline(s)
                        .frame(false)
                        .desired_width(f32::INFINITY)
                        .hint_text(hint),
                );
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if enter || click {
                    r.request_focus();
                }
                (enter || click) && !s.trim().is_empty()
            })
            .inner
        })
        .inner
}
impl App {
    fn modal_open(&self) -> bool {
        self.settings.is_some() || self.skins_open
    }

    fn new(db: Store, data: Data) -> Self {
        Self {
            db,
            view: data.preferences.home.clone(),
            data,
            settings: None,
            skins_open: false,
            avatar: Default::default(),
            calendar: Default::default(),
            selected: 0,
            new: String::new(),
            list: String::new(),
            child: String::new(),
            picker: None,
            delete: 0,
            #[cfg(windows)]
            alerts: None,
            notice: 0,
            attention_at: None,
            dirty: false,
            error: String::new(),
            rename: String::new(),
            menu: Default::default(),
            search: Default::default(),
            focus: Default::default(),
            drag: None,
            matrix_drag: None,
            matrix_drafts: Default::default(),
            matrix_show_add: false,
            show_dates: false,
            stats_tab: Default::default(),
            toast: None,
            #[cfg(windows)]
            startup_maximize_until: Some(
                std::time::Instant::now() + std::time::Duration::from_millis(1500),
            ),
        }
    }
    /// 启动时确保窗口真正最大化。eframe/egui-winit 创建窗口后还会用初始尺寸异步
    /// SetWindowPos 一次，把刚设置的最大化状态改回普通尺寸（此时窗口仍带
    /// WS_MAXIMIZE 样式，但实际只有初始大小）。这里在启动后的短时间内逐帧检查
    /// 窗口外框是否铺满显示器，没有就重新最大化，直到生效。
    #[cfg(windows)]
    fn ensure_startup_maximized(&mut self, ctx: &Context) {
        let Some(until) = self.startup_maximize_until else {
            return;
        };
        if std::time::Instant::now() >= until {
            self.startup_maximize_until = None;
            return;
        }
        let (outer, monitor, maximized) = ctx.input(|i| {
            let vp = i.viewport();
            (vp.outer_rect, vp.monitor_size, vp.maximized)
        });
        let full = match (outer, monitor) {
            (Some(o), Some(m)) if m.x > 0. && m.y > 0. => {
                o.width() >= m.x * 0.95 && o.height() >= m.y * 0.95
            }
            _ => maximized.unwrap_or(false),
        };
        if !full {
            // 先恢复再最大化：窗口可能带着 WS_MAXIMIZE 样式却仍是初始尺寸，
            // 此时单发最大化命令不会真正改变窗口大小。
            ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
            ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(80));
    }
    fn select(&mut self, id: Id) {
        self.selected = id;
        self.child.clear();
        self.picker = None;
    }
    fn nav(&mut self, ui: &mut Ui, v: View, today: NaiveDate) {
        let show_count = !self.data.preferences.hide_counts;
        let selected = self.view == v;
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::click());
        let painter = ui.painter();
        if selected {
            painter.rect_filled(rect, 5., active(ui));
        } else if resp.hovered() {
            painter.rect_filled(rect, 5., hover(ui));
        }
        icon(
            ui,
            rect.left_center() + vec2(17., 0.),
            &v,
            if selected { ink(ui) } else { dim(ui) },
        );
        let mut text_area = rect;
        text_area.max.x -= if show_count { 42. } else { 12. };
        if let View::List(name) = &v {
            let i = self.data.lists.iter().position(|s| s == name).unwrap_or(0);
            painter.circle_filled(
                rect.right_center() - vec2(if show_count { 41. } else { 12. }, 0.),
                3.,
                [
                    accent(ui),
                    ui.visuals().warn_fg_color,
                    priority_colors(ui)[0],
                    ui.visuals().error_fg_color,
                    if ui.visuals().dark_mode {
                        rgb(0xca87f1)
                    } else {
                        rgb(0x8340ac)
                    },
                ][i % 5],
            );
            text_area.max.x -= 7.;
        }
        painter.with_clip_rect(text_area).text(
            rect.left_center() + vec2(34., 0.),
            Align2::LEFT_CENTER,
            v.name(),
            FontId::proportional(14.),
            ink(ui),
        );
        if show_count {
            let count = self
                .data
                .tasks
                .iter()
                .filter(|t| t.visible(&v, today))
                .count();
            painter.text(
                rect.right_center() - vec2(12., 0.),
                Align2::RIGHT_CENTER,
                count.to_string(),
                FontId::proportional(14.),
                if selected { accent(ui) } else { dim(ui) },
            );
        }
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.rename = v.name().into();
            self.view = v;
            self.select(0);
        }
    }
    fn sidebar(&mut self, ui: &mut Ui, today: NaiveDate) {
        ui.spacing_mut().item_spacing.y = 3.;
        for v in [View::Today, View::Week, View::Inbox, View::All] {
            self.nav(ui, v, today);
        }
        ui.separator();
        ui.colored_label(dim(ui), "我的清单");
        for s in self.data.lists.clone() {
            self.nav(ui, View::List(s), today);
        }
        if input(ui, &mut self.list, "新建清单") {
            let s = self.list.trim().to_owned();
            if !self.data.lists.contains(&s) {
                self.data.lists.push(s.clone());
            }
            self.rename = s.clone();
            self.view = View::List(s);
            self.list.clear();
            self.select(0);
        }
        ui.separator();
        self.nav(ui, View::Done, today);
        self.nav(ui, View::Abandoned, today);
        self.nav(ui, View::Notes, today);
        ui.separator();
        ui.colored_label(dim(ui), "标签");
        let tags: BTreeSet<String> = self
            .data
            .tasks
            .iter()
            .filter(|t| !t.done)
            .flat_map(|t| t.labels().map(String::from))
            .collect();
        for s in tags {
            self.nav(ui, View::Tag(s), today);
        }
    }
    fn center(&mut self, ui: &mut Ui, now: NaiveDateTime) {
        if self.view != View::Matrix {
            // 离开四象限时丢掉跨帧的拖拽状态，避免回到该视图时残留一个幽灵。
            self.matrix_drag = None;
        }
        // 只有收集箱和清单支持上下拖拽排序，其它视图丢弃残留的列表拖拽状态。
        if !matches!(self.view, View::Inbox | View::List(_)) {
            self.drag = None;
        }
        match self.view {
            View::Calendar => return self.calendar_view(ui, now),
            View::Matrix => return self.matrix(ui, now),
            View::Focus => return self.focus_view(ui, now),
            View::Stats => return self.stats_view(ui, now),
            _ => {}
        }
        let today = now.date();
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(20., 29.), Sense::hover());
            icon(ui, r.center(), &self.view, ink(ui));
            let count = self
                .data
                .tasks
                .iter()
                .filter(|t| t.visible(&self.view, today))
                .count();
            let title_w = ui
                .painter()
                .layout_no_wrap(
                    self.view.name().to_string(),
                    FontId::proportional(19.),
                    ink(ui),
                )
                .size()
                .x;
            let max_title = (ui.available_width() - 84. - 62.).max(40.);
            ui.add_sized(
                [(title_w + 2.).min(max_title), 29.],
                Label::new(RichText::new(self.view.name()).heading().strong())
                    .truncate()
                    .halign(Align::Min),
            );
            // 每个页签左上角（标题旁）都提供导出：把当前页签的任务列表导出为 Excel。
            if ui
                .add(Button::new(RichText::new("导出").size(13.)))
                .on_hover_text("导出当前页签任务为 Excel（.xlsx）")
                .clicked()
            {
                self.export_current(now);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.checkbox(&mut self.show_dates, "日期")
                    .on_hover_text("勾选后在任务行显示截止日期");
                if let View::List(old) = self.view.clone() {
                    ui.menu_button("···", |ui| {
                        ui.set_min_width(205.);
                        ui.label("管理清单");
                        ui.text_edit_singleline(&mut self.rename);
                        let s = self.rename.trim().to_string();
                        if ui
                            .add_enabled(
                                !s.is_empty() && !self.data.lists.contains(&s),
                                Button::new("重命名"),
                            )
                            .clicked()
                        {
                            for t in &mut self.data.tasks {
                                if t.list == old {
                                    t.list = s.clone();
                                }
                            }
                            for l in &mut self.data.lists {
                                if *l == old {
                                    *l = s.clone();
                                }
                            }
                            self.view = View::List(s);
                        } else if ui.button("移除清单，任务移入收集箱").clicked() {
                            self.data.lists.retain(|x| *x != old);
                            for t in &mut self.data.tasks {
                                if t.list == old {
                                    t.list.clear();
                                }
                            }
                            self.view = View::Inbox;
                        }
                    });
                }
                ui.colored_label(dim(ui), count.to_string());
            });
        });
        if !matches!(self.view, View::Done | View::Abandoned | View::Notes)
            && input(ui, &mut self.new, "添加任务，回车创建")
        {
            if let Some(id) = self
                .new
                .trim()
                .strip_prefix("taskly://task/")
                .and_then(|s| s.parse::<Id>().ok())
            {
                if self.data.get(id).is_some() {
                    self.select(id);
                    self.new.clear();
                } else {
                    ui.colored_label(ui.visuals().error_fg_color, "未找到链接对应的本地任务");
                }
            } else {
                let mut t = Task {
                    title: self.new.trim().into(),
                    ..Default::default()
                };
                match &self.view {
                    View::List(s) => t.list = s.clone(),
                    View::Tag(s) => t.tags = s.clone(),
                    View::Today | View::Week => t.due = today.and_hms_opt(23, 59, 0),
                    _ => {}
                }
                let id = self.data.add(t);
                self.select(id);
                self.new.clear();
            }
        }
        let mut ids: Vec<_> = self
            .data
            .tasks
            .iter()
            .filter(|t| t.visible(&self.view, today))
            .map(|t| t.id)
            .collect();
        if self.view == View::Done {
            self.data.sort_done(&mut ids);
        }
        let mut completed: Vec<_> = self
            .data
            .tasks
            .iter()
            .filter(|t| {
                !self.data.preferences.hide_completed
                    && t.done
                    && !t.abandoned
                    && !t.note
                    && match &self.view {
                        View::Inbox => t.list.is_empty(),
                        View::List(s) => &t.list == s,
                        View::All => true,
                        View::Tag(s) => t.labels().any(|x| x == s),
                        _ => false,
                    }
            })
            .map(|t| t.id)
            .collect();
        self.data.sort_done(&mut completed);
        if ids.is_empty() {
            ui.add_space(54.);
            ui.vertical_centered(|ui| {
                ui.colored_label(dim(ui), "这里还没有任务");
            });
        }
        // 收集箱和清单是「手动排序」的容器，允许拖拽调整上下位置。
        let mode = if matches!(self.view, View::Inbox | View::List(_)) {
            RowMode::Sortable
        } else {
            RowMode::Plain
        };
        ScrollArea::vertical().id_salt("rows").show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            self.rows(ui, ids, now, mode);
            if !completed.is_empty() {
                ui.add_space(10.);
                CollapsingHeader::new(format!("已完成   {}", completed.len()))
                    .id_salt("finished")
                    .default_open(true)
                    .show_unindented(ui, |ui| {
                        self.rows(ui, completed, now, RowMode::Plain);
                    });
            }
        });
    }
    /// 渲染任务行，返回每行在屏幕上的矩形（四象限拖拽用它做起点 / 落点判定）。
    fn rows(
        &mut self,
        ui: &mut Ui,
        ids: Vec<Id>,
        now: NaiveDateTime,
        mode: RowMode,
    ) -> Vec<(Id, Rect)> {
        let mut ids = ids;
        let pinned: BTreeSet<_> = self
            .data
            .tasks
            .iter()
            .filter(|t| t.pinned)
            .map(|t| t.id)
            .collect();
        ids.sort_by_key(|id| !pinned.contains(id));
        let mut layout = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(t) = self.data.get(id) {
                let out = ui.push_id(id, |ui| {
                    task_row(ui, t, self.selected == id, now, mode, self.show_dates)
                });
                let (toggle, open, remove, response) = out.inner;
                layout.push((id, out.response.rect));
                self.task_menu(response, id, now);
                if toggle {
                    self.data.toggle(id, now);
                }
                if open {
                    self.select(id);
                }
                if remove {
                    self.delete = id;
                }
            }
        }
        // 只有活动任务列表（Sortable）驱动排序拖拽；已完成区等 Plain 行不能清掉
        // 同一帧里刚记录的拖拽状态，否则有已完成任务时整个列表都拖不动。
        if mode == RowMode::Sortable {
            if self.modal_open() {
                self.drag = None;
            } else {
                self.reorder(ui, &layout);
            }
        }
        layout
    }
    /// 直接跟踪鼠标按下起点与按钮状态，不依赖 egui 控件间的 drag sense 竞争。
    fn reorder(&mut self, ui: &mut Ui, layout: &[(Id, Rect)]) {
        let (pressed, down, released, pointer) = ui.input(|i| {
            (
                i.pointer.button_pressed(PointerButton::Primary),
                i.pointer.button_down(PointerButton::Primary),
                i.pointer.button_released(PointerButton::Primary),
                i.pointer.interact_pos(),
            )
        });
        if pressed {
            if let Some(pos) = pointer {
                self.drag = layout
                    .iter()
                    .find(|(_, rect)| rect.contains(pos))
                    .map(|(id, _)| (*id, pos));
            }
        }
        let Some((id, origin)) = self.drag else {
            return;
        };
        if self.data.get(id).is_none() {
            self.drag = None;
            return;
        }
        let moved = pointer.is_some_and(|p| p.distance(origin) >= 6.);
        if !moved {
            if released || !down {
                self.drag = None;
            }
            return;
        }
        if let Some(p) = pointer {
            let pinned = self.data.get(id).is_some_and(|t| t.pinned);
            let group: Vec<(Id, Rect)> = layout
                .iter()
                .filter(|(tid, _)| self.data.get(*tid).is_some_and(|t| t.pinned == pinned))
                .copied()
                .collect();
            let me = group.iter().position(|(x, _)| *x == id).unwrap_or(0);
            let slot = drop_slot(&group, p.y);
            let still = slot == me || slot == me + 1;
            if !still {
                let y = if slot == 0 {
                    group.first().map(|r| r.1.top())
                } else if slot >= group.len() {
                    group.last().map(|r| r.1.bottom())
                } else {
                    group.get(slot).map(|r| r.1.top())
                };
                if let Some(y) = y {
                    let area = ui.min_rect();
                    ui.painter().hline(
                        area.left()..=area.right(),
                        y,
                        Stroke::new(2_f32, accent(ui)),
                    );
                    ui.painter()
                        .circle_filled(pos2(area.left() + 3., y), 3., accent(ui));
                }
            }
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            if let Some(t) = self.data.get(id) {
                boards::drag_ghost(ui, t, p);
            }
            if released {
                let inside = layout
                    .first()
                    .is_some_and(|r| p.x >= r.1.left() - 4. && p.x <= r.1.right() + 4.);
                if inside && !still {
                    let anchor = group
                        .get(slot)
                        .map(|r| (r.0, false))
                        .or(group.last().map(|r| (r.0, true)));
                    if let Some((anchor, after)) = anchor {
                        self.data.place(id, anchor, after);
                    }
                }
                self.drag = None;
            }
        } else if released || !down {
            self.drag = None;
        }
    }
}

/// 指针落在行列表的哪个插入槽位：第一行「中线以上」之前，都不满足就是末尾。
fn drop_slot(rows: &[(Id, Rect)], y: f32) -> usize {
    rows.iter()
        .position(|(_, r)| y < r.center().y)
        .unwrap_or(rows.len())
}
