use super::*;
impl App {
    pub(super) fn detail(&mut self, ui: &mut Ui, now: NaiveDateTime) {
        let id = self.selected;
        let Some(old) = self.data.get(id).cloned() else {
            return;
        };
        let mut jump = None;
        let lists = self.data.lists.clone();
        let depth = self.data.depth(id);
        if let Some(p) = self.data.get(old.parent) {
            if ui.link(format!("返回上级 · {}", p.title)).clicked() {
                jump = Some(p.id);
            }
        }
        ui.horizontal(|ui| {
            ui.heading(if old.note {
                "笔记详情"
            } else {
                "任务详情"
            });
            if old.note || old.abandoned {
                if ui
                    .button(if old.note {
                        "转换为任务"
                    } else {
                        "恢复任务"
                    })
                    .clicked()
                {
                    let t = self.data.edit(id);
                    t.note = false;
                    t.abandoned = false;
                }
            } else if ui
                .button(if old.done {
                    "重新打开"
                } else {
                    "标为完成"
                })
                .clicked()
            {
                self.data.toggle(id, now);
            }
            if ui.button(RichText::new("删除").color(RED)).clicked() {
                self.delete = id;
            }
        });
        let t = self.data.edit(id);
        let r = ui.add(
            TextEdit::singleline(&mut t.title)
                .font(TextStyle::Heading)
                .desired_width(f32::INFINITY),
        );
        if r.lost_focus() && t.title.trim().is_empty() {
            t.title = "未命名任务".into();
        }
        ui.horizontal(|ui| {
            ComboBox::from_id_salt("list")
                .selected_text(if t.list.is_empty() {
                    "收集箱"
                } else {
                    &t.list
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut t.list, String::new(), "收集箱");
                    for l in lists {
                        ui.selectable_value(&mut t.list, l.clone(), l);
                    }
                });
            ComboBox::from_id_salt("priority").show_index(ui, &mut t.priority, 4, |i| PRIORITY[i]);
        });
        ui.add(
            TextEdit::singleline(&mut t.tags)
                .hint_text("标签，用空格或逗号分隔")
                .desired_width(f32::INFINITY),
        );
        ui.add(
            TextEdit::multiline(&mut t.notes)
                .desired_rows(if t.note { 12 } else { 3 })
                .hint_text(if t.note {
                    "笔记正文"
                } else {
                    "任务描述与备注"
                })
                .desired_width(f32::INFINITY),
        );
        ui.separator();
        if t.note || t.abandoned {
            ui.colored_label(DIM, "笔记和已放弃的任务不触发提醒。");
        }
        ui.strong("日期与提醒");
        for (i, txt) in self.dates.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.label(["开始", "截止"][i]);
                ui.add(
                    TextEdit::singleline(txt)
                        .desired_width(162.)
                        .hint_text("YYYY-MM-DD HH:MM"),
                );
                if ui.small_button("今天").clicked() {
                    *txt = stamp(now.date().and_hms_opt([9, 18][i], 0, 0));
                }
                if ui.small_button("清除").clicked() {
                    txt.clear();
                }
            });
        }
        let [start, due] = self.dates.each_ref().map(|s| read_date(s));
        let valid = self
            .dates
            .iter()
            .all(|s| s.trim().is_empty() || read_date(s).is_some())
            && !matches!((start,due),(Some(a),Some(b)) if b<a);
        if valid {
            t.start = start;
            t.due = due;
        } else {
            ui.colored_label(RED, "时间未保存：请检查日期格式和先后顺序。");
        }
        if t.start.or(t.due).is_some() {
            ui.horizontal(|ui| {
                ComboBox::from_id_salt("repeat")
                    .show_index(ui, &mut t.repeat, REPEAT.len(), |i| REPEAT[i]);
                ComboBox::from_id_salt("alarm")
                    .selected_text(match t.alert {
                        None => "不提醒".into(),
                        Some(0) => "准时提醒".into(),
                        Some(m) => format!("提前 {m} 分钟"),
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut t.alert, None, "不提醒");
                        for m in [0, 5, 10, 15, 30, 60, 1440] {
                            ui.selectable_value(
                                &mut t.alert,
                                Some(m),
                                if m == 0 {
                                    "准时提醒".into()
                                } else {
                                    format!("提前 {m} 分钟")
                                },
                            );
                        }
                    });
            });
            ui.small("按开始时间提醒，未设开始时按截止时间。完成后生成下次任务。");
        } else {
            t.repeat = 0;
            t.alert = None;
            ui.small("设置时间后可选择重复与提醒。");
        }
        if (t.start, t.due, t.alert) != (old.start, old.due, old.alert) {
            t.notified = false;
        }
        ui.separator();
        ui.strong(format!(
            "检查事项   {}/{}",
            t.checks.iter().filter(|c| c.0).count(),
            t.checks.len()
        ));
        let mut remove = None;
        for (i, c) in t.checks.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.checkbox(&mut c.0, "");
                ui.add(TextEdit::singleline(&mut c.1).desired_width(ui.available_width() - 48.));
                if ui.small_button("×").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            t.checks.remove(i);
        }
        if input(ui, &mut self.check, "添加检查项") {
            t.checks.push((false, self.check.trim().into()));
            self.check.clear();
        }
        ui.separator();
        ui.strong(format!("子任务   ·   当前第 {depth} 层"));
        let mut toggle = None;
        for c in self.data.tasks.iter().filter(|t| t.parent == id) {
            ui.horizontal(|ui| {
                let mut done = c.done;
                if ui.checkbox(&mut done, "").changed() {
                    toggle = Some(c.id);
                }
                if ui.link(&c.title).clicked() {
                    jump = Some(c.id);
                }
            });
        }
        if let Some(cid) = toggle {
            self.data.toggle(cid, now);
        }
        if depth < 5 && input(ui, &mut self.child, "添加子任务") {
            self.data.add(Task {
                parent: id,
                list: self.data.get(id).unwrap().list.clone(),
                title: self.child.trim().into(),
                ..Default::default()
            });
            self.child.clear();
        }
        if let Some(j) = jump {
            self.select(j);
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        let now = Local::now().naive_local();
        ctx.request_repaint_after(std::time::Duration::from_secs(2));
        let before = self.data.clone();
        if !self.error.is_empty() {
            TopBottomPanel::top("error").show(ctx, |ui| {
                ui.colored_label(RED, &self.error);
            });
        }
        SidePanel::left("rail")
            .exact_width(44.)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(HOVER)
                    .inner_margin(Margin::symmetric(5, 14)),
            )
            .show(ctx, |ui| {
                let (logo, _) = ui.allocate_exact_size(vec2(34., 34.), Sense::hover());
                ui.painter()
                    .circle_filled(logo.center(), 14., Color32::from_rgb(65, 91, 137));
                ui.painter().text(
                    logo.center(),
                    Align2::CENTER_CENTER,
                    "T",
                    FontId::proportional(19.),
                    Color32::WHITE,
                );
                ui.add_space(6.);
                for v in [
                    View::All,
                    View::Calendar,
                    View::Matrix,
                    View::Today,
                    View::Week,
                    View::Inbox,
                    View::Done,
                ] {
                    let (r, res) = ui.allocate_exact_size(vec2(34., 34.), Sense::click());
                    let active = self.view == v;
                    if active || res.hovered() {
                        ui.painter().rect_filled(r, 7., Color32::from_gray(58));
                    }
                    icon(
                        ui.painter(),
                        r.center(),
                        &v,
                        if active { Color32::WHITE } else { DIM },
                    );
                    if res
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(v.name())
                        .clicked()
                    {
                        self.view = v;
                        self.select(0);
                    }
                }
            });
        let board = matches!(self.view, View::Calendar | View::Matrix);
        if !board {
            SidePanel::left("nav")
                .default_width(196.)
                .width_range(175.0..=245.)
                .frame(
                    Frame::new()
                        .fill(PAPER)
                        .inner_margin(Margin::symmetric(7, 15)),
                )
                .show(ctx, |ui| {
                    ScrollArea::vertical().show(ui, |ui| self.sidebar(ui, now.date()));
                });
        }
        if !board || self.data.get(self.selected).is_some() {
            SidePanel::right("edit")
                .default_width(393.)
                .width_range(355.0..=470.)
                .frame(panel([26, 26, 26]))
                .show(ctx, |ui| {
                    if board && ui.button("关闭详情").clicked() {
                        self.select(0);
                        return;
                    }
                    if self.data.get(self.selected).is_none() {
                        empty_detail(ui);
                        return;
                    }
                    ScrollArea::vertical()
                        .id_salt(self.selected)
                        .show(ui, |ui| self.detail(ui, now));
                });
        }
        CentralPanel::default()
            .frame(panel([26, 26, 26]))
            .show(ctx, |ui| self.center(ui, now));
        self.menu_windows(ctx);
        if let Some(t) = self.data.get(self.delete) {
            let id = t.id;
            Window::new("确认删除")
                .collapsible(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "删除“{}”及其子任务（共 {} 项）？此操作不可撤销。",
                        self.data.get(id).unwrap().title,
                        self.data.branch(id).len()
                    ));
                    ui.horizontal(|ui| {
                        if ui.button("取消").clicked() {
                            self.delete = 0;
                        }
                        if ui.button("确认删除").clicked() {
                            self.data.remove(id);
                            self.select(0);
                            self.delete = 0;
                        }
                    });
                });
        }
        if let Some(t) = self.data.tasks.iter().find(|t| t.ringing(now)).cloned() {
            if self.notice != t.id {
                ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(
                    UserAttentionType::Critical,
                ));
                self.notice = t.id;
            }
            Window::new("任务提醒")
                .collapsible(false)
                .anchor(Align2::CENTER_TOP, vec2(0., 30.))
                .show(ctx, |ui| {
                    ui.heading(t.title);
                    ui.label(stamp(t.start.or(t.due)));
                    if ui.button("知道了，查看任务").clicked() {
                        self.data.edit(t.id).notified = true;
                        self.select(t.id);
                        self.notice = 0;
                    }
                });
        }
        if self.dirty || self.data != before {
            match save(&self.db, &self.data) {
                Ok(()) => {
                    self.error.clear();
                    self.dirty = false;
                }
                Err(err) => {
                    self.error = format!("保存失败，正在重试：{err}");
                    self.dirty = true;
                }
            }
        }
    }
}
