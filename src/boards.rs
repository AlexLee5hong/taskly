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
const TITLES: [&str; 4] = ["重要且紧急", "重要不紧急", "不重要但紧急", "不重要不紧急"];
const GROUPS: [&str; 6] = ["已逾期", "今天", "未来七天", "更晚", "无日期", "已完成"];
/// 各象限对应的重要程度（与旗子/象限颜色一致）：重要且紧急→高，重要不紧急→中，
/// 不重要但紧急→低，不重要不紧急→无。新建或拖入该象限的任务按此设定。
const QUADRANT_PRIORITIES: [usize; 4] = [3, 2, 1, 0];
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
        fn frame(
            app: &mut App,
            ctx: &Context,
            now: NaiveDateTime,
            events: Vec<Event>,
        ) -> FullOutput {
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
    fn drag_to_quadrant_rewrites_priority_and_dates() {
        let path =
            std::env::temp_dir().join(format!("taskly-quadrant-{}.json", std::process::id()));
        let (db, mut data) = open(&path).unwrap();
        let now = read_date("2026-12-13 12:00").unwrap();
        let id = data.add(Task {
            title: "无日期任务".into(),
            ..Default::default()
        });
        let mut app = App::new(db, data);
        assert_eq!(classify(app.data.get(id).unwrap(), now).0, 3);
        // 拖到「重要且紧急」：补高优先级，并把截止补到今天。
        app.move_to_quadrant(id, 0, now);
        let t = app.data.get(id).unwrap();
        assert_eq!(t.priority, 3);
        assert_eq!(stamp(t.due), "2026-12-13 23:59");
        assert_eq!(classify(t, now).0, 0);
        // 拖到「重要不紧急」：降为中优先级，并把日期推到一周后。
        app.move_to_quadrant(id, 1, now);
        let t = app.data.get(id).unwrap();
        assert_eq!(t.priority, 2);
        assert_eq!(stamp(t.due), "2026-12-20 23:59");
        assert_eq!(classify(t, now).0, 1);
        // 拖到「不重要但紧急」：降为低优先级，日期整体平移回今天，跨度不变。
        let span = app.data.add(Task {
            start: read_date("2026-12-18 08:00"),
            due: read_date("2026-12-20 10:30"),
            priority: 3,
            notified: true,
            snooze: read_date("2026-12-14 09:00"),
            ..Default::default()
        });
        app.move_to_quadrant(span, 2, now);
        let t = app.data.get(span).unwrap();
        assert_eq!(t.priority, 1);
        assert_eq!(stamp(t.start), "2026-12-11 08:00");
        assert_eq!(stamp(t.due), "2026-12-13 10:30");
        assert!(!t.notified && t.snooze.is_none());
        // 已经在该象限时原样返回，不动任何字段。
        app.move_to_quadrant(span, 2, now);
        assert_eq!(app.data.get(span).unwrap().priority, 1);
        assert_eq!(stamp(app.data.get(span).unwrap().due), "2026-12-13 10:30");
        // 拖到「不重要不紧急」：降为无优先级，日期整体平移到七天后。
        app.move_to_quadrant(span, 3, now);
        let t = app.data.get(span).unwrap();
        assert_eq!(t.priority, 0);
        assert_eq!(stamp(t.start), "2026-12-18 08:00");
        assert_eq!(stamp(t.due), "2026-12-20 10:30");
        assert_eq!(classify(t, now).0, 3);
        drop(app);
        std::fs::remove_file(path.with_extension("lock")).unwrap();
    }
    #[test]
    fn drag_row_between_quadrants() {
        let path = std::env::temp_dir().join(format!("taskly-matrix-{}.json", std::process::id()));
        let (db, mut data) = open(&path).unwrap();
        let now = read_date("2026-12-13 12:00").unwrap();
        let id = data.add(Task {
            title: "四象限拖拽".into(),
            ..Default::default()
        });
        let mut app = App::new(db, data);
        app.view = View::Matrix;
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
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 700.))),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| app.center(ui, now));
                },
            )
        }
        fn press(pos: Pos2, pressed: bool) -> Event {
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }
        }
        fn row(out: &FullOutput, title: &str) -> Pos2 {
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == title => {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("四象限里找不到 {title}"))
        }
        // 四个象限背景是同款圆角方块，按左上角排序后就是 1~4 号。
        fn quadrant(out: &FullOutput, n: usize) -> Pos2 {
            let mut rects: Vec<Rect> = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    Shape::Rect(r)
                        if r.fill == Color32::from_gray(35)
                            && r.rect.width() > 100.
                            && r.rect.height() > 100. =>
                    {
                        Some(r.rect)
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(rects.len(), 4);
            rects.sort_by(|a, b| (a.min.y, a.min.x).partial_cmp(&(b.min.y, b.min.x)).unwrap());
            rects[n].center()
        }
        let first = frame(&mut app, &ctx, now, vec![]);
        let (from, to) = (row(&first, "四象限拖拽"), quadrant(&first, 0));
        for events in [
            vec![Event::PointerMoved(from), press(from, true)],
            vec![Event::PointerMoved(from + vec2(0., 8.))],
            vec![Event::PointerMoved(to)],
            vec![press(to, false)],
        ] {
            frame(&mut app, &ctx, now, events);
        }
        let t = app.data.get(id).unwrap();
        assert_eq!(t.priority, 3);
        assert_eq!(stamp(t.due), "2026-12-13 23:59");
        // 拖到四象限外面松手等于取消。
        let moved = frame(&mut app, &ctx, now, vec![]);
        let from = row(&moved, "四象限拖拽");
        for events in [
            vec![Event::PointerMoved(from), press(from, true)],
            vec![Event::PointerMoved(from + vec2(0., 8.))],
            vec![Event::PointerMoved(pos2(4., 4.))],
            vec![press(pos2(4., 4.), false)],
        ] {
            frame(&mut app, &ctx, now, events);
        }
        assert_eq!(app.data.get(id).unwrap().priority, 3);
        assert_eq!(stamp(app.data.get(id).unwrap().due), "2026-12-13 23:59");
        assert!(app.matrix_drag.is_none());
        drop(app);
        std::fs::remove_file(path.with_extension("lock")).unwrap();
    }
    #[test]
    fn add_task_from_each_quadrant() {
        let path =
            std::env::temp_dir().join(format!("taskly-add-quadrant-{}.json", std::process::id()));
        let (db, data) = open(&path).unwrap();
        let now = read_date("2026-12-15 12:00").unwrap();
        let mut app = App::new(db, data);
        for q in 0..4 {
            app.matrix_drafts[q] = format!("象限{}任务", q + 1);
            let draft = std::mem::take(&mut app.matrix_drafts[q]);
            let id = app.add_to_quadrant(q, now, draft);
            let t = app.data.get(id).unwrap();
            assert_eq!(t.title, format!("象限{}任务", q + 1));
            assert_eq!(t.priority, QUADRANT_PRIORITIES[q]);
            assert_eq!(
                stamp(t.due),
                if q.is_multiple_of(2) {
                    "2026-12-15 23:59"
                } else {
                    "2026-12-22 23:59"
                }
            );
            assert_eq!(classify(t, now).0, q);
        }
        assert_eq!(app.data.tasks.len(), 4);
        drop(app);
        std::fs::remove_file(path.with_extension("lock")).unwrap();
    }
    #[test]
    fn matrix_renders_add_inputs() {
        let path =
            std::env::temp_dir().join(format!("taskly-matrix-input-{}.json", std::process::id()));
        let (db, data) = open(&path).unwrap();
        let mut app = App::new(db, data);
        app.view = View::Matrix;
        let ctx = Context::default();
        configure(&ctx);
        let frame = |app: &mut App| {
            ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 700.))),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        app.center(ui, read_date("2026-12-15 12:00").unwrap())
                    });
                },
            )
        };
        let has = |out: &FullOutput, text: &str| {
            out.shapes
                .iter()
                .any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == text))
        };
        let out = frame(&mut app);
        assert!(has(&out, "显示新增"), "右上角找不到「显示新增」选项");
        for title in TITLES {
            assert!(
                !has(&out, &format!("添加任务，回车创建到「{title}」")),
                "默认不应显示快捷新增输入框"
            );
        }
        app.matrix_show_add = true;
        let out = frame(&mut app);
        for title in TITLES {
            let hint = format!("添加任务，回车创建到「{title}」");
            assert!(has(&out, &hint), "勾选后找不到输入框提示：{hint}");
        }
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
    /// 四象限「已完成」分组：刚点击完成的任务排在最上面，旧数据无 done_at 垫底。
    #[test]
    fn matrix_done_group_sorts_newest_first() {
        let path =
            std::env::temp_dir().join(format!("taskly-matrix-done-{}.json", std::process::id()));
        let (db, mut data) = open(&path).unwrap();
        let now = read_date("2026-12-15 12:00").unwrap();
        let mut ids = Vec::new();
        for title in ["A", "B", "C"] {
            ids.push(data.add(Task {
                title: title.into(),
                priority: 3,
                due: Some(now),
                ..Default::default()
            }));
        }
        let legacy = data.add(Task {
            title: "旧数据".into(),
            priority: 3,
            due: Some(now),
            done: true,
            done_at: None,
            ..Default::default()
        });
        let (a, b, c) = (ids[0], ids[1], ids[2]);
        data.toggle(a, now - Duration::minutes(20));
        data.toggle(b, now - Duration::minutes(10));
        data.toggle(c, now);
        let app = App::new(db, data);
        let buckets = app.matrix_buckets(now);
        assert_eq!(buckets[0][5], vec![c, b, a, legacy]);
        drop(app);
        let _ = std::fs::remove_file(path.with_extension("lock"));
        let _ = std::fs::remove_file(path);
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
    /// 把四象限任务分到各象限的日期分组；「已完成」组按完成时间倒序（刚完成的在最上面）。
    fn matrix_buckets(&self, now: NaiveDateTime) -> [[Vec<Id>; 6]; 4] {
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
        for groups in &mut buckets {
            self.data.sort_done(&mut groups[5]);
        }
        buckets
    }
    pub(super) fn matrix(&mut self, ui: &mut Ui, now: NaiveDateTime) {
        ui.horizontal(|ui| {
            ui.heading("四象限");
            ui.add(
                Label::new(
                    RichText::new("中、高优先级为重要 · 今天及以前到期为紧急 · 拖到别的象限可改判")
                        .small()
                        .color(dim(ui)),
                )
                .truncate(),
            )
            .on_hover_text(
                "没有截止时间时按开始时间判断。右键任务可修改优先级或日期；\
                 按住任务行拖到别的象限，会按目标象限调整优先级与日期。",
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.checkbox(&mut self.show_dates, "日期")
                    .on_hover_text("勾选后在任务行显示截止日期");
                ui.checkbox(&mut self.matrix_show_add, "显示新增")
                    .on_hover_text("勾选后在各象限顶部显示快捷新增输入框");
            });
        });
        let buckets = self.matrix_buckets(now);
        let area = ui.available_rect_before_wrap();
        let half = area.size() * 0.5;
        let pointer = ui.ctx().pointer_interact_pos();
        let lifting = self.matrix_drag.is_some();
        // 每行的屏幕矩形 + 所属象限；只保留落在卡片可视区内的部分，
        // 否则被 ScrollArea 裁掉的「幻影行」会跨到邻格去接住鼠标。
        let mut layout: Vec<(Id, Rect, usize)> = Vec::new();
        let mut quads: Vec<(usize, Rect)> = Vec::with_capacity(4);
        for (q, groups) in buckets.into_iter().enumerate() {
            let origin = area.min + vec2((q % 2) as f32 * half.x, (q / 2) as f32 * half.y);
            let rect = Rect::from_min_size(origin, half).shrink(4.);
            let hot = lifting && pointer.is_some_and(|p| rect.contains(p));
            ui.painter().rect_filled(
                rect,
                8.,
                if hot {
                    active(ui)
                } else {
                    ui.visuals().faint_bg_color
                },
            );
            if hot {
                ui.painter().rect_stroke(
                    rect,
                    8.,
                    Stroke::new(1.6_f32, priority_colors(ui)[3 - q]),
                    StrokeKind::Inside,
                );
            }
            quads.push((q, rect));
            let inner = rect.shrink(10.);
            let mut card = ui.new_child(UiBuilder::new().id_salt(("matrix", q)).max_rect(inner));
            card.set_clip_rect(inner.intersect(ui.clip_rect()));
            let count: usize = groups[..5].iter().map(Vec::len).sum();
            card.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{}  {}", q + 1, TITLES[q]))
                        .strong()
                        .color(priority_colors(ui)[3 - q]),
                );
                ui.colored_label(dim(ui), count.to_string());
            });
            if self.matrix_show_add
                && input(
                    &mut card,
                    &mut self.matrix_drafts[q],
                    &format!("添加任务，回车创建到「{}」", TITLES[q]),
                )
            {
                let title = self.matrix_drafts[q].trim().to_owned();
                self.matrix_drafts[q].clear();
                let id = self.add_to_quadrant(q, now, title);
                self.select(id);
            }
            ScrollArea::vertical()
                .id_salt(("quadrant", q))
                .auto_shrink([false, false])
                .show(&mut card, |ui| {
                    if groups.iter().all(Vec::is_empty) {
                        ui.colored_label(dim(ui), "暂无任务");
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
                                for (id, r) in self.rows(ui, ids, now, RowMode::Grab) {
                                    let r = r.intersect(inner);
                                    if r.height() > 1. {
                                        layout.push((id, r, q));
                                    }
                                }
                            });
                    }
                });
        }
        if !self.modal_open() {
            self.matrix_drop(ui, &layout, &quads, now);
        }
    }
    /// 在指定象限新建任务：重要程度按对应象限设定（重要且紧急→高、重要不紧急→中、
    /// 不重要但紧急→低、不重要不紧急→无）；紧急 → 今天到期，不紧急 → 七天后到期
    /// （与拖到该象限的改判规则一致）。
    fn add_to_quadrant(&mut self, q: usize, now: NaiveDateTime, title: String) -> Id {
        let urgent = q.is_multiple_of(2);
        let day = now.date() + Duration::days(if urgent { 0 } else { 7 });
        let t = Task {
            title,
            priority: QUADRANT_PRIORITIES[q],
            due: day.and_hms_opt(23, 59, 0),
            ..Default::default()
        };
        debug_assert_eq!(classify(&t, now).0, q);
        self.data.add(t)
    }
    /// 四象限拖拽：按住任务行拖过一段距离才算拖拽，松手时以指针所在象限为准。
    /// 直接用原始指针状态跟踪（与列表排序同一套做法），不依赖控件的 drag sense。
    fn matrix_drop(
        &mut self,
        ui: &mut Ui,
        layout: &[(Id, Rect, usize)],
        quads: &[(usize, Rect)],
        now: NaiveDateTime,
    ) {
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
                self.matrix_drag = layout
                    .iter()
                    .find(|(_, rect, _)| rect.contains(pos))
                    .map(|(id, _, _)| (*id, pos));
            }
        }
        let Some((id, origin)) = self.matrix_drag else {
            return;
        };
        if self.data.get(id).is_none() {
            self.matrix_drag = None;
            return;
        }
        // 差一点点就动的那点抖动仍按点击处理：没到 6px 就松手等于没拖。
        if !pointer.is_some_and(|p| p.distance(origin) >= 6.) {
            if released || !down {
                self.matrix_drag = None;
            }
            return;
        }
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        if let (Some(pos), Some(t)) = (pointer, self.data.get(id)) {
            drag_ghost(ui, t, pos);
        }
        if released {
            if let Some(p) = pointer {
                if let Some((q, _)) = quads.iter().find(|(_, rect)| rect.contains(p)) {
                    self.move_to_quadrant(id, *q, now);
                }
            }
            self.matrix_drag = None;
        }
    }
    /// 拖到某个象限后按目标象限设定重要程度：重要且紧急→高、重要不紧急→中、
    /// 不重要但紧急→低、不重要不紧急→无；紧急 → 截止挪到今天，不紧急 → 挪到七天后。
    /// 只动目标象限要求变化的那个维度，挪日期时整体平移起止，保留任务原本的跨度
    /// （与日历改期一致）。
    fn move_to_quadrant(&mut self, id: Id, q: usize, now: NaiveDateTime) {
        let Some(t) = self.data.get(id) else { return };
        if classify(t, now).0 == q {
            return;
        }
        let urgent = q.is_multiple_of(2);
        let t = self.data.edit(id);
        if t.priority != QUADRANT_PRIORITIES[q] {
            t.priority = QUADRANT_PRIORITIES[q];
        }
        if urgent != t.due.or(t.start).is_some_and(|d| d.date() <= now.date()) {
            let day = now.date() + Duration::days(if urgent { 0 } else { 7 });
            match t.due.or(t.start) {
                Some(base) => {
                    let delta = day - base.date();
                    t.start = t.start.map(|d| d + delta);
                    t.due = t.due.map(|d| d + delta);
                }
                None => t.due = day.and_hms_opt(23, 59, 0),
            }
            t.snooze = None;
            t.notified = false;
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
                .show(ui, |ui| {
                    self.rows(ui, ids, now, RowMode::Plain);
                });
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
                dim(ui),
            );
        }
        for i in 0..weeks * 7 {
            let day = start + Duration::days(i as i64);
            let origin = area.min + vec2((i % 7) as f32 * w, 24. + (i / 7) as f32 * h);
            let rect = Rect::from_min_size(origin, vec2(w, h)).shrink(0.6);
            let muted = self.calendar.scale == Scale::Month && day.month() != d.month();
            let bg = if day == d {
                active(ui)
            } else if i % 7 >= 5 {
                ui.visuals().faint_bg_color
            } else {
                ui.visuals().window_fill
            };
            ui.painter().rect_filled(rect, 2., bg);
            if drag.is_some() && pointer.is_some_and(|x| rect.contains(x)) {
                target = Some(day);
                ui.painter().rect_filled(rect, 2., active(ui));
                ui.painter().rect_stroke(
                    rect,
                    2.,
                    Stroke::new(1.5_f32, accent(ui)),
                    StrokeKind::Inside,
                );
            }
            let p = ui.painter().with_clip_rect(rect);
            let center = rect.min + vec2(15., 12.);
            if day == today {
                p.circle_filled(center, 10., accent(ui));
            }
            p.text(
                center,
                Align2::CENTER_CENTER,
                day.day().to_string(),
                FontId::proportional(12.),
                if day == today {
                    ui.visuals().panel_fill
                } else if muted {
                    dim(ui)
                } else {
                    ink(ui)
                },
            );
            if day.day() == 1 || (i == 0 && day.month() != d.month()) {
                p.text(
                    rect.right_top() + vec2(-4., 12.),
                    Align2::RIGHT_CENTER,
                    format!("{}月", day.month()),
                    FontId::proportional(11.),
                    dim(ui),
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
                    accent(ui),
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
                    dim(ui)
                } else {
                    priority_colors(ui)[t.priority.min(3)]
                };
                p.rect_filled(
                    r,
                    3.,
                    color.gamma_multiply(if lifted {
                        0.12
                    } else if res.hovered() || self.selected == id {
                        0.22
                    } else {
                        0.13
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
                            ink(ui),
                        );
                        text.max.x -= 36.;
                    }
                }
                p.with_clip_rect(text).text(
                    text.left_center(),
                    Align2::LEFT_CENTER,
                    &t.title,
                    FontId::proportional(12.),
                    if t.done || muted { dim(ui) } else { ink(ui) },
                );
                if t.done {
                    p.line_segment(
                        [text.left_center(), text.right_center()],
                        Stroke::new(1_f32, dim(ui)),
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
        let released =
            stopped || (self.calendar.drag.is_some() && ui.input(|i| i.pointer.any_released()));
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
    let painter = ui.ctx().layer_painter(LayerId::new(
        Order::Tooltip,
        eframe::egui::Id::new("calendar-drag"),
    ));
    let galley = painter.layout_no_wrap(t.title.clone(), FontId::proportional(12.), ink(ui));
    let pad = vec2(8., 5.);
    let rect = Rect::from_min_size(pos + vec2(12., 10.), galley.size() + pad * 2.);
    painter.rect_filled(rect, 4., ui.visuals().window_fill);
    painter.rect_stroke(rect, 4., Stroke::new(1_f32, accent(ui)), StrokeKind::Inside);
    painter.galley(rect.min + pad, galley, ink(ui));
}
