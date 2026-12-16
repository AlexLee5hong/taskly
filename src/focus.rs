use super::*;
use chrono::Duration;
use std::collections::BTreeMap;
use std::time::Instant;

/// 专注页的计时模式：番茄（倒计时）或正计时。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Mode {
    #[default]
    Pomodoro,
    Stopwatch,
}
/// 番茄节奏的两个阶段：专注与休息。休息只倒计时，不落专注记录。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Phase {
    #[default]
    Focus,
    Rest,
}
/// 读记录列表时用的一行，先把任务标题查好，避免渲染时再借用数据。
struct Record {
    id: Id,
    task: Id,
    start: NaiveDateTime,
    secs: u32,
    pomodoro: bool,
    complete: bool,
    title: String,
}
/// 专注页底部的操作。
#[derive(Clone, Copy, PartialEq)]
enum Op {
    Begin,
    Pause,
    Resume,
    Stop,
    SkipRest,
}

pub(super) struct Timer {
    mode: Mode,
    phase: Phase,
    /// 当前阶段已累计的秒数；暂停时把刚才那一段运行时间折进来。
    base: u32,
    /// 本段开始计时的时刻；暂停或处于空闲时为 None。
    started: Option<Instant>,
    /// 当前阶段目标秒数；正计时为 0，表示不限时。
    target: u32,
    /// 关联任务，0 表示未关联。
    task: Id,
    /// 本次连续完成的番茄数，决定什么时候进入长休息。
    round: u32,
    /// 番茄从零点开始的真实时刻，专注记录用它当开始时间。
    began: Option<NaiveDateTime>,
    /// 关联任务下拉框里的搜索词。
    picker: String,
}
impl Default for Timer {
    fn default() -> Self {
        Self {
            mode: Mode::Pomodoro,
            phase: Phase::Focus,
            base: 0,
            started: None,
            target: FocusSettings::default().focus * 60,
            task: 0,
            round: 0,
            began: None,
            picker: String::new(),
        }
    }
}
impl Timer {
    fn elapsed(&self) -> u32 {
        let delta = self.started.map_or(0, |s| s.elapsed().as_secs());
        (u64::from(self.base) + delta).min(u64::from(u32::MAX)) as u32
    }
    fn running(&self) -> bool {
        self.started.is_some()
    }
    /// 空闲：没在跑，也还没有攒下时间。
    pub(super) fn idle(&self) -> bool {
        self.started.is_none() && self.base == 0
    }
    /// 番茄跟随主题，正计时与休息仍用独立状态色。
    fn accent(&self, ui: &Ui) -> Color32 {
        match (self.mode, self.phase) {
            (Mode::Stopwatch, _) => ui.visuals().warn_fg_color,
            (_, Phase::Rest) => priority_colors(ui)[0],
            _ => accent(ui),
        }
    }
    /// 图标栏底部的小圆环：剩余分钟、进度、颜色与悬停提示。
    pub(super) fn chip(&self, ui: &Ui) -> (u32, f32, Color32, String) {
        let phase = match (self.phase, self.mode) {
            (Phase::Rest, _) => "休息",
            (_, Mode::Pomodoro) => "番茄",
            _ => "正计时",
        };
        let secs = self.display();
        (
            secs.div_ceil(60),
            self.progress(),
            self.accent(ui),
            format!("{phase} {}\n点击打开番茄专注", mmss(secs)),
        )
    }
    /// 圆环进度：番茄按目标完成度，正计时按最近一分钟循环。
    fn progress(&self) -> f32 {
        if self.target == 0 {
            (self.elapsed() % 60) as f32 / 60.
        } else {
            (self.elapsed() as f32 / self.target as f32).clamp(0., 1.)
        }
    }
    /// 圆环中间的大字：番茄 / 休息看剩余，正计时看已用。
    fn display(&self) -> u32 {
        if self.mode == Mode::Pomodoro || self.phase == Phase::Rest {
            self.target.saturating_sub(self.elapsed())
        } else {
            self.elapsed()
        }
    }
    /// 切换模式或复位：清掉计时状态，保留关联任务。
    fn enter(&mut self, mode: Mode, settings: &FocusSettings) {
        self.mode = mode;
        self.phase = Phase::Focus;
        self.base = 0;
        self.started = None;
        self.began = None;
        self.round = 0;
        self.target = if mode == Mode::Pomodoro {
            settings.focus.max(1) * 60
        } else {
            0
        };
    }
    /// 设置改动后在空闲时同步下一轮的目标时长。
    fn sync(&mut self, settings: &FocusSettings) {
        if self.idle() && self.phase == Phase::Focus {
            self.target = if self.mode == Mode::Pomodoro {
                settings.focus.max(1) * 60
            } else {
                0
            };
        }
    }
    fn begin(&mut self, now: NaiveDateTime) {
        if self.started.is_none() {
            self.began = Some(now);
            self.started = Some(Instant::now());
        }
    }
    fn pause(&mut self) {
        if let Some(s) = self.started.take() {
            self.base =
                (u64::from(self.base) + s.elapsed().as_secs()).min(u64::from(u32::MAX)) as u32;
        }
    }
    fn resume(&mut self, now: NaiveDateTime) {
        if self.started.is_none() {
            self.began.get_or_insert(now);
            self.started = Some(Instant::now());
        }
    }
    fn skip_rest(&mut self, settings: &FocusSettings) {
        self.phase = Phase::Focus;
        self.base = 0;
        self.started = None;
        self.began = None;
        self.target = if self.mode == Mode::Pomodoro {
            settings.focus.max(1) * 60
        } else {
            0
        };
    }
    fn stop(&mut self, data: &mut Data, now: NaiveDateTime) {
        self.pause();
        self.record(data, now, false);
        self.enter(self.mode, &data.focus);
    }
    /// 落一条专注记录。不足一分钟的按误触处理，不写进列表。
    fn record(&mut self, data: &mut Data, now: NaiveDateTime, complete: bool) {
        let secs = self.elapsed().min(if self.target == 0 {
            u32::MAX
        } else {
            self.target
        });
        if self.phase == Phase::Focus && secs >= 60 {
            let start = self
                .began
                .unwrap_or_else(|| now - Duration::seconds(i64::from(secs)));
            data.log(Session {
                task: self.task,
                start,
                secs,
                pomodoro: self.mode == Mode::Pomodoro,
                complete,
                ..Default::default()
            });
        }
    }
    /// 每帧推进：番茄跑满就落记录并进入休息，休息跑满就回到下一轮专注。
    pub(super) fn tick(&mut self, data: &mut Data, ctx: &Context, now: NaiveDateTime) {
        if self.started.is_none() {
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        match self.phase {
            Phase::Focus if self.mode == Mode::Pomodoro && self.elapsed() >= self.target => {
                // 先停表并把累计时间停在目标上，记录长度就是完整的一轮番茄。
                self.started = None;
                self.base = self.target;
                self.record(data, now, true);
                self.round += 1;
                let long = data.focus.long_every.max(1);
                let rest = if self.round.is_multiple_of(long) {
                    data.focus.long_rest
                } else {
                    data.focus.rest
                };
                self.phase = Phase::Rest;
                self.base = 0;
                self.began = Some(now);
                self.target = rest.max(1) * 60;
                self.started = data.focus.auto_rest.then(Instant::now);
                ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(
                    UserAttentionType::Critical,
                ));
            }
            Phase::Rest if self.elapsed() >= self.target => {
                self.skip_rest(&data.focus);
                ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(
                    UserAttentionType::Critical,
                ));
            }
            _ => {}
        }
    }
}

impl App {
    /// 从右键菜单或专注页本身启动一轮专注。旧的一轮还在走就先收尾（满 1 分钟会记录）。
    pub(super) fn start_focus(&mut self, task: Id, mode: Mode, minutes: Option<u32>) {
        let now = Local::now().naive_local();
        if !self.focus.idle() {
            self.focus.stop(&mut self.data, now);
        }
        self.focus.enter(mode, &self.data.focus);
        self.focus.task = task;
        if let Some(m) = minutes {
            self.focus.target = m.max(1) * 60;
        }
        self.focus.begin(now);
        self.view = View::Focus;
        self.select(0);
    }
    fn apply(&mut self, op: Op, now: NaiveDateTime) {
        match op {
            Op::Begin => self.focus.begin(now),
            Op::Pause => self.focus.pause(),
            Op::Resume => self.focus.resume(now),
            Op::Stop => self.focus.stop(&mut self.data, now),
            Op::SkipRest => self.focus.skip_rest(&self.data.focus),
        }
    }
    /// 从专注记录跳回任务：按任务当前归属选一个能看到它的视图。
    pub(super) fn open_task(&mut self, id: Id) {
        let Some(t) = self.data.get(id) else {
            return;
        };
        self.view = if t.abandoned {
            View::Abandoned
        } else if t.note {
            View::Notes
        } else if t.done {
            View::Done
        } else if t.list.is_empty() {
            View::Inbox
        } else {
            View::List(t.list.clone())
        };
        self.select(id);
    }
    pub(super) fn focus_view(&mut self, ui: &mut Ui, now: NaiveDateTime) {
        self.focus.sync(&self.data.focus);
        ui.horizontal(|ui| {
            ui.add_sized(
                [150., 30.],
                Label::new(RichText::new("番茄专注").heading().strong()).halign(Align::Min),
            );
            ui.add_space(6.);
            let locked = !self.focus.idle();
            ui.add_enabled_ui(!locked, |ui| {
                Frame::new()
                    .fill(ui.visuals().faint_bg_color)
                    .corner_radius(14)
                    .inner_margin(Margin::symmetric(3, 3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.;
                            for (mode, label) in
                                [(Mode::Pomodoro, "番茄计时"), (Mode::Stopwatch, "正计时")]
                            {
                                let on = self.focus.mode == mode;
                                let (r, res) =
                                    ui.allocate_exact_size(vec2(78., 23.), Sense::click());
                                if on {
                                    ui.painter().rect_filled(r, 11., active(ui));
                                } else if res.hovered() {
                                    ui.painter().rect_filled(r, 11., hover(ui));
                                }
                                ui.painter().text(
                                    r.center(),
                                    Align2::CENTER_CENTER,
                                    label,
                                    FontId::proportional(12.5),
                                    if on { ink(ui) } else { dim(ui) },
                                );
                                if res
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(if locked {
                                        "计时中不能切换模式"
                                    } else {
                                        label
                                    })
                                    .clicked()
                                {
                                    self.focus.enter(mode, &self.data.focus);
                                }
                            }
                        });
                    });
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button(RichText::new("＋").size(17.), |ui| self.focus_settings(ui))
                    .response
                    .on_hover_text("专注设置");
            });
        });
        ui.add_space(6.);
        let area = ui.available_rect_before_wrap();
        let panel = 336.0_f32.min((area.width() * 0.44).max(280.));
        let right = Rect::from_min_max(pos2(area.right() - panel, area.top()), area.max);
        let left = Rect::from_min_max(area.min, pos2(right.left() - 20., area.bottom()));
        ui.painter()
            .rect_filled(right, 10., ui.visuals().window_fill);
        let mut op = None;
        let mut col = ui.new_child(UiBuilder::new().max_rect(left));
        col.vertical_centered(|ui| {
            let d = (left.height() - 172.).clamp(190., 330.);
            ui.add_space(((left.height() - (d + 132.)) * 0.5).max(0.));
            self.focus_task_line(ui);
            ui.add_space(12.);
            let ring = self.focus_ring(ui, d);
            if ring {
                op = Some(if self.focus.running() {
                    Op::Pause
                } else if self.focus.idle() {
                    Op::Begin
                } else {
                    Op::Resume
                });
            }
            ui.add_space(14.);
            let hint = match self.focus.phase {
                Phase::Rest => "休息一下，起来走走；结束后再开一轮".to_string(),
                _ if self.focus.round > 0 => {
                    format!(
                        "本次已连续完成 {} 个番茄 · 只做当前这一件事",
                        self.focus.round
                    )
                }
                _ => "忘掉手机，只做当前这一件事".into(),
            };
            ui.label(RichText::new(hint).size(12.).color(dim(ui)));
            ui.add_space(12.);
            if let Some(picked) = self.focus_buttons(ui) {
                op = Some(picked);
            }
        });
        if let Some(op) = op {
            self.apply(op, now);
        }
        let mut jump = None;
        let mut remove = None;
        let mut side = ui.new_child(UiBuilder::new().max_rect(right.shrink(16.)));
        side.vertical(|ui| {
            self.overview(ui, now);
            ui.add_space(16.);
            self.records(ui, &mut jump, &mut remove);
        });
        if let Some(id) = jump {
            self.open_task(id);
        }
        if let Some(id) = remove {
            self.data.sessions.retain(|s| s.id != id);
        }
    }
    fn focus_task_line(&mut self, ui: &mut Ui) {
        let current = self.data.get(self.focus.task).map(|t| t.title.clone());
        let text = match &current {
            Some(t) => format!("专注 › {}", short(t, 26)),
            None => "专注 › 未关联任务".into(),
        };
        ui.menu_button(
            RichText::new(text)
                .size(13.)
                .color(if current.is_some() { ink(ui) } else { dim(ui) }),
            |ui| {
                ui.set_min_width(226.);
                ui.set_max_width(300.);
                ui.add(
                    TextEdit::singleline(&mut self.focus.picker)
                        .hint_text("搜索任务")
                        .desired_width(226.),
                );
                let q = self.focus.picker.trim().to_lowercase();
                ScrollArea::vertical().max_height(230.).show(ui, |ui| {
                    if ui
                        .selectable_label(self.focus.task == 0, "不关联任务")
                        .clicked()
                    {
                        self.focus.task = 0;
                        ui.close_menu();
                    }
                    let mut found = false;
                    for t in self.data.tasks.iter().filter(|t| {
                        !t.done && !t.note && !t.abandoned && t.title.to_lowercase().contains(&q)
                    }) {
                        found = true;
                        if ui
                            .selectable_label(self.focus.task == t.id, &t.title)
                            .clicked()
                        {
                            self.focus.task = t.id;
                            ui.close_menu();
                        }
                    }
                    if !found {
                        ui.weak("没有匹配的任务");
                    }
                });
            },
        )
        .response
        .on_hover_text("选择这轮专注要做的任务");
    }
    fn focus_ring(&mut self, ui: &mut Ui, d: f32) -> bool {
        let (r, res) = ui.allocate_exact_size(Vec2::splat(d), Sense::click());
        let c = r.center();
        let rad = d * 0.5 - 5.;
        let accent = self.focus.accent(ui);
        let p = ui.painter();
        p.circle_stroke(c, rad, Stroke::new(2.4_f32, line_color(ui)));
        let frac = self.focus.progress();
        if frac > 0.001 {
            let n = ((frac * 220.).ceil() as usize).max(2);
            let pts: Vec<Pos2> = (0..=n)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2
                        + frac * std::f32::consts::TAU * i as f32 / n as f32;
                    c + vec2(a.cos(), a.sin()) * rad
                })
                .collect();
            p.add(Shape::line(pts, Stroke::new(4_f32, accent)));
        }
        p.text(
            c + vec2(0., -6.),
            Align2::CENTER_CENTER,
            mmss(self.focus.display()),
            FontId::proportional((d * 0.17).clamp(40., 62.)),
            ink(ui),
        );
        let phase = match (self.focus.phase, self.focus.mode) {
            (Phase::Rest, _) => "休息中",
            (_, Mode::Pomodoro) => "番茄计时",
            _ => "正计时",
        };
        p.text(
            c + vec2(0., rad * 0.45),
            Align2::CENTER_CENTER,
            phase,
            FontId::proportional(12.5),
            dim(ui),
        );
        res.on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(if self.focus.running() {
                "点击暂停"
            } else {
                "点击开始 / 继续"
            })
            .clicked()
    }
    fn focus_buttons(&mut self, ui: &mut Ui) -> Option<Op> {
        let mut op = None;
        let resting = self.focus.phase == Phase::Rest;
        let secondary = if resting {
            "跳过休息"
        } else if self.focus.idle() {
            ""
        } else {
            "结束"
        };
        // 横向布局会占满整行宽度（内容默认贴左），所以按按钮总宽自己摆一条居中的横排。
        let row: f32 = 126. + if secondary.is_empty() { 0. } else { 96. };
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::hover());
        let rect = Rect::from_center_size(area.center(), vec2(row.min(area.width()), 34.));
        let mut bar = ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        let ui = &mut bar;
        ui.spacing_mut().item_spacing.x = 10.;
        let primary = if self.focus.running() {
            "暂停"
        } else if self.focus.idle() {
            "开始"
        } else {
            "继续"
        };
        let big = theme::primary(ui, RichText::new(primary).size(15.))
            .corner_radius(17.)
            .min_size(vec2(126., 34.));
        if ui.add(big).clicked() {
            op = Some(if self.focus.running() {
                Op::Pause
            } else if self.focus.idle() {
                Op::Begin
            } else {
                Op::Resume
            });
        }
        if !secondary.is_empty() {
            let b = Button::new(RichText::new(secondary).color(dim(ui)))
                .fill(Color32::TRANSPARENT)
                .corner_radius(17.)
                .min_size(vec2(86., 34.));
            if ui
                .add(b)
                .on_hover_text(if resting {
                    "直接回到番茄计时"
                } else {
                    "结束并记录这段专注（满 1 分钟才记录）"
                })
                .clicked()
            {
                op = Some(if resting { Op::SkipRest } else { Op::Stop });
            }
        }
        op
    }
    fn overview(&mut self, ui: &mut Ui, now: NaiveDateTime) {
        let stats = self.data.stats(now.date());
        ui.label(RichText::new("概览").strong());
        ui.add_space(6.);
        let w = ((ui.available_width() - 8.) / 2.).max(80.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            card(ui, w, "今日番茄", &stats.today_pomodoros.to_string());
            card(ui, w, "今日专注时长", &clock(stats.today_secs));
        });
        ui.add_space(8.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            card(ui, w, "总番茄", &stats.total_pomodoros.to_string());
            card(ui, w, "总专注时长", &clock(stats.total_secs));
        });
    }
    fn records(&mut self, ui: &mut Ui, jump: &mut Option<Id>, remove: &mut Option<Id>) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("专注记录").strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let n = self.data.sessions.len();
                if n > 0 {
                    ui.colored_label(dim(ui), format!("{n} 条"));
                }
            });
        });
        ui.add_space(4.);
        let mut days: BTreeMap<NaiveDate, Vec<Record>> = BTreeMap::new();
        for s in &self.data.sessions {
            let title = match self.data.get(s.task) {
                Some(t) => t.title.clone(),
                None => "未关联任务".into(),
            };
            days.entry(s.start.date()).or_default().push(Record {
                id: s.id,
                task: s.task,
                start: s.start,
                secs: s.secs,
                pomodoro: s.pomodoro,
                complete: s.complete,
                title,
            });
        }
        ScrollArea::vertical()
            .id_salt("focus-records")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if days.is_empty() {
                    ui.add_space(28.);
                    ui.vertical_centered(|ui| ui.colored_label(dim(ui), "还没有专注记录"));
                }
                for (day, mut list) in days.into_iter().rev() {
                    list.sort_by_key(|r| std::cmp::Reverse(r.start));
                    ui.add_space(8.);
                    ui.label(
                        RichText::new(day.format("%Y年%-m月%-d日").to_string())
                            .size(12.)
                            .color(dim(ui)),
                    );
                    ui.add_space(2.);
                    for r in list {
                        let (row, res) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::click());
                        if res.hovered() {
                            ui.painter().rect_filled(row, 5., hover(ui));
                        }
                        let accent = if r.pomodoro {
                            accent(ui)
                        } else {
                            ui.visuals().warn_fg_color
                        };
                        let color = if r.complete { accent } else { dim(ui) };
                        let p = ui.painter();
                        let c = pos2(row.left() + 8., row.top() + 13.);
                        p.circle_stroke(c, 5.2, Stroke::new(1.3_f32, color));
                        p.line_segment([c, c + vec2(0., -3.)], Stroke::new(1.2_f32, color));
                        p.line_segment([c, c + vec2(2.2, 1.)], Stroke::new(1.2_f32, color));
                        let end = r.start + Duration::seconds(i64::from(r.secs));
                        let text = p.with_clip_rect(Rect::from_min_max(
                            pos2(row.left() + 20., row.top()),
                            pos2(row.right() - 54., row.bottom()),
                        ));
                        text.text(
                            pos2(row.left() + 20., row.top() + 12.),
                            Align2::LEFT_CENTER,
                            format!("{} - {}", r.start.format("%H:%M"), end.format("%H:%M")),
                            FontId::proportional(11.5),
                            dim(ui),
                        );
                        text.text(
                            pos2(row.left() + 20., row.top() + 29.),
                            Align2::LEFT_CENTER,
                            &r.title,
                            FontId::proportional(13.),
                            if r.task == 0 { dim(ui) } else { ink(ui) },
                        );
                        p.text(
                            row.right_center() - vec2(2., 0.),
                            Align2::RIGHT_CENTER,
                            clock(u64::from(r.secs)),
                            FontId::proportional(12.),
                            dim(ui),
                        );
                        let resp = res.on_hover_cursor(if r.task == 0 {
                            CursorIcon::Default
                        } else {
                            CursorIcon::PointingHand
                        });
                        if resp.clicked() && r.task != 0 {
                            *jump = Some(r.task);
                        }
                        resp.context_menu(|ui| {
                            ui.set_min_width(120.);
                            if r.task != 0 && ui.button("打开任务").clicked() {
                                *jump = Some(r.task);
                                ui.close_menu();
                            }
                            if ui.button("删除记录").clicked() {
                                *remove = Some(r.id);
                                ui.close_menu();
                            }
                        });
                    }
                }
            });
    }
    fn focus_settings(&mut self, ui: &mut Ui) {
        ui.set_min_width(222.);
        ui.label(RichText::new("专注设置").small().color(dim(ui)));
        let s = &mut self.data.focus;
        ui.horizontal(|ui| {
            ui.label("番茄时长");
            ui.add(DragValue::new(&mut s.focus).range(1..=180).suffix(" 分钟"));
        });
        ui.horizontal(|ui| {
            ui.label("休息时长");
            ui.add(DragValue::new(&mut s.rest).range(1..=60).suffix(" 分钟"));
        });
        ui.horizontal(|ui| {
            ui.label("长休息");
            ui.add(
                DragValue::new(&mut s.long_rest)
                    .range(1..=120)
                    .suffix(" 分钟"),
            );
        });
        ui.horizontal(|ui| {
            ui.label("每");
            ui.add(DragValue::new(&mut s.long_every).range(1..=12));
            ui.label("个番茄长休息一次");
        });
        ui.checkbox(&mut s.auto_rest, "番茄完成后自动开始休息");
        ui.separator();
        if ui.button("恢复默认 25 / 5 / 15").clicked() {
            *s = FocusSettings::default();
        }
    }
}
fn card(ui: &mut Ui, w: f32, label: &str, value: &str) {
    Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .corner_radius(7)
        .inner_margin(Margin::symmetric(9, 7))
        .show(ui, |ui| {
            ui.set_width((w - 18.).max(60.));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                ui.label(RichText::new(label).size(11.5).color(dim(ui)));
                ui.add(
                    Label::new(RichText::new(value).size(19.))
                        .truncate()
                        .halign(Align::Min),
                );
            });
        });
}
/// 面包屑只留前 n 个字符，避免长标题把居中布局撑歪。
fn short(s: &str, n: usize) -> String {
    let mut out: String = s.chars().take(n).collect();
    if s.chars().count() > n {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ts(s: &str) -> NaiveDateTime {
        read_date(s).unwrap()
    }
    fn press(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }
    #[test]
    fn pomodoro_completion_logs_session_and_enters_rest() {
        let ctx = Context::default();
        let mut data = Data::default();
        data.focus = FocusSettings {
            auto_rest: false,
            ..Default::default()
        };
        let mut timer = Timer::default();
        timer.enter(Mode::Pomodoro, &data.focus);
        timer.task = 9;
        timer.base = timer.target;
        timer.began = Some(ts("2026-12-14 09:00"));
        timer.started = Some(Instant::now());
        timer.tick(&mut data, &ctx, ts("2026-12-14 09:25"));
        assert_eq!(data.sessions.len(), 1);
        let s = &data.sessions[0];
        assert_eq!(
            (s.secs, s.pomodoro, s.complete, s.task),
            (1500, true, true, 9)
        );
        assert_eq!(stamp(Some(s.start)), "2026-12-14 09:00");
        assert_eq!(timer.phase, Phase::Rest);
        assert_eq!(timer.target, 300);
        assert!(!timer.running());
        // 休息跑满后回到下一轮专注，休息本身不落记录。
        timer.base = timer.target;
        timer.started = Some(Instant::now());
        timer.tick(&mut data, &ctx, ts("2026-12-14 09:30"));
        assert_eq!(data.sessions.len(), 1);
        assert_eq!(timer.phase, Phase::Focus);
        assert_eq!(timer.target, 1500);
        assert!(timer.idle());
    }
    #[test]
    fn long_rest_after_long_every_pomodoros() {
        let ctx = Context::default();
        let mut data = Data::default();
        let mut timer = Timer::default();
        timer.enter(Mode::Pomodoro, &data.focus);
        timer.round = 3;
        timer.base = timer.target;
        timer.started = Some(Instant::now());
        timer.tick(&mut data, &ctx, ts("2026-12-14 10:00"));
        assert_eq!(timer.phase, Phase::Rest);
        assert_eq!(timer.target, 15 * 60);
        assert!(timer.running(), "默认设置下番茄完成会自动开始休息");
        assert_eq!(data.sessions.len(), 1);
    }
    #[test]
    fn stopwatch_keeps_running_until_stopped() {
        let ctx = Context::default();
        let mut data = Data::default();
        let mut timer = Timer::default();
        timer.enter(Mode::Stopwatch, &data.focus);
        timer.base = 61;
        timer.began = Some(ts("2026-12-14 11:00"));
        timer.started = Some(Instant::now());
        timer.tick(&mut data, &ctx, ts("2026-12-14 11:02"));
        assert_eq!(timer.phase, Phase::Focus);
        assert!(data.sessions.is_empty());
        timer.stop(&mut data, ts("2026-12-14 11:02"));
        assert_eq!(data.sessions.len(), 1);
        let s = &data.sessions[0];
        assert!(!s.pomodoro && !s.complete);
        assert_eq!(s.secs, 61);
        assert_eq!(stamp(Some(s.start)), "2026-12-14 11:00");
        assert!(timer.idle());
    }
    #[test]
    fn stats_and_duration_formatting() {
        let mut data = Data::default();
        for (start, secs, pomodoro, complete) in [
            ("2026-12-14 09:00", 1500, true, true),
            ("2026-12-14 10:00", 600, true, false),
            ("2026-12-14 11:00", 300, false, false),
            ("2026-12-13 22:00", 1800, true, true),
        ] {
            data.log(Session {
                start: ts(start),
                secs,
                pomodoro,
                complete,
                ..Default::default()
            });
        }
        let s = data.stats(ts("2026-12-14 12:00").date());
        assert_eq!(s.today_pomodoros, 1);
        assert_eq!(s.today_secs, 2400);
        assert_eq!(s.total_pomodoros, 2);
        assert_eq!(s.total_secs, 4200);
        assert_eq!(clock(0), "0m");
        assert_eq!(clock(45), "45s");
        assert_eq!(clock(1500), "25m");
        assert_eq!(clock(23 * 3600 + 34 * 60), "23h 34m");
        assert_eq!(mmss(1500), "25:00");
        assert_eq!(mmss(3665), "1:01:05");
    }
    #[test]
    fn focus_page_renders_and_starts_on_click() {
        let path = std::env::temp_dir().join(format!("taskly-focus-{}.json", std::process::id()));
        let (db, mut data) = open(&path).unwrap();
        let task = data.add(Task {
            title: "写周报".into(),
            ..Default::default()
        });
        let mut app = App::new(db, data);
        app.view = View::Focus;
        app.focus.task = task;
        let now = ts("2026-12-14 09:00");
        let ctx = Context::default();
        configure(&ctx);
        fn frame(
            app: &mut App,
            ctx: &Context,
            now: NaiveDateTime,
            events: Vec<Event>,
        ) -> FullOutput {
            ctx.run(
                RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 720.))),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| app.center(ui, now));
                },
            )
        }
        let out = frame(&mut app, &ctx, now, vec![]);
        let at = |out: &FullOutput, want: &str| {
            out.shapes.iter().find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == want => Some(t.pos + t.galley.size() * 0.5),
                _ => None,
            })
        };
        let pos = at(&out, "开始").expect("专注页应该有开始按钮");
        // 版面没塌：标题在左上、概览在右栏、开始按钮在圆环下方居中且落在窗口内。
        let head = at(&out, "番茄专注").expect("专注页标题");
        let overview = at(&out, "概览").expect("概览卡片");
        let clock = at(&out, "25:00").expect("圆环里的倒计时");
        assert!(head.x < 300. && head.y < 60.);
        assert!(overview.x > 600.);
        assert!(pos.y > 300. && pos.y < 720.);
        assert!(
            (pos.x - clock.x).abs() < 24.,
            "开始按钮要和圆环对齐居中: button={pos:?} clock={clock:?}"
        );
        frame(
            &mut app,
            &ctx,
            now,
            vec![Event::PointerMoved(pos), press(pos, true)],
        );
        frame(&mut app, &ctx, now, vec![press(pos, false)]);
        assert!(app.focus.running());
        drop(app);
        let _ = std::fs::remove_file(path.with_extension("lock"));
        let _ = std::fs::remove_file(path);
    }
}
