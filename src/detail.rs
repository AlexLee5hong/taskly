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
        ui.horizontal(|ui| {
            ui.set_min_height(30.);
            ui.spacing_mut().item_spacing.x = 9.;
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
            } else {
                let mut done = old.done;
                if ui
                    .checkbox(&mut done, "")
                    .on_hover_text(if old.done {
                        "重新打开"
                    } else {
                        "标为完成"
                    })
                    .changed()
                {
                    self.data.toggle(id, now);
                    self.picker = None;
                }
            }
            ui.separator();
            schedule::editor(ui, self.data.edit(id), &mut self.picker, now);
        });
        ui.separator();
        ui.add_space(6.);
        if let Some(p) = self.data.get(old.parent) {
            if ui.link(format!("返回上级 · {}", p.title)).clicked() {
                jump = Some(p.id);
            }
        }
        let t = self.data.edit(id);
        let title = ui.add(
            TextEdit::singleline(&mut t.title)
                .font(TextStyle::Heading)
                .desired_width(f32::INFINITY)
                .hint_text("任务标题"),
        );
        // 标题不允许留空：失焦时若被清空，回退到进入详情页时的原标题。
        if title.lost_focus() && t.title.trim().is_empty() {
            t.title = old.title.clone();
        }
        rich_notes::editor(ui, t, &self.db);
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
        ui.separator();
        let t = self.data.edit(id);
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
            ui.separator();
            ui.label(RichText::new("优先级").small().color(dim(ui)));
            if let Some(p) = priority_flags(ui, t.priority) {
                t.priority = p;
            }
            ui.label(RichText::new(PRIORITY[t.priority]).small().color(dim(ui)));
        });
        ui.add(
            TextEdit::singleline(&mut t.tags)
                .hint_text("标签，用空格或逗号分隔")
                .desired_width(f32::INFINITY),
        );
        if t.note || t.abandoned {
            ui.colored_label(dim(ui), "笔记和已放弃的任务不触发提醒。");
        }
        if let Some(j) = jump {
            self.select(j);
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        #[cfg(windows)]
        self.ensure_startup_maximized(ctx);
        rich_notes::begin_frame(ctx);
        let now = Local::now().naive_local();
        ctx.request_repaint_after(std::time::Duration::from_secs(2));
        let style = ctx.style();
        let colors = &style.visuals;
        if !self.modal_open() {
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Comma)) {
                self.open_settings(ctx);
            } else if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K)) {
                self.search.toggle();
            } else if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
                self.search.open_now();
            }
        }
        let before = self.data.clone();
        // 专注计时在整页之外也要继续推进：回到列表干活时番茄照样跑完、照样落记录。
        self.focus.tick(&mut self.data, ctx, now);
        if !self.error.is_empty() {
            TopBottomPanel::top("error").show(ctx, |ui| {
                ui.colored_label(colors.error_fg_color, &self.error);
            });
        }
        SidePanel::left("rail")
            .exact_width(44.)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(colors.faint_bg_color)
                    .inner_margin(Margin::symmetric(5, 14)),
            )
            .show(ctx, |ui| {
                self.profile_button(ui);
                ui.add_space(6.);
                let (r, res) = ui.allocate_exact_size(vec2(34., 34.), Sense::click());
                if self.search.is_open() || res.hovered() {
                    ui.painter().rect_filled(r, 7., colors.selection.bg_fill);
                }
                magnifier(
                    ui.painter(),
                    r.center(),
                    if self.search.is_open() {
                        ink(ui)
                    } else {
                        dim(ui)
                    },
                );
                if res
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("搜索  Ctrl+K")
                    .clicked()
                {
                    self.search.open_now();
                }
                for v in [
                    View::Inbox,
                    View::Calendar,
                    View::Matrix,
                    View::Focus,
                    View::Stats,
                ] {
                    let (r, res) = ui.allocate_exact_size(vec2(34., 34.), Sense::click());
                    let active = self.view == v;
                    if active || res.hovered() {
                        ui.painter().rect_filled(r, 7., colors.selection.bg_fill);
                    }
                    icon(ui, r.center(), &v, if active { ink(ui) } else { dim(ui) });
                    if res
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(v.name())
                        .clicked()
                    {
                        self.view = v;
                        self.select(0);
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                    self.settings_button(ui);
                    self.skin_button(ui);
                    // 计时进行中，进度环固定在皮肤按钮上方。
                    if !self.focus.idle() {
                        let (mins, frac, accent, hint) = self.focus.chip(ui);
                        let (r, res) = ui.allocate_exact_size(vec2(34., 34.), Sense::click());
                        if self.view == View::Focus || res.hovered() {
                            ui.painter().rect_filled(r, 7., colors.selection.bg_fill);
                        }
                        let c = r.center();
                        let rad = 11.5;
                        let p = ui.painter();
                        p.circle_stroke(c, rad, Stroke::new(2_f32, line_color(ui)));
                        if frac > 0.001 {
                            let n = ((frac * 60.).ceil() as usize).max(2);
                            let pts: Vec<Pos2> = (0..=n)
                                .map(|i| {
                                    let a = -std::f32::consts::FRAC_PI_2
                                        + frac * std::f32::consts::TAU * i as f32 / n as f32;
                                    c + vec2(a.cos(), a.sin()) * rad
                                })
                                .collect();
                            p.add(Shape::line(pts, Stroke::new(2.2_f32, accent)));
                        }
                        p.text(
                            c,
                            Align2::CENTER_CENTER,
                            mins.to_string(),
                            FontId::proportional(10.5),
                            ink(ui),
                        );
                        if res
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(hint)
                            .clicked()
                        {
                            self.view = View::Focus;
                        }
                    }
                });
            });
        // 日历、四象限、番茄专注和统计都是整页视图：收起导航栏，把宽度让给内容。
        let full = matches!(
            self.view,
            View::Calendar | View::Matrix | View::Focus | View::Stats
        );
        if !full {
            SidePanel::left("nav")
                .default_width(196.)
                .width_range(175.0..=245.)
                .frame(
                    Frame::new()
                        .fill(colors.window_fill)
                        .inner_margin(Margin::symmetric(7, 15)),
                )
                .show(ctx, |ui| {
                    ScrollArea::vertical().show(ui, |ui| self.sidebar(ui, now.date()));
                });
        }
        // 专注和统计自己占满整个宽度，不弹详情面板；日历时只有选中任务才展开。
        let detail = match self.view {
            View::Focus | View::Stats => false,
            View::Calendar | View::Matrix => self.data.get(self.selected).is_some(),
            _ => true,
        };
        if detail {
            SidePanel::right("edit")
                .default_width(393.)
                .width_range(355.0..=470.)
                .frame(Frame::new().fill(colors.panel_fill).inner_margin(16))
                .show(ctx, |ui| {
                    if matches!(self.view, View::Calendar | View::Matrix)
                        && ui.button("关闭详情").clicked()
                    {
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
            .frame(Frame::new().fill(colors.panel_fill).inner_margin(16))
            .show(ctx, |ui| self.center(ui, now));
        self.menu_windows(ctx);
        self.search_window(ctx);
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
        self.settings_window(ctx);
        self.skin_window(ctx);
        if let Some((msg, at)) = &self.toast {
            if at.elapsed() > std::time::Duration::from_secs(6) {
                self.toast = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
                Area::new(eframe::egui::Id::new("taskly-toast"))
                    .anchor(Align2::CENTER_BOTTOM, vec2(0., -28.))
                    .order(Order::Foreground)
                    .interactable(false)
                    .show(ctx, |ui| {
                        Frame::new()
                            .fill(colors.window_fill)
                            .stroke(colors.window_stroke)
                            .corner_radius(7.)
                            .inner_margin(Margin::symmetric(14, 9))
                            .show(ui, |ui| {
                                ui.colored_label(ink(ui), msg.as_str());
                            });
                    });
            }
        }
        #[cfg(windows)]
        let desktop_active = self.desktop_alerts(ctx, self.data != before);
        #[cfg(not(windows))]
        let desktop_active = false;
        if let Some(t) = (!desktop_active)
            .then(|| self.data.tasks.iter().find(|t| t.ringing(now)).cloned())
            .flatten()
        {
            if self.notice != t.id
                || (t.persistent && self.attention_at.is_some_and(|at| now >= at))
            {
                self.attention_at = Some(now + chrono::Duration::minutes(5));
                ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(
                    UserAttentionType::Critical,
                ));
                self.notice = t.id;
            }
            Window::new("任务提醒")
                .collapsible(false)
                .anchor(Align2::CENTER_TOP, vec2(0., 30.))
                .show(ctx, |ui| {
                    ui.heading(&t.title);
                    ui.label(schedule::summary(&t));
                    if t.persistent && ui.button("5 分钟后再提醒").clicked() {
                        self.data.edit(t.id).snooze = Some(now + chrono::Duration::minutes(5));
                        self.notice = 0;
                    }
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
