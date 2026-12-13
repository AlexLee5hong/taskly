#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod detail;
mod model;
#[cfg(test)]
mod tests;
use chrono::{Local, NaiveDate, NaiveDateTime};
use eframe::egui::*;
use model::{Id, *};
use std::collections::BTreeSet;
const BLUE: Color32 = Color32::from_rgb(117, 177, 255);
const DIM: Color32 = Color32::from_rgb(155, 168, 191);
const RED: Color32 = Color32::from_rgb(255, 129, 113);
const FMT: &str = "%Y-%m-%d %H:%M";
fn main() -> model::Result<()> {
    let dir =
        std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into()))
            .join("Taskly");
    std::fs::create_dir_all(&dir)?;
    let (db, data) = open(&dir.join("taskly.json"))?;
    let options = eframe::NativeOptions {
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
                if let Ok(bytes) = std::fs::read(path) {
                    fonts
                        .font_data
                        .insert("cn".into(), FontData::from_owned(bytes).into());
                    for family in fonts.families.values_mut() {
                        family.push("cn".into());
                    }
                    break;
                }
            }
            ctx.set_fonts(fonts);
            ctx.set_visuals(Visuals::dark());
            ctx.style_mut(|s| {
                s.spacing.item_spacing = vec2(8., 9.);
                s.spacing.button_padding = vec2(9., 6.);
                s.spacing.interact_size.y = 27.;
                s.text_styles
                    .insert(TextStyle::Body, FontId::proportional(15.));
                s.text_styles
                    .insert(TextStyle::Button, FontId::proportional(15.));
                s.visuals.selection.bg_fill = Color32::from_rgb(37, 73, 121);
                s.visuals.override_text_color = Some(Color32::from_rgb(224, 231, 245));
            });
            Ok(Box::new(App::new(db, data)))
        }),
    )?;
    Ok(())
}
struct App {
    db: Store,
    data: Data,
    view: View,
    selected: Id,
    new: String,
    list: String,
    child: String,
    check: String,
    dates: [String; 2],
    delete: Id,
    notice: Id,
    dirty: bool,
    error: String,
    rename: String,
}
fn stamp(d: Option<NaiveDateTime>) -> String {
    d.map(|x| x.format(FMT).to_string()).unwrap_or_default()
}
fn read_date(s: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(s.trim(), FMT)
        .ok()
        .filter(|d| (1900..=9900).contains(&chrono::Datelike::year(d)))
}
fn input(ui: &mut Ui, s: &mut String, hint: &str) -> bool {
    ui.horizontal(|ui| {
        let r = ui.add(
            TextEdit::singleline(s)
                .desired_width((ui.available_width() - 48.).max(65.))
                .hint_text(hint),
        );
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let click = ui.button("＋").clicked();
        if enter {
            r.request_focus();
        }
        (enter || click) && !s.trim().is_empty()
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
            selected: 0,
            new: String::new(),
            list: String::new(),
            child: String::new(),
            check: String::new(),
            dates: Default::default(),
            delete: 0,
            notice: 0,
            dirty: false,
            error: String::new(),
            rename: String::new(),
        }
    }
    fn select(&mut self, id: Id) {
        self.selected = id;
        self.child.clear();
        self.check.clear();
        if let Some(t) = self.data.get(id) {
            self.dates = [stamp(t.start), stamp(t.due)];
        }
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
            painter.rect_filled(rect, 6., Color32::from_rgb(37, 73, 121));
        } else if resp.hovered() {
            painter.rect_filled(rect, 6., Color32::from_rgb(29, 36, 49));
        }
        painter.text(
            rect.left_center() + vec2(12., 0.),
            Align2::LEFT_CENTER,
            v.name(),
            FontId::proportional(15.),
            Color32::from_rgb(224, 231, 245),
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
        ui.label(RichText::new("Taskly").strong().size(27.).color(BLUE));
        ui.colored_label(DIM, today.to_string());
        ui.add_space(9.);
        for v in [View::Inbox, View::Today, View::Week, View::All, View::Done] {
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
        let today = now.date();
        ui.heading(self.view.name());
        if let View::List(old) = self.view.clone() {
            ui.collapsing("管理清单", |ui| {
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
        if self.view != View::Done && input(ui, &mut self.new, "添加任务，回车创建") {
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
        ui.separator();
        let ids: Vec<_> = self
            .data
            .tasks
            .iter()
            .filter(|t| t.visible(&self.view, today))
            .map(|t| t.id)
            .collect();
        ui.colored_label(DIM, format!("{} 项任务", ids.len()));
        if ids.is_empty() {
            ui.add_space(54.);
            ui.vertical_centered(|ui| {
                ui.colored_label(DIM, "这里还没有任务");
            });
        }
        ScrollArea::vertical().id_salt("rows").show(ui, |ui| {
            for id in ids {
                let t = self.data.get(id).unwrap().clone();
                ui.push_id(id, |ui| {
                    ui.horizontal(|ui| {
                        let mut done = t.done;
                        if ui.checkbox(&mut done, "").changed() {
                            self.data.toggle(id, now);
                        }
                        let color = [DIM, Color32::LIGHT_GREEN, Color32::GOLD, RED][t.priority];
                        let title = format!("{}{}", if t.parent != 0 { "↳ " } else { "" }, t.title);
                        if ui
                            .selectable_label(self.selected == id, RichText::new(title).size(16.))
                            .clicked()
                        {
                            self.select(id);
                        }
                        if t.priority > 0 {
                            ui.colored_label(color, PRIORITY[t.priority]);
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(26.);
                        if let Some(date) = t.due.or(t.start) {
                            ui.colored_label(
                                if date < now && !t.done { RED } else { DIM },
                                stamp(Some(date)),
                            );
                        }
                        if t.repeat > 0 {
                            ui.colored_label(BLUE, REPEAT[t.repeat]);
                        }
                        for tag in t.labels() {
                            ui.colored_label(BLUE, format!("#{tag}"));
                        }
                        if !t.checks.is_empty() {
                            ui.colored_label(
                                DIM,
                                format!(
                                    "{}/{}",
                                    t.checks.iter().filter(|x| x.0).count(),
                                    t.checks.len()
                                ),
                            );
                        }
                    });
                    ui.separator();
                });
            }
        });
    }
}
