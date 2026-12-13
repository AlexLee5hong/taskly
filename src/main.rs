#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod boards;
#[cfg(windows)]
mod desktop_alert;
mod detail;
mod rich_notes;
mod schedule;
mod search;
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
const BLUE: Color32 = Color32::from_rgb(117, 177, 255);
const DIM: Color32 = Color32::from_gray(162);
const RED: Color32 = Color32::from_rgb(255, 129, 113);
const FMT: &str = "%Y-%m-%d %H:%M";
fn main() -> model::Result<()> {
    let dir =
        std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into()))
            .join("Taskly");
    std::fs::create_dir_all(&dir)?;
    let (db, data) = open(&dir.join("taskly.json"))?;
    let options = eframe::NativeOptions {
        #[cfg(windows)]
        event_loop_builder: Some(Box::new(|builder| {
            use winit::platform::windows::EventLoopBuilderExtWindows;
            builder.with_msg_hook(rich_notes::watch_paste);
        })),
        viewport: ViewportBuilder::default()
            .with_inner_size([1190., 770.])
            .with_min_inner_size([960., 570.]),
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
            configure(ctx);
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
}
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
        .fill(Color32::from_gray(35))
        .corner_radius(5)
        .inner_margin(Margin::symmetric(4, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                let click = ui
                    .add(Button::new(RichText::new("＋").color(DIM)).frame(false))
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
fn panel(color: [u8; 3]) -> Frame {
    Frame::new()
        .fill(Color32::from_rgb(color[0], color[1], color[2]))
        .inner_margin(16)
}
impl App {
    fn new(db: Store, data: Data) -> Self {
        Self {
            db,
            data,
            view: View::Inbox,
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
        }
    }
    fn select(&mut self, id: Id) {
        self.selected = id;
        self.child.clear();
        self.picker = None;
    }
    fn nav(&mut self, ui: &mut Ui, v: View, today: NaiveDate) {
        let count = self
            .data
            .tasks
            .iter()
            .filter(|t| t.visible(&v, today))
            .count();
        let selected = self.view == v;
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::click());
        let painter = ui.painter();
        if selected {
            painter.rect_filled(rect, 5., ACTIVE);
        } else if resp.hovered() {
            painter.rect_filled(rect, 5., HOVER);
        }
        icon(
            painter,
            rect.left_center() + vec2(17., 0.),
            &v,
            if selected { INK } else { DIM },
        );
        let mut text_area = rect;
        text_area.max.x -= 42.;
        if let View::List(name) = &v {
            let i = self.data.lists.iter().position(|s| s == name).unwrap_or(0);
            painter.circle_filled(
                rect.right_center() - vec2(41., 0.),
                3.,
                [
                    BLUE,
                    Color32::GOLD,
                    Color32::LIGHT_GREEN,
                    RED,
                    Color32::from_rgb(202, 135, 241),
                ][i % 5],
            );
            text_area.max.x -= 7.;
        }
        painter.with_clip_rect(text_area).text(
            rect.left_center() + vec2(34., 0.),
            Align2::LEFT_CENTER,
            v.name(),
            FontId::proportional(14.),
            INK,
        );
        painter.text(
            rect.right_center() - vec2(12., 0.),
            Align2::RIGHT_CENTER,
            count.to_string(),
            FontId::proportional(14.),
            if selected { BLUE } else { DIM },
        );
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
        ui.colored_label(DIM, "我的清单");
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
        ui.colored_label(DIM, "标签");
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
        match self.view {
            View::Calendar => return self.calendar_view(ui, now),
            View::Matrix => return self.matrix(ui, now),
            _ => {}
        }
        let today = now.date();
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(20., 29.), Sense::hover());
            icon(ui.painter(), r.center(), &self.view, INK);
            let count = self
                .data
                .tasks
                .iter()
                .filter(|t| t.visible(&self.view, today))
                .count();
            ui.add_sized(
                [(ui.available_width() - 84.).max(40.), 29.],
                Label::new(RichText::new(self.view.name()).heading().strong())
                    .truncate()
                    .halign(Align::Min),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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
                ui.colored_label(DIM, count.to_string());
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
                    ui.colored_label(RED, "未找到链接对应的本地任务");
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
        let ids: Vec<_> = self
            .data
            .tasks
            .iter()
            .filter(|t| t.visible(&self.view, today))
            .map(|t| t.id)
            .collect();
        let completed: Vec<_> = self
            .data
            .tasks
            .iter()
            .filter(|t| {
                t.done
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
        if ids.is_empty() {
            ui.add_space(54.);
            ui.vertical_centered(|ui| {
                ui.colored_label(DIM, "这里还没有任务");
            });
        }
        ScrollArea::vertical().id_salt("rows").show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            self.rows(ui, ids, now);
            if !completed.is_empty() {
                ui.add_space(10.);
                CollapsingHeader::new(format!("已完成   {}", completed.len()))
                    .id_salt("finished")
                    .default_open(true)
                    .show_unindented(ui, |ui| self.rows(ui, completed, now));
            }
        });
    }
    fn rows(&mut self, ui: &mut Ui, ids: Vec<Id>, now: NaiveDateTime) {
        let mut ids = ids;
        let pinned: BTreeSet<_> = self
            .data
            .tasks
            .iter()
            .filter(|t| t.pinned)
            .map(|t| t.id)
            .collect();
        ids.sort_by_key(|id| !pinned.contains(id));
        for id in ids {
            if let Some(t) = self.data.get(id) {
                let (toggle, open, response) = ui
                    .push_id(id, |ui| task_row(ui, t, self.selected == id, now))
                    .inner;
                self.task_menu(response, id, now);
                if toggle {
                    self.data.toggle(id, now);
                }
                if open {
                    self.select(id);
                }
            }
        }
    }
}
