use super::*;
use chrono::{Datelike, Duration, Months};

#[derive(Default, Clone, Copy, PartialEq)]
enum Scale {
    #[default]
    Month,
    Week,
    Day,
}
#[derive(Default)]
pub(super) struct Calendar {
    focus: Option<NaiveDate>,
    scale: Scale,
    draft: String,
    hide_done: bool,
    // 正在拖拽的任务、它原来的日期格，以及当前悬停的目标格。
    drag: Option<Id>,
    from: Option<NaiveDate>,
    drop: Option<NaiveDate>,
}
fn monday(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_monday().into())
}
fn grid(d: NaiveDate, scale: Scale) -> (NaiveDate, usize) {
    if scale == Scale::Week {
        return (monday(d), 1);
    }
    let first = d.with_day(1).unwrap();
    let start = monday(first);
    let end = first + Months::new(1);
    (start, ((end - start).num_days() as usize).div_ceil(7))
}
fn step(d: NaiveDate, scale: Scale, forward: bool) -> NaiveDate {
    let next = match scale {
        Scale::Month if forward => d + Months::new(1),
        Scale::Month => d - Months::new(1),
        _ => {
            d + Duration::days(if scale == Scale::Week { 7 } else { 1 })
                * if forward { 1 } else { -1 }
        }
    };
    if (1900..=9900).contains(&next.year()) {
        next
    } else {
        d
    }
}
const COLORS: [Color32; 4] = [
    RED,
    Color32::from_rgb(246, 190, 76),
    BLUE,
    Color32::from_rgb(61, 205, 167),
];
const TITLES: [&str; 4] = ["重要且紧急", "重要不紧急", "不重要但紧急", "不重要不紧急"];
const GROUPS: [&str; 6] = ["已逾期", "今天", "未来七天", "更晚", "无日期", "已完成"];
fn classify(t: &Task, now: NaiveDateTime) -> (usize, usize) {
    let date = t.due.or(t.start);
    let urgent = date.is_some_and(|d| d.date() <= now.date());
    let quadrant = 2 * usize::from(t.priority < 2) + usize::from(!urgent);
    let group = match date {
        _ if t.done => 5,
        None => 4,
        Some(d) if d < now => 0,
        Some(_) if urgent => 1,
        Some(d) if d.date() <= now.date() + Duration::days(7) => 2,
        _ => 3,
    };
    (quadrant, group)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calendar_bounds() {
        let d = read_date("2024-01-31 12:00").unwrap().date();
        assert_eq!(step(d, Scale::Month, true).to_string(), "2024-02-29");
        assert_eq!(grid(d, Scale::Month), (d.with_day(1).unwrap(), 5));
        assert_eq!(grid(d.with_month(12).unwrap(), Scale::Month).1, 6);
        assert_eq!(grid(d, Scale::Week).0.day(), 29);
    }
    #[test]
    fn calendar_span_and_exclusions() {
        let now = read_date("2026-12-13 12:00").unwrap();
        let mut t = Task {
            start: Some(now),
            due: Some(now + Duration::days(2)),
            done: true,
            ..Default::default()
        };
        for i in -1..=3 {
            assert_eq!(
                t.visible(&View::Calendar, now.date() + Duration::days(i)),
                (0..=2).contains(&i)
            );
        }
        for v in [View::Calendar, View::Matrix] {
            t.note = true;
            assert!(!t.visible(&v, now.date()));
            t.note = false;
            t.abandoned = true;
            assert!(!t.visible(&v, now.date()));
            t.abandoned = false;
        }
    }
    #[test]
    fn drag_chip_between_days_reschedules_task() {
        let path = std::env::temp_dir().join(format!("taskly-drag-{}.json", std::process::id()));
        let (db, mut data) = open(&path).unwrap();
        let now = read_date("2026-12-13 12:00").unwrap();
        let id = data.add(Task {
            title: "拖拽任务".into(),
            due: read_date("2026-12-15 23:59"),
            ..Default::default()
        });
        let mut app = App::new(db, data);
        app.view = View::Calendar;
        app.calendar.focus = Some(now.date());
        let ctx = Context::default();
        configure(&ctx);
        fn frame(app: &mut App, ctx: &Context, now: NaiveDateTime, events: Vec<Event>) -> FullOutput {
            ctx.run(
                RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(415., 530.))),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| app.center(ui, now));
                },
            )
        }
        // 用日期数字的绘制位置反推单元格左上角（数字画在 min + (15,12)）。
        fn cell(out: &FullOutput, label: &str) -> Pos2 {
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == label => {
                        Some(t.pos + t.galley.size() * 0.5 - vec2(15., 12.))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("日历上找不到 {label}"))
        }
        fn press(pos: Pos2, pressed: bool) -> Event {
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }
        }
        let first = frame(&mut app, &ctx, now, vec![]);
        let (from, to) = (
            cell(&first, "15") + vec2(15., 33.),
            cell(&first, "20") + vec2(15., 33.),
        );
        for events in [
            vec![Event::PointerMoved(from), press(from, true)],
            vec![Event::PointerMoved(from + vec2(0., 8.))],
            vec![Event::PointerMoved(to - vec2(0., 5.))],
            vec![Event::PointerMoved(to)],
            vec![press(to, false)],
        ] {
            frame(&mut app, &ctx, now, events);
        }
        assert_eq!(stamp(app.data.get(id).unwrap().due), "2026-12-20 23:59");
        // 拖到日历外面松手等于取消。
        for events in [
            vec![
                Event::PointerMoved(to),
                press(to, true),
                Event::PointerMoved(to + vec2(0., 10.)),
            ],
            vec![Event::PointerMoved(pos2(20., 10.))],
            vec![press(pos2(20., 10.), false)],
        ] {
            frame(&mut app, &ctx, now, events);
        }
        assert_eq!(stamp(app.data.get(id).unwrap().due), "2026-12-20 23:59");
        drop(app);
        std::fs::remove_file(path.with_extension("lock")).unwrap();
    }
    #[test]
    fn move_task_keeps_span_and_clears_alert_state() {
        let path = std::env::temp_dir().join(format!("taskly-move-{}.json", std::process::id()));
        let (db, mut data) = open(&path).unwrap();
        let id = data.add(Task {
            start: read_date("2026-12-01 08:00"),
            due: read_date("2026-12-03 10:30"),
            notified: true,
            snooze: read_date("2026-12-14 09:00"),
            ..Default::default()
        });
        let mut app = App::new(db, data);
        let from = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        let to = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
        app.move_task(id, from, to);
        let t = app.data.get(id).unwrap();
        assert_eq!(stamp(t.start), "2026-12-09 08:00");
        assert_eq!(stamp(t.due), "2026-12-11 10:30");
        assert!(!t.notified && t.snooze.is_none());
        app.move_task(id, to, to);
        assert_eq!(stamp(app.data.get(id).unwrap().due), "2026-12-11 10:30");
        drop(app);
        std::fs::remove_file(path.with_extension("lock")).unwrap();
    }
    #[test]
    fn urgency_and_importance() {
        let now = read_date("2026-12-13 12:00").unwrap();
        let mut t = Task::default();
        assert_eq!(classify(&t, now), (3, 4));
        t.start = Some(now - Duration::hours(1));
        assert_eq!(classify(&t, now), (2, 0));
        t.priority = 2;
        t.due = Some(now + Duration::hours(1));
        assert_eq!(classify(&t, now), (0, 1));
        t.due = Some(now + Duration::days(7));
        assert_eq!(classify(&t, now), (1, 2));
        t.done = true;
        assert_eq!(classify(&t, now), (1, 5));
    }
    #[test]
    fn render_boards_and_filter_completed() {
        let path = std::env::temp_dir().join(format!("taskly-boards-{}.json", std::process::id()));
        let (db, mut data) = open(&path).unwrap();
        let now = read_date("2026-12-13 12:00").unwrap();
        for n in 0..20 {
            data.add(Task {
                due: Some(now),
                done: n % 2 == 0,
                priority: n % 4,
                ..Default::default()
            });
        }
        let mut app = App::new(db, data);
        assert_eq!(app.events(now.date()).len(), 20);
        app.calendar.hide_done = true;
        assert_eq!(app.events(now.date()).len(), 10);
        let ctx = Context::default();
        configure(&ctx);
        for view in [View::Matrix, View::Calendar] {
            app.view = view;
            for scale in [Scale::Month, Scale::Week, Scale::Day] {
                app.calendar.scale = scale;
                let output = ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(415., 530.))),
                        ..Default::default()
                    },
                    |ctx| {
                        CentralPanel::default().show(ctx, |ui| app.center(ui, now));
                    },
                );
                assert!(!output.shapes.is_empty());
            }
        }
    }
}
impl App {
    pub(super) fn matrix(&mut self, ui: &mut Ui, now: NaiveDateTime) {
        ui.horizontal_wrapped(|ui| {
            ui.heading("四象限");
            ui.label(
                RichText::new("中、高优先级为重要 · 今天及以前到期为紧急")
                    .small()
                    .color(DIM),
            )
            .on_hover_text("没有截止时间时按开始时间判断。右键任务可修改优先级或日期。");
        });
        let mut buckets: [[Vec<Id>; 6]; 4] = Default::default();
        let mut tasks: Vec<_> = self
            .data
            .tasks
            .iter()
            .filter(|t| t.visible(&View::Matrix, now.date()))
            .collect();
        tasks.sort_by_key(|t| t.due.or(t.start));
        for t in tasks {
            let (q, g) = classify(t, now);
            buckets[q][g].push(t.id);
        }
        let area = ui.available_rect_before_wrap();
        let half = area.size() * 0.5;
        for (q, groups) in buckets.into_iter().enumerate() {
            let origin = area.min + vec2((q % 2) as f32 * half.x, (q / 2) as f32 * half.y);
            let rect = Rect::from_min_size(origin, half).shrink(4.);
            ui.painter().rect_filled(rect, 8., Color32::from_gray(35));
            let inner = rect.shrink(10.);
            let mut card = ui.new_child(UiBuilder::new().id_salt(("matrix", q)).max_rect(inner));
            card.set_clip_rect(inner.intersect(ui.clip_rect()));
            let count: usize = groups[..5].iter().map(Vec::len).sum();
            card.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{}  {}", q + 1, TITLES[q]))
                        .strong()
                        .color(COLORS[q]),
                );
                ui.colored_label(DIM, count.to_string());
            });
            ScrollArea::vertical()
                .id_salt(("quadrant", q))
                .auto_shrink([false, false])
                .show(&mut card, |ui| {
                    if groups.iter().all(Vec::is_empty) {
                        ui.colored_label(DIM, "暂无任务");
                    }
                    for (g, ids) in groups.into_iter().enumerate() {
                        if ids.is_empty() {
                            continue;
                        }
                        CollapsingHeader::new(format!("{}   {}", GROUPS[g], ids.len()))
                            .id_salt((q, g))
                            .default_open(g != 5)
                            .show_unindented(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 0.;
                                self.rows(ui, ids, now, false);
                            });
                    }
                });
        }
    }
    fn events(&self, day: NaiveDate) -> Vec<Id> {
        let mut tasks: Vec<_> = self
            .data
            .tasks
            .iter()
            .filter(|t| t.visible(&View::Calendar, day) && !(self.calendar.hide_done && t.done))
            .collect();
        tasks.sort_by_key(|t| (t.done, t.start.or(t.due)));
        tasks.into_iter().map(|t| t.id).collect()
    }
    pub(super) fn calendar_view(&mut self, ui: &mut Ui, now: NaiveDateTime) {
        let today = now.date();
        let mut d = self.calendar.focus.unwrap_or(today);
        ui.horizontal_wrapped(|ui| {
            ui.heading(d.format("%Y年%-m月").to_string());
            if ui.button("<").clicked() {
                d = step(d, self.calendar.scale, false);
            }
            if ui.button("今天").clicked() {
                d = today;
            }
            if ui.button(">").clicked() {
                d = step(d, self.calendar.scale, true);
            }
            ui.selectable_value(&mut self.calendar.scale, Scale::Month, "月");
            ui.selectable_value(&mut self.calendar.scale, Scale::Week, "周");
            ui.selectable_value(&mut self.calendar.scale, Scale::Day, "日");
            ui.checkbox(&mut self.calendar.hide_done, "隐藏已完成");
        });
        self.calendar.focus = Some(d);
        if input(
            ui,
            &mut self.calendar.draft,
            &format!("{}  添加任务，回车创建", d.format("%m月%d日")),
        ) {
            let id = self.data.add(Task {
                title: self.calendar.draft.trim().into(),
                due: d.and_hms_opt(23, 59, 0),
                ..Default::default()
            });
            self.calendar.draft.clear();
            self.select(id);
        }
        if self.calendar.scale == Scale::Day {
            let ids = self.events(d);
            ui.label(format!(
                "{}    {} 项任务",
                d.format("%Y年%-m月%-d日"),
                ids.len()
            ));
            ScrollArea::vertical()
                .id_salt(("agenda", d))
                .show(ui, |ui| self.rows(ui, ids, now, false));
            return;
        }
        let (start, weeks) = grid(d, self.calendar.scale);
        let area = ui.available_rect_before_wrap();
        let w = area.width() / 7.;
        let h = (area.height() - 24.) / weeks as f32;
        let pointer = ui.ctx().pointer_interact_pos();
        let drag = self.calendar.drag;
        let mut target = None;
        let mut started = None;
        let mut stopped = false;
        let mut clicked = None;
        for (col, name) in ["周一", "周二", "周三", "周四", "周五", "周六", "周日"]
            .iter()
            .enumerate()
        {
            ui.painter().text(
                area.min + vec2((col as f32 + 0.5) * w, 11.),
                Align2::CENTER_CENTER,
                name,
                FontId::proportional(12.),
                DIM,
            );
        }
        for i in 0..weeks * 7 {
            let day = start + Duration::days(i as i64);
            let origin = area.min + vec2((i % 7) as f32 * w, 24. + (i / 7) as f32 * h);
            let rect = Rect::from_min_size(origin, vec2(w, h)).shrink(0.6);
            let muted = self.calendar.scale == Scale::Month && day.month() != d.month();
            let bg = if day == d {
                ACTIVE
            } else if i % 7 >= 5 {
                Color32::from_gray(35)
            } else {
                Color32::from_gray(30)
            };
            ui.painter().rect_filled(rect, 2., bg);
            if drag.is_some() && pointer.is_some_and(|x| rect.contains(x)) {
                target = Some(day);
                ui.painter()
                    .rect_filled(rect, 2., Color32::from_rgb(34, 45, 62));
                ui.painter()
                    .rect_stroke(rect, 2., Stroke::new(1.5_f32, BLUE), StrokeKind::Inside);
            }
            let p = ui.painter().with_clip_rect(rect);
            let center = rect.min + vec2(15., 12.);
            if day == today {
                p.circle_filled(center, 10., Color32::from_rgb(55, 105, 210));
            }
            p.text(
                center,
                Align2::CENTER_CENTER,
                day.day().to_string(),
                FontId::proportional(12.),
                if muted && day != today { DIM } else { INK },
            );
            if day.day() == 1 || (i == 0 && day.month() != d.month()) {
                p.text(
                    rect.right_top() + vec2(-4., 12.),
                    Align2::RIGHT_CENTER,
                    format!("{}月", day.month()),
                    FontId::proportional(11.),
                    DIM,
                );
            }
            let ids = self.events(day);
            let slots = ((h - 26.) / 20.).floor().max(1.) as usize;
            let shown = if ids.len() > slots {
                slots - 1
            } else {
                ids.len()
            };
            let row = |n: usize| {
                Rect::from_min_size(
                    rect.min + vec2(2., 24. + 20. * n as f32),
                    vec2(rect.width() - 4., 18.),
                )
            };
            let key = ui.id().with(("date", day));
            let header = Rect::from_min_max(rect.min, pos2(rect.right(), row(0).top()));
            let bottom = Rect::from_min_max(pos2(rect.left(), row(shown).top()), rect.max);
            let head = ui
                .interact(header, key, Sense::click())
                .on_hover_text("单击选中日期，双击展开日程");
            let rest = ui.interact(bottom, key.with("more"), Sense::click());
            if ids.len() > shown {
                p.text(
                    row(shown).left_center(),
                    Align2::LEFT_CENTER,
                    format!(" +{} 项", ids.len() - shown),
                    FontId::proportional(12.),
                    BLUE,
                );
            }
            if (1900..=9900).contains(&day.year()) && (head.clicked() || rest.clicked()) {
                self.calendar.focus = Some(day);
                if head.double_clicked()
                    || rest.double_clicked()
                    || (rest.clicked() && ids.len() > shown)
                {
                    self.calendar.scale = Scale::Day;
                }
            }
            for (n, id) in ids.into_iter().take(shown).enumerate() {
                let Some(t) = self.data.get(id) else { continue };
                let r = row(n);
                let lifted = drag == Some(id);
                let res = ui
                    .interact(r, key.with(id), Sense::click_and_drag())
                    .on_hover_cursor(if lifted {
                        CursorIcon::Grabbing
                    } else {
                        CursorIcon::PointingHand
                    })
                    .on_hover_text(format!(
                        "{}\n{}  {}\n按住拖到别的日期可改期",
                        t.title,
                        stamp(t.start),
                        stamp(t.due)
                    ));
                let color = if t.done {
                    DIM
                } else {
                    COLORS[3 - t.priority.min(3)]
                };
                p.rect_filled(
                    r,
                    3.,
                    color.gamma_multiply(if lifted {
                        0.12
                    } else if res.hovered() || self.selected == id {
                        0.6
                    } else {
                        0.34
                    }),
                );
                p.rect_filled(Rect::from_min_size(r.min, vec2(3., r.height())), 2., color);
                let mut text = r.shrink2(vec2(5., 0.));
                if w >= 110. {
                    if let Some(time) = t
                        .start
                        .filter(|x| x.date() == day)
                        .or(t.due.filter(|x| x.date() == day))
                    {
                        p.text(
                            text.right_center(),
                            Align2::RIGHT_CENTER,
                            time.format("%H:%M").to_string(),
                            FontId::proportional(11.),
                            INK,
                        );
                        text.max.x -= 36.;
                    }
                }
                p.with_clip_rect(text).text(
                    text.left_center(),
                    Align2::LEFT_CENTER,
                    &t.title,
                    FontId::proportional(12.),
                    if t.done || muted { DIM } else { INK },
                );
                if t.done {
                    p.line_segment(
                        [text.left_center(), text.right_center()],
                        Stroke::new(1_f32, DIM),
                    );
                }
                if res.drag_started() {
                    started = Some((id, day));
                }
                stopped |= res.drag_stopped();
                if res.clicked() {
                    clicked = Some(id);
                }
                self.task_menu(res, id, now);
            }
        }
        if let Some((id, day)) = started {
            self.calendar.drag = Some(id);
            self.calendar.from = Some(day);
            self.calendar.drop = Some(day);
        }
        if target.is_some() {
            self.calendar.drop = target;
        }
        if let Some(id) = self.calendar.drag {
            if let (Some(pos), Some(t)) = (pointer, self.data.get(id)) {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                drag_ghost(ui, t, pos);
            }
        }
        // 松手：落点仍在日历网格内才生效，拖到外面等于取消。
        let released = stopped || (self.calendar.drag.is_some() && ui.input(|i| i.pointer.any_released()));
        if released {
            let to = match pointer {
                Some(p) if !area.contains(p) => None,
                _ => self.calendar.drop,
            };
            if let (Some(id), Some(from), Some(to)) = (self.calendar.drag, self.calendar.from, to) {
                if to != from {
                    self.move_task(id, from, to);
                }
            }
            self.calendar.drag = None;
            self.calendar.from = None;
            self.calendar.drop = None;
        } else if self.calendar.drag.is_none() {
            self.calendar.drop = None;
        }
        if let Some(id) = clicked {
            self.select(id);
        }
    }
    /// 按「拖拽起点格 → 目标格」的日期差整体平移任务，保留开始到截止的跨度与时间点。
    fn move_task(&mut self, id: Id, from: NaiveDate, to: NaiveDate) {
        if self.data.get(id).is_none() {
            return;
        }
        let delta = to - from;
        let t = self.data.edit(id);
        t.start = t.start.map(|d| d + delta);
        t.due = t.due.map(|d| d + delta);
        t.snooze = None;
        t.notified = false;
    }
}
/// 拖拽时跟随指针的浮动标签（日历改期与列表排序共用）。
pub(super) fn drag_ghost(ui: &Ui, t: &Task, pos: Pos2) {
    let painter = ui
        .ctx()
        .layer_painter(LayerId::new(Order::Tooltip, eframe::egui::Id::new("calendar-drag")));
    let galley = painter.layout_no_wrap(t.title.clone(), FontId::proportional(12.), INK);
    let pad = vec2(8., 5.);
    let rect = Rect::from_min_size(pos + vec2(12., 10.), galley.size() + pad * 2.);
    painter.rect_filled(rect, 4., Color32::from_gray(62));
    painter.rect_stroke(rect, 4., Stroke::new(1_f32, BLUE), StrokeKind::Inside);
    painter.galley(rect.min + pad, galley, INK);
}
