use super::*;
use chrono::{Datelike, Duration};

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
        self.snooze = None;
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
            copy.done_at = None;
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

fn subtask_lines(data: &Data, parent: Id, depth: usize, out: &mut String) {
    if depth >= 5 {
        return;
    }
    for child in data.tasks.iter().filter(|t| t.parent == parent) {
        out.push_str(&"  ".repeat(depth));
        out.push_str(if child.done { "- [x] " } else { "- [ ] " });
        out.push_str(child.title.trim());
        out.push('\n');
        subtask_lines(data, child.id, depth + 1, out);
    }
}

/// 拼出发给 WorkBuddy 的任务文本：标题在最前，随后是日期、优先级、清单、标签、
/// 子任务树和图文描述（图片附本地路径，WorkBuddy 可直接读取）。
fn workbuddy_prompt(data: &Data, id: Id, pictures_dir: &std::path::Path) -> String {
    let Some(t) = data.get(id) else {
        return String::new();
    };
    let fmt = |d: NaiveDateTime| {
        d.format(if t.all_day {
            "%Y-%m-%d"
        } else {
            "%Y-%m-%d %H:%M"
        })
        .to_string()
    };
    let mut out = String::from("请帮我处理以下任务：\n\n");
    let title = t.title.trim();
    out.push_str(if title.is_empty() {
        "（未命名任务）"
    } else {
        title
    });
    out.push_str("\n\n任务信息：\n");
    if let Some(s) = t.start {
        out.push_str(&format!("- 开始时间：{}\n", fmt(s)));
    }
    if let Some(d) = t.due {
        out.push_str(&format!("- 截止时间：{}\n", fmt(d)));
    }
    if t.priority > 0 {
        out.push_str(&format!("- 优先级：{}\n", PRIORITY[t.priority.min(3)]));
    }
    if !t.list.is_empty() {
        out.push_str(&format!("- 清单：{}\n", t.list));
    }
    let tags: Vec<_> = t.labels().map(|s| format!("#{s}")).collect();
    if !tags.is_empty() {
        out.push_str(&format!("- 标签：{}\n", tags.join(" ")));
    }
    out.push_str(&format!("- 来源：Taskly taskly://task/{id}\n"));

    let mut subs = String::new();
    subtask_lines(data, id, 0, &mut subs);
    if !subs.is_empty() {
        out.push_str("\n子任务：\n");
        out.push_str(&subs);
    }

    let mut description = t.notes.trim().to_string();
    for (key, tail) in &t.pictures {
        if !description.is_empty() {
            description.push('\n');
        }
        description.push_str(&format!(
            "[图片：{}]\n",
            pictures_dir.join(format!("{key}.png")).display()
        ));
        description.push_str(tail.trim());
    }
    let description = description.trim();
    if !description.is_empty() {
        out.push_str("\n描述：\n");
        out.push_str(description);
        out.push('\n');
    }
    out
}

#[cfg(windows)]
fn open_workbuddy() -> bool {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let verb: Vec<u16> = "open\0".encode_utf16().collect();
    let url: Vec<u16> = "workbuddy://home\0".encode_utf16().collect();
    // SAFETY: 两个字符串都以 NUL 结尾，并在调用期间存活；无额外参数。
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            url.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    result as isize > 32
}

#[cfg(not(windows))]
fn open_workbuddy() -> bool {
    std::process::Command::new("xdg-open")
        .arg("workbuddy://home")
        .spawn()
        .is_ok()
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
        let mut start: Option<(focus::Mode, Option<u32>)> = None;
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
            ui.label(RichText::new("日期").small().color(dim(ui)));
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
            ui.label(RichText::new("优先级").small().color(dim(ui)));
            if let Some(p) = priority_flags(ui, t.priority) {
                self.data.edit(id).priority = p;
                ui.close_menu();
            }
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
                if item(ui, "番茄专注 · 25 分钟") {
                    start = Some((focus::Mode::Pomodoro, None));
                }
                if item(ui, "正计时") {
                    start = Some((focus::Mode::Stopwatch, None));
                }
                ui.separator();
                ui.label("预估时长（分钟）");
                ui.add(DragValue::new(&mut self.menu.minutes).range(1..=1440));
                if item(ui, "保存预估时长") {
                    self.data.edit(id).focus_minutes = self.menu.minutes;
                }
                if item(ui, "按此时长番茄专注") {
                    start = Some((focus::Mode::Pomodoro, Some(self.menu.minutes)));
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
            if item(ui, "发送到 WorkBuddy") {
                self.send_to_workbuddy(id);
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
            if ui
                .button(RichText::new("删除").color(ui.visuals().error_fg_color))
                .clicked()
            {
                self.delete = id;
                ui.close_menu();
            }
        });
        if let Some((mode, minutes)) = start {
            self.start_focus(id, mode, minutes);
        }
    }
    /// 复制任务内容后打开 WorkBuddy：WorkBuddy 没有公开的「新建任务」接口，
    /// 只能先备好剪贴板，用户到输入框按 Ctrl+V 即可发送。
    fn send_to_workbuddy(&mut self, id: Id) {
        let dir = self.db.path.with_file_name("pictures");
        let prompt = workbuddy_prompt(&self.data, id, &dir);
        if prompt.is_empty() {
            return;
        }
        match arboard::Clipboard::new().and_then(|mut cb| cb.set_text(prompt)) {
            Ok(()) if open_workbuddy() => {
                self.toast = Some((
                    "任务内容已复制到剪贴板，在 WorkBuddy 中按 Ctrl+V 发送".into(),
                    std::time::Instant::now(),
                ));
            }
            Ok(()) => {
                self.error =
                    "已复制任务内容，但未能打开 WorkBuddy，请确认已安装 WorkBuddy".into();
            }
            Err(err) => {
                self.error = format!("复制任务内容失败：{err}");
            }
        }
    }
    fn set_day(&mut self, id: Id, day: Option<NaiveDate>) {
        let t = self.data.edit(id);
        if let Some(day) = day {
            t.reschedule(day);
        } else {
            schedule::clear(t);
        }
        if self.selected == id {
            self.picker = None;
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
            if ui.add(primary(ui, RichText::new("保存"))).clicked() {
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
                        ScrollArea::vertical().max_height(480.).show(ui, |ui| {
                            rich_notes::editor(ui, t, &self.db);
                        });
                    });
            }
            if !open {
                self.menu.sticky.remove(&id);
            }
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
    fn workbuddy_prompt_includes_task_context_and_subtasks() {
        let mut d = Data::default();
        let root = d.add(Task {
            title: "准备 Q4 复盘".into(),
            notes: "包含收入与利润".into(),
            tags: "#工作，汇报".into(),
            priority: 2,
            list: "工作".into(),
            start: Some(read_date("2026-12-17 09:00").unwrap()),
            due: Some(read_date("2026-12-17 18:00").unwrap()),
            pictures: vec![(42, "图表见截图".into())],
            ..Default::default()
        });
        let a = d.add(Task {
            parent: root,
            title: "整理数据".into(),
            ..Default::default()
        });
        d.add(Task {
            parent: a,
            title: "导出表格".into(),
            done: true,
            ..Default::default()
        });
        d.add(Task {
            parent: root,
            title: "做 PPT".into(),
            ..Default::default()
        });
        let text = workbuddy_prompt(&d, root, std::path::Path::new(r"C:\Taskly\pictures"));
        assert!(text.starts_with("请帮我处理以下任务：\n\n准备 Q4 复盘\n"));
        assert!(text.contains("- 开始时间：2026-12-17 09:00\n"));
        assert!(text.contains("- 截止时间：2026-12-17 18:00\n"));
        assert!(text.contains("- 优先级：中\n"));
        assert!(text.contains("- 清单：工作\n"));
        assert!(text.contains("- 标签：#工作 #汇报\n"));
        assert!(text.contains(&format!("- 来源：Taskly taskly://task/{root}\n")));
        assert!(text.contains("子任务：\n- [ ] 整理数据\n  - [x] 导出表格\n- [ ] 做 PPT\n"));
        assert!(text.contains("描述：\n包含收入与利润\n[图片：C:\\Taskly\\pictures\\42.png]\n图表见截图\n"));
    }

    #[test]
    fn workbuddy_prompt_omits_missing_fields() {
        let mut d = Data::default();
        let id = d.add(Task {
            title: "整理资料".into(),
            all_day: true,
            due: Some(read_date("2026-12-20 23:59").unwrap()),
            ..Default::default()
        });
        let text = workbuddy_prompt(&d, id, std::path::Path::new("pictures"));
        assert!(text.contains("- 截止时间：2026-12-20\n"));
        assert!(!text.contains("开始时间"));
        assert!(!text.contains("优先级"));
        assert!(!text.contains("清单"));
        assert!(!text.contains("标签"));
        assert!(!text.contains("子任务"));
        assert!(!text.contains("描述"));
        assert_eq!(
            workbuddy_prompt(&d, 999, std::path::Path::new("pictures")),
            ""
        );
    }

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
                    CentralPanel::default()
                        .show(ctx, |ui| app.rows(ui, vec![a, b], now, RowMode::Plain));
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
