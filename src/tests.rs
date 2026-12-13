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
