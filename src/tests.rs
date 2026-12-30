use super::*;
use chrono::Duration;
fn at(s: &str) -> NaiveDateTime {
    read_date(s).unwrap()
}
#[test]
fn week_bounds() {
    let d = at("2026-12-13 09:00");
    for offset in [-1, 0, 1, 6, 7] {
        let t = Task {
            due: Some(d + Duration::days(offset)),
            ..Default::default()
        };
        assert_eq!(t.visible(&View::Week, d.date()), (0..7).contains(&offset));
        assert_eq!(t.visible(&View::Today, d.date()), offset == 0);
    }
}
#[test]
fn spanning() {
    let d = at("2026-12-13 09:00");
    let t = Task {
        start: Some(d - Duration::days(2)),
        due: Some(d + Duration::days(3)),
        ..Default::default()
    };
    assert!(t.visible(&View::Today, d.date()));
}
#[test]
fn view_and_tags() {
    let mut t = Task {
        tags: "#研发，评审, UI".into(),
        ..Default::default()
    };
    let d = at("2026-12-13 09:00").date();
    assert!(t.visible(&View::Inbox, d));
    assert!(t.visible(&View::Tag("评审".into()), d));
    t.done = true;
    assert!(t.visible(&View::Done, d));
    assert!(!t.visible(&View::Inbox, d));
}
#[test]
fn tree_removal() {
    let mut data = Data::default();
    let root = data.add(Task::default());
    let mut p = root;
    for _ in 0..4 {
        p = data.add(Task {
            parent: p,
            ..Default::default()
        });
    }
    assert_eq!(data.depth(p), 5);
    let other = data.add(Task::default());
    data.remove(root);
    assert_eq!(data.tasks.len(), 1);
    assert!(data.get(other).is_some());
}
#[test]
fn alarms() {
    let d = at("2026-12-13 09:00");
    let mut t = Task {
        due: Some(d),
        alert: Some(15),
        ..Default::default()
    };
    assert!(!t.ringing(d - Duration::minutes(16)));
    assert!(t.ringing(d - Duration::minutes(15)));
    assert!(t.ringing(d + Duration::days(1)));
    t.notified = true;
    assert!(!t.ringing(d));
}
#[test]
fn repeat_rules() {
    for (rule, expect) in [
        (1, "2025-02-01"),
        (2, "2025-02-03"),
        (3, "2025-02-07"),
        (4, "2025-02-28"),
        (5, "2026-01-31"),
    ] {
        let mut data = Data::default();
        let d = at("2025-01-31 09:00");
        let id = data.add(Task {
            start: Some(d),
            due: Some(d + Duration::hours(2)),
            repeat: rule,
            checks: vec![(true, "复核".into())],
            ..Default::default()
        });
        data.toggle(id, d);
        assert!(data.get(id).unwrap().done);
        let next = &data.tasks[1];
        assert!(!next.checks[0].0);
        assert_eq!(next.due, Some(at(&format!("{expect} 11:00"))));
        data.toggle(id, d);
        data.toggle(id, d);
        assert_eq!(data.tasks.len(), 2);
    }
}
#[test]
fn place_moves_task_with_subtree() {
    let mut d = Data::default();
    let a = d.add(Task::default());
    let b = d.add(Task::default());
    let p = d.add(Task {
        parent: b,
        ..Default::default()
    });
    let c = d.add(Task::default());
    let ids = |d: &Data| d.tasks.iter().map(|t| t.id).collect::<Vec<_>>();
    // a 拖到 c 前面
    d.place(a, c, false);
    assert_eq!(ids(&d), vec![b, p, a, c]);
    // b 连同子任务 p 一起拖到 a 后面（子任务不会散落）
    d.place(b, a, true);
    assert_eq!(ids(&d), vec![a, b, p, c]);
    // 不能把任务拖进自己的子树，顺序不变
    d.place(b, p, true);
    assert_eq!(ids(&d), vec![a, b, p, c]);
    // 拖到末尾
    d.place(a, c, true);
    assert_eq!(ids(&d), vec![b, p, c, a]);
}

#[test]
fn drop_slot_uses_row_centers() {
    let rows = [
        (1, Rect::from_min_max(pos2(0., 0.), pos2(100., 40.))),
        (2, Rect::from_min_max(pos2(0., 40.), pos2(100., 80.))),
    ];
    assert_eq!(drop_slot(&rows, 5.), 0);
    assert_eq!(drop_slot(&rows, 19.), 0);
    assert_eq!(drop_slot(&rows, 21.), 1);
    assert_eq!(drop_slot(&rows, 79.), 2);
}

/// 收集箱拖拽排序：把第三行拖到最上面，任务顺序跟着变。
#[test]
fn inbox_drag_reorders_rows() {
    let path = std::env::temp_dir().join(format!("taskly-reorder-{}.json", std::process::id()));
    let (db, mut data) = open(&path).unwrap();
    let a = data.add(Task::default());
    let b = data.add(Task::default());
    let c = data.add(Task::default());
    let mut app = App::new(db, data);
    let ctx = Context::default();
    configure(&ctx);
    let now = Local::now().naive_local();
    {
        let mut frame = |events| {
            ctx.run(
                RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 700.))),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.;
                        app.rows(ui, vec![a, b, c], now, RowMode::Sortable);
                    });
                },
            )
        };
        let press = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![]);
        // 按住第三行，往上拖到第一行中线以上，再松手
        frame(vec![Event::PointerMoved(pos2(100., 98.)), press(pos2(100., 98.), true)]);
        frame(vec![Event::PointerMoved(pos2(100., 14.))]);
        frame(vec![press(pos2(100., 14.), false)]);
    }
    assert_eq!(
        app.data.tasks.iter().map(|t| t.id).collect::<Vec<_>>(),
        vec![c, a, b]
    );
    drop(app);
    let _ = std::fs::remove_file(path.with_extension("lock"));
    let _ = std::fs::remove_file(path);
}

/// 列表比视口高（可滚动）时，滚动区域不能抢走行的拖拽。真实界面里行就挂在 ScrollArea 下。
#[test]
fn scroll_area_keeps_row_drag() {
    let path = std::env::temp_dir().join(format!("taskly-scroll-{}.json", std::process::id()));
    let (db, mut data) = open(&path).unwrap();
    let ids: Vec<Id> = (0..30).map(|_| data.add(Task::default())).collect();
    let (a, b, c) = (ids[0], ids[1], ids[2]);
    let mut app = App::new(db, data);
    let ctx = Context::default();
    configure(&ctx);
    let now = Local::now().naive_local();
    {
        let mut frame = |events| {
            ctx.run(
                RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 400.))),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        ScrollArea::vertical().id_salt("rows").show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.;
                            app.rows(ui, ids.clone(), now, RowMode::Sortable);
                        });
                    });
                },
            )
        };
        let press = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![]);
        frame(vec![Event::PointerMoved(pos2(100., 98.)), press(pos2(100., 98.), true)]);
        frame(vec![Event::PointerMoved(pos2(100., 14.))]);
        frame(vec![press(pos2(100., 14.), false)]);
    }
    assert_eq!(
        app.data.tasks.iter().take(3).map(|t| t.id).collect::<Vec<_>>(),
        vec![c, a, b]
    );
    drop(app);
    let _ = std::fs::remove_file(path.with_extension("lock"));
    let _ = std::fs::remove_file(path);
}

/// 走真实 center() 布局（头部 + 输入框 + ScrollArea）的拖拽，复现「拖不动」。
#[test]
fn center_layout_supports_drag() {
    let path = std::env::temp_dir().join(format!("taskly-center-{}.json", std::process::id()));
    let (db, mut data) = open(&path).unwrap();
    data.add(Task {
        title: "甲".into(),
        ..Default::default()
    });
    data.add(Task {
        title: "乙".into(),
        ..Default::default()
    });
    data.add(Task {
        title: "丙".into(),
        ..Default::default()
    });
    let mut app = App::new(db, data);
    app.view = View::Inbox;
    let ctx = Context::default();
    configure(&ctx);
    let now = Local::now().naive_local();
    let titles = |out: &eframe::egui::FullOutput, want: &str| {
        out.shapes.iter().find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == want => Some(t.pos.y + t.galley.size().y / 2.),
            _ => None,
        })
    };
    let mut frame = |events| {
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
    };
    let press = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let out = frame(vec![]);
    let (first, third) = match (titles(&out, "甲"), titles(&out, "丙")) {
        (Some(a), Some(c)) => (a, c),
        other => panic!("找不到行文字位置: {other:?}"),
    };
    frame(vec![
        Event::PointerMoved(pos2(120., third)),
        press(pos2(120., third), true),
    ]);
    frame(vec![Event::PointerMoved(pos2(120., first - 12.))]);
    frame(vec![press(pos2(120., first - 12.), false)]);
    assert_eq!(
        app.data.tasks.iter().map(|t| t.title.clone()).collect::<Vec<_>>(),
        vec!["丙", "甲", "乙"]
    );
    drop(app);
    let _ = std::fs::remove_file(path.with_extension("lock"));
    let _ = std::fs::remove_file(path);
}

/// 从行左侧「抓手点」起拖也要能排序（抓手不能落在复选框的点击区里）。
#[test]
fn drag_from_grip_handle_reorders_rows() {
    let path = std::env::temp_dir().join(format!("taskly-grip-{}.json", std::process::id()));
    let (db, mut data) = open(&path).unwrap();
    let a = data.add(Task::default());
    let b = data.add(Task::default());
    let c = data.add(Task::default());
    let mut app = App::new(db, data);
    let ctx = Context::default();
    configure(&ctx);
    let now = Local::now().naive_local();
    {
        let mut frame = |events| {
            ctx.run(
                RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 700.))),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.;
                        app.rows(ui, vec![a, b, c], now, RowMode::Sortable);
                    });
                },
            )
        };
        let press = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        // x = 20 落在行左侧的抓手 / 复选框区
        frame(vec![]);
        frame(vec![Event::PointerMoved(pos2(20., 98.)), press(pos2(20., 98.), true)]);
        frame(vec![Event::PointerMoved(pos2(20., 14.))]);
        frame(vec![press(pos2(20., 14.), false)]);
    }
    assert_eq!(
        app.data.tasks.iter().map(|t| t.id).collect::<Vec<_>>(),
        vec![c, a, b]
    );
    drop(app);
    let _ = std::fs::remove_file(path.with_extension("lock"));
    let _ = std::fs::remove_file(path);
}

/// 从复选框所在的整块行首区域起拖也能排序，不依赖点中很窄的抓手。
#[test]
fn drag_from_checkbox_area_reorders_rows() {
    let path = std::env::temp_dir().join(format!("taskly-checkbox-drag-{}.json", std::process::id()));
    let (db, mut data) = open(&path).unwrap();
    let a = data.add(Task::default());
    let b = data.add(Task::default());
    let c = data.add(Task::default());
    let mut app = App::new(db, data);
    let ctx = Context::default();
    configure(&ctx);
    let now = Local::now().naive_local();
    {
        let mut frame = |events| {
            ctx.run(
                RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 700.))),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.;
                        app.rows(ui, vec![a, b, c], now, RowMode::Sortable);
                    });
                },
            )
        };
        let press = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        // x = 28 靠近方框中心，比抓手点更贴近真实用户按下位置
        frame(vec![]);
        frame(vec![Event::PointerMoved(pos2(28., 98.)), press(pos2(28., 98.), true)]);
        frame(vec![Event::PointerMoved(pos2(28., 14.))]);
        frame(vec![press(pos2(28., 14.), false)]);
    }
    assert_eq!(
        app.data.tasks.iter().map(|t| t.id).collect::<Vec<_>>(),
        vec![c, a, b]
    );
    drop(app);
    let _ = std::fs::remove_file(path.with_extension("lock"));
    let _ = std::fs::remove_file(path);
}

/// 每个列表页签（今天 / 最近七天 / 收集箱 / 清单 / 标签 / 已完成等）的标题旁
/// 都应渲染出「导出」按钮。
#[test]
fn every_list_view_header_has_export_button() {
    let path = std::env::temp_dir().join(format!("taskly-export-ui-{}.json", std::process::id()));
    let (db, mut data) = open(&path).unwrap();
    data.add(Task {
        title: "任务".into(),
        ..Default::default()
    });
    let mut app = App::new(db, data);
    let ctx = Context::default();
    configure(&ctx);
    let now = Local::now().naive_local();
    for view in [
        View::Today,
        View::Week,
        View::Inbox,
        View::All,
        View::Done,
        View::Abandoned,
        View::Notes,
        View::List("工作".into()),
        View::Tag("研发".into()),
    ] {
        app.view = view.clone();
        let out = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 700.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| app.center(ui, now));
            },
        );
        let found = out.shapes.iter().any(|s| match &s.shape {
            Shape::Text(t) => t.galley.text() == "导出",
            _ => false,
        });
        assert!(found, "页签「{}」标题栏缺少导出按钮", view.name());
    }
    drop(app);
    let _ = std::fs::remove_file(path.with_extension("lock"));
    let _ = std::fs::remove_file(path);
}

/// 「日期」勾选框：默认不勾选、不显示日期；勾选后列表页签与四象限的任务行才显示日期。
#[test]
fn date_checkbox_hides_dates_by_default() {
    let path = std::env::temp_dir().join(format!("taskly-datescb-{}.json", std::process::id()));
    let (db, mut data) = open(&path).unwrap();
    data.add(Task {
        title: "带日期任务".into(),
        due: Some(at("2026-12-19 09:00")),
        alert: Some(60),
        ..Default::default()
    });
    let mut app = App::new(db, data);
    assert!(!app.show_dates, "日期勾选框默认应不勾选");
    let ctx = Context::default();
    configure(&ctx);
    let now = at("2026-12-17 10:00");
    let render = |app: &mut App, ctx: &Context| {
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 720.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| app.center(ui, now));
            },
        )
    };
    let has_text = |out: &eframe::egui::FullOutput, want: &str, exact: bool| {
        out.shapes.iter().any(|s| match &s.shape {
            Shape::Text(t) => {
                if exact {
                    t.galley.text() == want
                } else {
                    t.galley.text().contains(want)
                }
            }
            _ => false,
        })
    };
    for view in [View::Week, View::Inbox, View::Matrix] {
        app.view = view.clone();
        let out = render(&mut app, &ctx);
        assert!(
            has_text(&out, "日期", true),
            "页签「{}」右上角缺少「日期」勾选框",
            view.name()
        );
        assert!(
            !has_text(&out, "2026/12/19 09:00", false),
            "默认未勾选时不应显示日期（{}）",
            view.name()
        );
    }
    app.show_dates = true;
    for view in [View::Week, View::Inbox, View::Matrix] {
        app.view = view.clone();
        let out = render(&mut app, &ctx);
        assert!(
            has_text(&out, "2026/12/19 09:00", false),
            "勾选后应显示日期（{}）",
            view.name()
        );
    }
    drop(app);
    let _ = std::fs::remove_file(path.with_extension("lock"));
    let _ = std::fs::remove_file(path);
}

#[test]
fn storage() {
    let path = std::env::temp_dir().join(format!(
        "taskly-{}-{}.json",
        std::process::id(),
        Local::now().timestamp_nanos_opt().unwrap()
    ));
    let (db, mut data) = open(&path).unwrap();
    let id = data.add(Task {
        title: "测试".into(),
        ..Default::default()
    });
    data.edit(id).priority = 3;
    save(&db, &data).unwrap();
    drop(db);
    let (db, loaded) = open(&path).unwrap();
    assert!(data == loaded);
    drop(db);
    std::fs::remove_file(path.with_extension("lock")).unwrap();
    std::fs::remove_file(path).unwrap();
}

#[test]
fn row_delete_icon_triggers_confirmation() {
    let path = std::env::temp_dir().join(format!(
        "taskly-rowdel-{}-{}.json",
        std::process::id(),
        Local::now().timestamp_nanos_opt().unwrap()
    ));
    let (db, mut data) = open(&path).unwrap();
    let id = data.add(Task {
        title: "待删除".into(),
        ..Default::default()
    });
    let mut app = App::new(db, data);
    let ctx = Context::default();
    configure(&ctx);
    let now = Local::now().naive_local();
    let layout = std::cell::RefCell::new(Vec::new());
    let mut frame = |events: Vec<Event>| {
        ctx.run(
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 700.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    *layout.borrow_mut() = app.rows(ui, vec![id], now, RowMode::Plain);
                });
            },
        )
    };
    let _ = frame(vec![]);
    let r = layout.borrow()[0].1;
    // 删除热区中心：行右边缘内缩 17px，与 task_row 里 del_rect 的放置一致
    let at = pos2(r.right() - 17., r.center().y);
    let press = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let _ = frame(vec![Event::PointerMoved(at)]);
    let _ = frame(vec![Event::PointerMoved(at), press(true)]);
    let _ = frame(vec![Event::PointerMoved(at), press(false)]);
    assert_eq!(app.delete, id, "点击行尾删除图标应打开确认删除弹窗");
    drop(app);
    let _ = std::fs::remove_file(path.with_extension("lock"));
    let _ = std::fs::remove_file(path);
}

/// 列表里存在「已完成」任务时，活动任务仍应能拖拽调整上下顺序。
/// 回归：已完成区用 Plain 行渲染，曾把同一帧记录的拖拽状态清掉，导致整个列表拖不动。
#[test]
fn center_layout_keeps_drag_with_completed_section() {
    let path = std::env::temp_dir().join(format!("taskly-completed-{}.json", std::process::id()));
    let (db, mut data) = open(&path).unwrap();
    let now = at("2026-12-17 10:00");
    for title in ["甲", "乙", "丙"] {
        data.add(Task {
            title: title.into(),
            ..Default::default()
        });
    }
    data.add(Task {
        title: "已办".into(),
        done: true,
        done_at: Some(now),
        ..Default::default()
    });
    let mut app = App::new(db, data);
    app.view = View::Inbox;
    let ctx = Context::default();
    configure(&ctx);
    let titles = |out: &eframe::egui::FullOutput, want: &str| {
        out.shapes.iter().find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == want => Some(t.pos.y + t.galley.size().y / 2.),
            _ => None,
        })
    };
    let mut frame = |events| {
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
    };
    let press = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let out = frame(vec![]);
    let (first, third) = match (titles(&out, "甲"), titles(&out, "丙")) {
        (Some(a), Some(c)) => (a, c),
        other => panic!("找不到行文字位置: {other:?}"),
    };
    frame(vec![
        Event::PointerMoved(pos2(120., third)),
        press(pos2(120., third), true),
    ]);
    frame(vec![Event::PointerMoved(pos2(120., first - 12.))]);
    frame(vec![press(pos2(120., first - 12.), false)]);
    assert_eq!(
        app.data
            .tasks
            .iter()
            .filter(|t| !t.done)
            .map(|t| t.title.clone())
            .collect::<Vec<_>>(),
        vec!["丙", "甲", "乙"]
    );
    drop(app);
    let _ = std::fs::remove_file(path.with_extension("lock"));
    let _ = std::fs::remove_file(path);
}

/// 已完成列表按完成时间倒序：刚点击完成的任务排在最上面，旧数据无 done_at 垫底。
#[test]
fn done_sort_puts_just_completed_first() {
    let now = at("2026-12-17 10:00");
    let mut data = Data::default();
    let a = data.add(Task {
        title: "A".into(),
        ..Default::default()
    });
    let b = data.add(Task {
        title: "B".into(),
        ..Default::default()
    });
    let c = data.add(Task {
        title: "C".into(),
        ..Default::default()
    });
    let legacy = data.add(Task {
        title: "旧数据".into(),
        done: true,
        done_at: None,
        ..Default::default()
    });
    data.toggle(a, now - Duration::minutes(20));
    data.toggle(b, now - Duration::minutes(10));
    data.toggle(c, now);
    let mut ids: Vec<_> = data
        .tasks
        .iter()
        .filter(|t| t.visible(&View::Done, now.date()))
        .map(|t| t.id)
        .collect();
    data.sort_done(&mut ids);
    assert_eq!(ids, vec![c, b, a, legacy]);
    // 取消完成后重新完成，也会回到最上面。
    data.toggle(a, now + Duration::minutes(1));
    data.toggle(a, now + Duration::minutes(2));
    let mut ids: Vec<_> = data
        .tasks
        .iter()
        .filter(|t| t.visible(&View::Done, now.date()))
        .map(|t| t.id)
        .collect();
    data.sort_done(&mut ids);
    assert_eq!(ids.first(), Some(&a));
}

/// 真正渲染「已完成」页签：刚完成的任务行显示在其它已完成任务之上。
#[test]
fn done_view_renders_newest_completion_at_top() {
    let path = std::env::temp_dir().join(format!(
        "taskly-doneorder-{}-{}.json",
        std::process::id(),
        Local::now().timestamp_nanos_opt().unwrap()
    ));
    let (db, mut data) = open(&path).unwrap();
    let now = at("2026-12-17 10:00");
    let a = data.add(Task {
        title: "TaskA".into(),
        ..Default::default()
    });
    let b = data.add(Task {
        title: "TaskB".into(),
        ..Default::default()
    });
    let c = data.add(Task {
        title: "TaskC".into(),
        ..Default::default()
    });
    data.toggle(a, now - Duration::minutes(20));
    data.toggle(b, now - Duration::minutes(10));
    data.toggle(c, now);
    let mut app = App::new(db, data);
    app.view = View::Done;
    let ctx = Context::default();
    configure(&ctx);
    let out = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 700.))),
            ..Default::default()
        },
        |ctx| {
            CentralPanel::default().show(ctx, |ui| app.center(ui, now));
        },
    );
    let y = |want: &str| {
        out.shapes.iter().find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == want => Some(t.pos.y),
            _ => None,
        })
    };
    let (ya, yb, yc) = match (y("TaskA"), y("TaskB"), y("TaskC")) {
        (Some(a), Some(b), Some(c)) => (a, b, c),
        other => panic!("找不到任务行文字位置: {other:?}"),
    };
    assert!(yc < yb && yb < ya, "已完成列表应按完成时间倒序: {yc}, {yb}, {ya}");
    drop(app);
    let _ = std::fs::remove_file(path.with_extension("lock"));
    let _ = std::fs::remove_file(path);
}
