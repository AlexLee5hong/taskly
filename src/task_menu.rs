use super::*;
use chrono::{Datelike, Duration};
use std::time::Instant;

#[derive(Default)]
pub(super) struct MenuState {
    list_filter: String,
    tag_filter: String,
    tags: BTreeSet<String>,
    child: String,
    search: String,
    date: String,
    minutes: u32,
    sticky: BTreeSet<Id>,
    focus: Option<(Id, Instant, Option<u64>)>,
}

impl Task {
    fn reschedule(&mut self, day: NaiveDate) {
        if let Some(base) = self.due.or(self.start) {
            let delta = day - base.date();
            self.start = self.start.map(|d| d + delta);
            self.due = self.due.map(|d| d + delta);
        } else {
            self.due = day.and_hms_opt(23, 59, 0);
        }
        self.notified = false;
    }
}

impl Data {
    fn attach_root(&mut self, parent: Id, child: Id) -> bool {
        if self.get(parent).is_none() || !self.get(child).is_some_and(|t| t.parent == 0) {
            return false;
        }
        let branch = self.branch(child);
        let depth = self.depth(parent);
        if branch.contains(&parent) || branch.iter().any(|&id| depth + self.depth(id) > 5) {
            return false;
        }
        self.edit(child).parent = parent;
        true
    }
    fn duplicate(&mut self, id: Id) -> Id {
        let mut map = std::collections::BTreeMap::new();
        for source in self.branch(id) {
            let mut copy = self.get(source).unwrap().clone();
            if source == id {
                copy.title.push_str("（副本）");
                copy.abandoned = false;
            } else {
                copy.parent = map[&copy.parent];
            }
            copy.done = false;
            copy.notified = false;
            copy.pinned = false;
            for item in &mut copy.checks {
                item.0 = false;
            }
            map.insert(source, self.add(copy));
        }
        map[&id]
    }
}

fn item(ui: &mut Ui, label: &str) -> bool {
    let clicked = ui.button(label).clicked();
    if clicked {
        ui.close_menu();
    }
    clicked
}
fn search(ui: &mut Ui, query: &mut String, hint: &str) {
    ui.set_min_width(185.);
    ui.add(
        TextEdit::singleline(query)
            .desired_width(185.)
            .hint_text(hint),
    );
    ui.separator();
}

impl App {
    pub(super) fn task_menu(&mut self, response: Response, id: Id, now: NaiveDateTime) {
        if response.secondary_clicked() {
            let t = self.data.get(id).unwrap();
            let m = &mut self.menu;
            m.tags = t.labels().map(String::from).collect();
            m.tag_filter.clear();
            m.list_filter.clear();
            m.child.clear();
            m.search.clear();
            m.date = t.due.or(t.start).unwrap_or(now).date().to_string();
            m.minutes = t.focus_minutes.max(1);
            if t.focus_minutes == 0 {
                m.minutes = 25;
            }
        }
        response.context_menu(|ui| {
            let t = self.data.get(id).unwrap().clone();
            ui.set_min_width(174.);
            ui.spacing_mut().item_spacing = vec2(4., 2.);
            ui.spacing_mut().interact_size.y = 24.;
            ui.spacing_mut().button_padding = vec2(7., 3.);
            ui.label(RichText::new("日期").small().color(DIM));
            ui.horizontal(|ui| {
                let today = now.date();
                for (name, offset) in [
                    ("今天", 0),
                    ("明天", 1),
                    ("下周", 8 - i64::from(today.weekday().number_from_monday())),
                ] {
                    if item(ui, name) {
                        self.set_day(id, Some(today + Duration::days(offset)));
                    }
                }
                ui.menu_button("更多", |ui| {
                    ui.label("日期  YYYY-MM-DD");
                    ui.add(TextEdit::singleline(&mut self.menu.date).desired_width(150.));
                    let day = NaiveDate::parse_from_str(self.menu.date.trim(), "%Y-%m-%d")
                        .ok()
                        .filter(|d| (1900..=9900).contains(&d.year()));
                    if ui
                        .add_enabled(day.is_some(), Button::new("应用日期"))
                        .clicked()
                    {
                        self.set_day(id, day);
                        ui.close_menu();
                    }
                    if item(ui, "清除日期、重复与提醒") {
                        self.set_day(id, None);
                    }
                });
            });
            ui.label(RichText::new("优先级").small().color(DIM));
            ui.horizontal(|ui| {
                for (i, color) in [(3, RED), (2, Color32::GOLD), (1, BLUE), (0, DIM)] {
                    let (r, res) = ui.allocate_exact_size(vec2(40., 24.), Sense::click());
                    let p = ui.painter();
                    if t.priority == i || res.hovered() {
                        p.rect_filled(r, 4., ACTIVE);
                    }
                    let c = r.center();
                    let s = Stroke::new(1.4_f32, color);
                    p.line_segment([c + vec2(-5., -6.), c + vec2(-5., 7.)], s);
                    p.add(Shape::convex_polygon(
                        vec![
                            c + vec2(-5., -6.),
                            c + vec2(6., -6.),
                            c + vec2(6., 1.),
                            c + vec2(-5., 1.),
                        ],
                        if i == 0 { Color32::TRANSPARENT } else { color },
                        s,
                    ));
                    if res.on_hover_text(PRIORITY[i]).clicked() {
                        self.data.edit(id).priority = i;
                        ui.close_menu();
                    }
                }
            });
            ui.separator();
            ui.add_enabled_ui(self.data.depth(id) < 5, |ui| {
                ui.menu_button("＋  添加子任务", |ui| {
                    ui.set_min_width(205.);
                    if input(ui, &mut self.menu.child, "子任务名称") {
                        self.data.add(Task {
                            parent: id,
                            list: t.list.clone(),
                            title: self.menu.child.trim().into(),
                            ..Default::default()
                        });
                        self.select(id);
                        ui.close_menu();
                    }
                });
                ui.menu_button("↳  关联子任务", |ui| {
                    search(ui, &mut self.menu.search, "搜索未完成的顶层任务");
                    let mut target = None;
                    ScrollArea::vertical().max_height(210.).show(ui, |ui| {
                        let mut found = false;
                        for other in self.data.tasks.iter().filter(|o| {
                            o.id != id
                                && o.parent == 0
                                && !o.done
                                && !o.note
                                && !o.abandoned
                                && o.title.contains(self.menu.search.trim())
                        }) {
                            let branch = self.data.branch(other.id);
                            if branch.contains(&id)
                                || branch
                                    .iter()
                                    .any(|&x| self.data.depth(id) + self.data.depth(x) > 5)
                            {
                                continue;
                            }
                            found = true;
                            if ui.add(Button::new(&other.title).truncate()).clicked() {
                                target = Some(other.id);
                            }
                        }
                        if !found {
                            ui.weak("没有可关联的任务");
                        }
                    });
                    if let Some(child) = target {
                        if self.data.attach_root(id, child) {
                            self.select(id);
                            ui.close_menu();
                        }
                    }
                });
            });
            if t.parent != 0 && item(ui, "解除父子关联") {
                self.data.edit(id).parent = 0;
            }
            if item(
                ui,
                if t.pinned {
                    "↑  取消置顶"
                } else {
                    "↑  置顶"
                },
            ) {
                self.data.edit(id).pinned = !t.pinned;
            }
            if !t.note
                && item(
                    ui,
                    if t.abandoned {
                        "恢复任务"
                    } else {
                        "×  放弃"
                    },
                )
            {
                self.data.edit(id).abandoned = !t.abandoned;
            }
            ui.menu_button("移动到", |ui| {
                search(ui, &mut self.menu.list_filter, "搜索清单");
                ScrollArea::vertical().max_height(220.).show(ui, |ui| {
                    for list in std::iter::once(String::new()).chain(self.data.lists.clone()) {
                        let name = if list.is_empty() { "收集箱" } else { &list };
                        if name.contains(self.menu.list_filter.trim())
                            && ui.selectable_label(t.list == list, name).clicked()
                        {
                            for member in self.data.branch(id) {
                                self.data.edit(member).list = list.clone();
                            }
                            ui.close_menu();
                        }
                    }
                });
            });
            ui.menu_button("#  标签", |ui| self.tag_menu(ui, id));
            ui.separator();
            ui.menu_button("开始专注", |ui| {
                if item(ui, "开始番茄计时 · 25 分钟") {
                    self.menu.focus = Some((id, Instant::now(), Some(1500)));
                }
                if item(ui, "开始正计时") {
                    self.menu.focus = Some((id, Instant::now(), None));
                }
                ui.separator();
                ui.label("预估时长（分钟）");
                ui.add(DragValue::new(&mut self.menu.minutes).range(1..=1440));
                if item(ui, "保存预估时长") {
                    self.data.edit(id).focus_minutes = self.menu.minutes;
                }
                if item(ui, "按此时长倒计时") {
                    self.menu.focus =
                        Some((id, Instant::now(), Some(u64::from(self.menu.minutes) * 60)));
                }
            });
            ui.separator();
            if item(ui, "创建副本") {
                let new = self.data.duplicate(id);
                self.select(new);
            }
            if item(ui, "复制链接") {
                ui.ctx().copy_text(format!("taskly://task/{id}"));
            }
            if item(ui, "打开便签") {
                self.menu.sticky.insert(id);
            }
            if !t.abandoned
                && item(
                    ui,
                    if t.note {
                        "转换为任务"
                    } else {
                        "转换为笔记"
                    },
                )
            {
                self.data.edit(id).note = !t.note;
                self.select(id);
            }
            if ui.button(RichText::new("删除").color(RED)).clicked() {
                self.delete = id;
                ui.close_menu();
            }
        });
    }
    fn set_day(&mut self, id: Id, day: Option<NaiveDate>) {
        let t = self.data.edit(id);
        if let Some(day) = day {
            t.reschedule(day);
        } else {
            t.start = None;
            t.due = None;
            t.repeat = 0;
            t.alert = None;
            t.notified = false;
        }
        if self.selected == id {
            self.dates = [stamp(t.start), stamp(t.due)];
        }
    }
    fn tag_menu(&mut self, ui: &mut Ui, id: Id) {
        let m = &mut self.menu;
        search(ui, &mut m.tag_filter, "搜索或输入新标签");
        let q = m.tag_filter.trim().trim_start_matches('#');
        let mut tags: BTreeSet<_> = self
            .data
            .tasks
            .iter()
            .flat_map(|t| t.labels().map(String::from))
            .collect();
        tags.extend(m.tags.iter().cloned());
        if !q.is_empty() && !tags.contains(q) && ui.button(format!("＋ 新建 {q}")).clicked() {
            m.tags.insert(q.into());
            m.tag_filter.clear();
        }
        ScrollArea::vertical().max_height(185.).show(ui, |ui| {
            for tag in tags
                .into_iter()
                .filter(|s| s.contains(m.tag_filter.trim().trim_start_matches('#')))
            {
                let mut on = m.tags.contains(&tag);
                if ui.checkbox(&mut on, &tag).changed() {
                    if on {
                        m.tags.insert(tag);
                    } else {
                        m.tags.remove(&tag);
                    }
                }
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            if ui
                .add(Button::new("保存").fill(Color32::from_rgb(62, 96, 201)))
                .clicked()
            {
                self.data.edit(id).tags = m.tags.iter().cloned().collect::<Vec<_>>().join(" ");
                ui.close_menu();
            }
            item(ui, "取消");
        });
    }
    pub(super) fn menu_windows(&mut self, ctx: &Context) {
        for id in self.menu.sticky.clone() {
            let mut open = self.data.get(id).is_some();
            if open {
                let t = self.data.edit(id);
                Window::new(&t.title)
                    .id(egui_id(id))
                    .open(&mut open)
                    .default_width(260.)
                    .show(ctx, |ui| {
                        ui.add(
                            TextEdit::multiline(&mut t.notes)
                                .hint_text("便签内容")
                                .desired_width(f32::INFINITY)
                                .desired_rows(6),
                        );
                    });
            }
            if !open {
                self.menu.sticky.remove(&id);
            }
        }
        if let Some((id, start, limit)) = self.menu.focus {
            let Some(t) = self.data.get(id) else {
                self.menu.focus = None;
                return;
            };
            let elapsed = start.elapsed().as_secs();
            let seconds = limit.map_or(elapsed, |n| n.saturating_sub(elapsed));
            let finished = limit.is_some() && seconds == 0;
            if !finished {
                ctx.request_repaint_after(std::time::Duration::from_secs(1));
            }
            Window::new("专注").collapsible(false).show(ctx, |ui| {
                ui.label(&t.title);
                ui.heading(if finished {
                    "专注完成".into()
                } else {
                    format!("{:02}:{:02}", seconds / 60, seconds % 60)
                });
                if ui.button("结束").clicked() {
                    self.menu.focus = None;
                }
            });
        }
    }
}
fn egui_id(id: Id) -> eframe::egui::Id {
    eframe::egui::Id::new(("sticky", id))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn attach_copy_remove_unordered_tree() {
        let mut d = Data::default();
        let child = d.add(Task::default());
        let parent = d.add(Task::default());
        assert!(d.attach_root(parent, child));
        assert!(!d.attach_root(child, parent));
        let copy = d.duplicate(parent);
        d.remove(parent);
        assert_eq!(d.tasks.len(), 2);
        assert_eq!(d.branch(copy).len(), 2);
    }
    #[test]
    fn move_dates_preserves_span_and_legacy_defaults() {
        let mut json = serde_json::to_value(Task::default()).unwrap();
        for key in ["pinned", "note", "abandoned", "focus_minutes"] {
            json.as_object_mut().unwrap().remove(key);
        }
        let mut t: Task = serde_json::from_value(json).unwrap();
        assert!(!t.note && !t.abandoned && !t.pinned);
        t.start = read_date("2026-12-01 08:00");
        t.due = read_date("2026-12-02 10:30");
        t.reschedule(NaiveDate::from_ymd_opt(2026, 12, 10).unwrap());
        assert_eq!(stamp(t.start), "2026-12-09 08:00");
        assert_eq!(stamp(t.due), "2026-12-10 10:30");
    }
    #[test]
    fn right_click_second_row_applies_today_only_to_target() {
        let path = std::env::temp_dir().join(format!("taskly-menu-{}.json", std::process::id()));
        let (db, mut data) = open(&path).unwrap();
        let a = data.add(Task::default());
        let b = data.add(Task::default());
        let mut app = App::new(db, data);
        app.select(a);
        let ctx = Context::default();
        configure(&ctx);
        let now = Local::now().naive_local();
        let mut frame = |events| {
            ctx.run(
                RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 700.))),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| app.rows(ui, vec![a, b], now));
                },
            )
        };
        let click = |pos, button| {
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
                Event::PointerButton {
                    pos,
                    button,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                },
            ]
        };
        frame(vec![]);
        frame(click(pos2(100., 68.), PointerButton::Secondary));
        frame(vec![]);
        let out = frame(vec![]);
        let today = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == "今天" => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .expect("右键菜单应出现今天按钮");
        frame(vec![Event::PointerMoved(today)]);
        frame(click(today, PointerButton::Primary));
        assert!(app.data.get(a).unwrap().due.is_none());
        assert_eq!(app.data.get(b).unwrap().due.unwrap().date(), now.date());
        drop(app);
        std::fs::remove_file(path.with_extension("lock")).unwrap();
    }
}
