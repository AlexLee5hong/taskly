use super::*;
use chrono::{Datelike, Duration, Months, NaiveTime};
use tyme4rs::tyme::{solar::SolarDay, Culture};

const BLUE: Color32 = Color32::from_rgb(76, 116, 255);
const LINK: Color32 = Color32::from_rgb(128, 165, 255);
const WEEK: [&str; 7] = ["一", "二", "三", "四", "五", "六", "日"];
fn solar(d: NaiveDate) -> SolarDay {
    SolarDay::from_ymd(d.year() as _, d.month() as _, d.day() as _)
}

pub fn next_matching(base: NaiveDateTime, now: NaiveDateTime, rule: usize) -> Option<Duration> {
    let first = (base + Duration::days(1)).date().max(now.date());
    let original = solar(base.date()).get_lunar_day();
    for i in 0..800 {
        let date = first + Duration::days(i);
        let candidate = date.and_time(base.time());
        if candidate <= now {
            continue;
        }
        let s = solar(date);
        let matches = if rule <= 7 {
            let work = s
                .get_legal_holiday()
                .map_or(date.weekday().number_from_monday() <= 5, |h| h.is_work());
            work == (rule == 6)
        } else {
            let lunar = s.get_lunar_day();
            lunar.get_day() == original.get_day()
                && (rule == 8
                    || lunar.get_lunar_month().get_month()
                        == original.get_lunar_month().get_month())
        };
        if matches {
            return Some(candidate - base);
        }
    }
    None
}
pub fn clear(t: &mut Task) {
    t.start = None;
    t.due = None;
    t.alert = None;
    t.repeat = 0;
    t.repeat_end = RepeatEnd::Never;
    t.notified = false;
    t.snooze = None;
    t.all_day = false;
    t.persistent = false;
    t.interval = 0;
    t.review_step = 0;
}
pub fn summary(t: &Task) -> String {
    let fmt = if t.all_day {
        "%Y/%m/%d"
    } else {
        "%Y/%m/%d %H:%M"
    };
    match (t.start, t.due) {
        (Some(a), Some(b)) => format!(
            "{} – {}",
            a.format(fmt),
            b.format(if !t.all_day && a.date() == b.date() {
                "%H:%M"
            } else {
                fmt
            })
        ),
        (Some(a), None) => format!("开始 {}", a.format(fmt)),
        (_, Some(b)) => b.format(fmt).to_string(),
        _ => "日期与提醒".into(),
    }
}
pub fn alarm(m: Option<i64>) -> String {
    match m {
        None => "不提醒".into(),
        Some(0) => "准时".into(),
        Some(60) => "提前 1 小时".into(),
        Some(1440) => "提前 1 天".into(),
        Some(n) => format!("提前 {n} 分钟"),
    }
}

struct Cell {
    date: NaiveDate,
    caption: String,
    work: Option<bool>,
    festival: bool,
}
fn month_cells(month: NaiveDate) -> Vec<Cell> {
    let first = month.with_day(1).unwrap();
    let monday = first - Duration::days(first.weekday().num_days_from_monday() as i64);
    (0..42)
        .map(|i| {
            let date = monday + Duration::days(i);
            let s = solar(date);
            let l = s.get_lunar_day();
            let festival = l
                .get_festival()
                .map(|f| f.get_name())
                .or_else(|| s.get_festival().map(|f| f.get_name()));
            let caption = festival.clone().unwrap_or_else(|| {
                if l.get_day() == 1 {
                    l.get_lunar_month().get_name()
                } else {
                    l.get_name()
                }
            });
            Cell {
                date,
                caption: caption.chars().take(4).collect(),
                festival: festival.is_some(),
                work: s.get_legal_holiday().map(|h| h.is_work()),
            }
        })
        .collect()
}
#[derive(PartialEq, Clone, Copy)]
enum Menu {
    Closed,
    Time(usize),
    Alarm,
    Repeat,
    End,
    EndDate,
    EndCount,
}
fn repeat_text(rule: usize, d: NaiveDate, interval: u16) -> String {
    match rule {
        0 => "重复".into(),
        3 => format!(
            "每周的周{}",
            WEEK[d.weekday().num_days_from_monday() as usize]
        ),
        4 => format!("每月{}日", d.day()),
        5 => format!("每年{}月{}日", d.month(), d.day()),
        11 => format!("每 {} 天", interval.max(1)),
        _ => REPEAT[rule].into(),
    }
}
fn end_text(end: RepeatEnd) -> String {
    match end {
        RepeatEnd::Never => "永不结束".into(),
        RepeatEnd::Until(d) => format!("直到{}", d.format("%Y/%m/%d")),
        RepeatEnd::Count(n) => format!("重复{n}次后结束"),
    }
}
pub struct Picker {
    days: [NaiveDate; 2],
    times: [String; 2],
    range: bool,
    all: bool,
    endpoint: usize,
    month: NaiveDate,
    cells: Vec<Cell>,
    menu: Menu,
    alert: Option<i64>,
    persistent: bool,
    repeat: usize,
    interval: u16,
    end: RepeatEnd,
    count: String,
    end_calendar: Option<(NaiveDate, Vec<Cell>)>,
    custom: i64,
    scroll_time: bool,
    auto_alarm: bool,
}
impl Picker {
    fn new(t: &Task, now: NaiveDateTime) -> Self {
        let a = t
            .start
            .or(t.due)
            .unwrap_or_else(|| now.date().and_hms_opt(9, 0, 0).unwrap());
        let b = if t.start.is_some() { t.due } else { None }.unwrap_or(a + Duration::hours(1));
        Self {
            days: [a.date(), b.date()],
            times: [a, b].map(|d| d.format("%H:%M").to_string()),
            range: t.start.is_some() && t.due.is_some(),
            all: t.all_day || t.start.or(t.due).is_none(),
            endpoint: 0,
            month: a.date(),
            cells: month_cells(a.date()),
            menu: Menu::Closed,
            alert: t.alert,
            persistent: t.persistent,
            repeat: t.repeat,
            interval: t.interval.max(1),
            end: t.repeat_end,
            count: String::new(),
            end_calendar: None,
            custom: t
                .alert
                .filter(|n| ![0, 5, 30, 60, 1440].contains(n))
                .unwrap_or(15),
            scroll_time: true,
            auto_alarm: t.start.or(t.due).is_none() && t.alert.is_none(),
        }
    }
    fn values(&self) -> Result<(NaiveDateTime, Option<NaiveDateTime>)> {
        let time = |i: usize| -> Result<_> {
            Ok(if self.all {
                self.days[i]
                    .and_hms_opt(if i == 0 { 0 } else { 23 }, if i == 0 { 0 } else { 59 }, 0)
                    .unwrap()
            } else {
                self.days[i].and_time(
                    NaiveTime::parse_from_str(&self.times[i], "%H:%M")
                        .map_err(|_| "请输入有效时间，如 09:30")?,
                )
            })
        };
        let a = time(0)?;
        let b = self.range.then(|| time(1)).transpose()?;
        if b.is_some_and(|end| end < a) {
            return Err("结束时间不能早于开始时间".into());
        }
        if self.repeat != 0 && matches!(self.end, RepeatEnd::Until(d) if d < a.date()) {
            return Err("重复结束日期不能早于开始日期".into());
        }
        Ok((a, b))
    }
    fn save(&self, t: &mut Task) -> Result<()> {
        let (a, b) = self.values()?;
        let old = (t.start, t.due, t.alert, t.persistent, t.all_day);
        if self.range || (t.start.is_some() && t.due.is_none()) {
            t.start = Some(a);
            t.due = b;
        } else {
            t.start = None;
            t.due = Some(a);
        }
        t.all_day = self.all;
        t.alert = self.alert;
        t.persistent = self.alert.is_some() && self.persistent;
        if old != (t.start, t.due, t.alert, t.persistent, t.all_day) {
            t.notified = false;
            t.snooze = None;
        }
        if t.repeat != self.repeat {
            t.review_step = 0;
        }
        t.repeat = self.repeat;
        t.repeat_end = if self.repeat == 0 {
            RepeatEnd::Never
        } else {
            self.end
        };
        t.interval = if self.repeat == 11 { self.interval } else { 0 };
        Ok(())
    }
    fn browse(&mut self, date: NaiveDate) {
        if !(1900..=2199).contains(&date.year()) {
            return;
        }
        if date.year() != self.month.year() || date.month() != self.month.month() {
            self.cells = month_cells(date);
        }
        self.month = date;
    }
    fn pick(&mut self, date: NaiveDate) {
        if self.endpoint == 0 {
            self.days[1] += date - self.days[0];
        }
        self.days[self.endpoint] = date;
        self.browse(date);
    }
    fn calendar(&mut self, ui: &mut Ui, today: NaiveDate) {
        ui.horizontal(|ui| {
            for (name, n) in [("今天", 0), ("明天", 1), ("一周后", 7), ("今晚", 0)] {
                if ui
                    .add_sized([68., 27.], Button::new(name).frame(false))
                    .clicked()
                {
                    self.pick(today + Duration::days(n));
                    if name == "今晚" {
                        self.all = false;
                        self.times[self.endpoint] = "20:00".into();
                    }
                }
            }
        });
        if let Some(d) = Self::grid(
            ui,
            today,
            &mut self.month,
            &mut self.cells,
            self.days[0],
            self.range.then_some(self.days[1]),
            None,
        ) {
            self.pick(d);
        }
    }
    fn grid(
        ui: &mut Ui,
        today: NaiveDate,
        month: &mut NaiveDate,
        cells: &mut Vec<Cell>,
        selected_day: NaiveDate,
        last: Option<NaiveDate>,
        minimum: Option<NaiveDate>,
    ) -> Option<NaiveDate> {
        let mut target = *month;
        ui.horizontal(|ui| {
            ui.add_sized(
                [175., 25.],
                Label::new(
                    RichText::new(month.format("%Y年%-m月").to_string())
                        .strong()
                        .size(16.),
                ),
            );
            if ui.button("<").clicked() {
                target = *month - Months::new(1);
            }
            if ui.button("今").clicked() {
                target = today;
            }
            if ui.button(">").clicked() {
                target = *month + Months::new(1);
            }
        });
        if target != *month && (1900..=2199).contains(&target.year()) {
            *month = target;
            *cells = month_cells(target);
        }
        let (r, _) = ui.allocate_exact_size(vec2(294., 248.), Sense::hover());
        let mut picked = None;
        for (i, name) in WEEK.iter().enumerate() {
            ui.painter().text(
                r.min + vec2(21. + 42. * i as f32, 10.),
                Align2::CENTER_CENTER,
                name,
                FontId::proportional(12.),
                DIM,
            );
        }
        for (i, cell) in cells.iter().enumerate() {
            let d = cell.date;
            let p = r.min + vec2(21. + 42. * (i % 7) as f32, 39. + 38. * (i / 7) as f32);
            let rect = Rect::from_center_size(p, vec2(42., 38.));
            let response = ui
                .interact(rect, ui.id().with(d), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            let disabled = minimum.is_some_and(|min| d < min);
            if response.clicked() && !disabled {
                picked = Some(d);
            }
            let painter = ui.painter();
            let selected = d == selected_day || last == Some(d);
            if selected {
                painter.circle_filled(p, 18., BLUE);
            } else if response.hovered() && !disabled
                || last.is_some_and(|end| selected_day < d && d < end)
            {
                painter.rect_filled(rect, 5., Color32::from_rgb(49, 61, 88));
            }
            let color = if selected {
                Color32::WHITE
            } else if d == today {
                LINK
            } else if disabled || d.month() != month.month() {
                Color32::from_gray(120)
            } else {
                Color32::from_gray(233)
            };
            painter.text(
                p - vec2(0., 6.),
                Align2::CENTER_CENTER,
                d.day(),
                FontId::proportional(14.),
                color,
            );
            painter.text(
                p + vec2(0., 8.),
                Align2::CENTER_CENTER,
                &cell.caption,
                FontId::proportional(9.),
                if cell.festival && !selected {
                    Color32::from_rgb(255, 183, 81)
                } else {
                    color
                },
            );
            if let Some(work) = cell.work {
                let q = p + vec2(14., -11.);
                painter.circle_filled(
                    q,
                    6.,
                    if work {
                        RED
                    } else {
                        Color32::from_rgb(17, 131, 102)
                    },
                );
                painter.text(
                    q,
                    Align2::CENTER_CENTER,
                    if work { "班" } else { "休" },
                    FontId::proportional(9.),
                    Color32::WHITE,
                );
            }
        }
        picked
    }
    fn row(&mut self, ui: &mut Ui, label: String, menu: Menu) {
        let active = match menu {
            Menu::Time(_) => !self.all,
            Menu::Alarm => self.alert.is_some(),
            Menu::Repeat => self.repeat != 0,
            Menu::End => self.end != RepeatEnd::Never,
            _ => false,
        };
        let (r, _) = ui.allocate_exact_size(vec2(294., 36.), Sense::hover());
        let can_clear = menu == Menu::End && active;
        let mut hit = r;
        if can_clear {
            hit.max.x -= 34.;
        }
        let response = ui
            .interact(hit, ui.next_auto_id().with("option"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let p = ui.painter();
        let c = r.left_center() + vec2(17., 0.);
        if response.hovered() || self.menu == menu {
            p.rect_filled(r, 8., Color32::from_gray(48));
        }
        let color = if active {
            LINK
        } else {
            Color32::from_gray(210)
        };
        let stroke = Stroke::new(1.5_f32, color);
        let line = |x, y, a, b| {
            p.line_segment([c + vec2(x, y), c + vec2(a, b)], stroke);
        };
        match menu {
            Menu::Time(_) | Menu::Alarm => {
                p.circle_stroke(c, 7., stroke);
                line(0., -4., 0., 0.);
                line(0., 0., 3., 1.);
                if menu == Menu::Alarm {
                    for s in [-1., 1.] {
                        line(s * 5., -9., s * 9., -5.);
                        line(s * 4., 6., s * 6., 8.);
                    }
                }
            }
            _ => {
                for s in [-1., 1.] {
                    line(-7. * s, 0., -7. * s, -3. * s);
                    line(-7. * s, -3. * s, -5. * s, -5. * s);
                    line(-5. * s, -5. * s, 6. * s, -5. * s);
                    line(6. * s, -5. * s, 3. * s, -8. * s);
                    line(6. * s, -5. * s, 3. * s, -2. * s);
                }
                if menu == Menu::End {
                    p.circle_filled(c + vec2(6., 5.), 3., color);
                }
            }
        }
        p.text(
            c + vec2(20., 0.),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(15.),
            color,
        );
        let x = r.right_center() - vec2(17., 0.);
        if can_clear {
            p.text(
                x,
                Align2::CENTER_CENTER,
                "×",
                FontId::proportional(19.),
                DIM,
            );
            if ui
                .interact(
                    Rect::from_center_size(x, vec2(32., 32.)),
                    ui.id().with("reset-limit"),
                    Sense::click(),
                )
                .on_hover_text("恢复永不结束")
                .clicked()
            {
                self.end = RepeatEnd::Never;
                self.menu = Menu::Closed;
            }
        } else {
            p.add(Shape::line(
                vec![x + vec2(-2., -5.), x + vec2(3., 0.), x + vec2(-2., 5.)],
                Stroke::new(1_f32, DIM),
            ));
        }
        if response.clicked() {
            self.scroll_time = true;
            self.menu = if self.menu == menu {
                Menu::Closed
            } else {
                menu
            };
            if self.menu != Menu::Closed {
                response.scroll_to_me(Some(Align::Center));
            }
        }
    }
    fn times(&mut self, ui: &mut Ui, i: usize) {
        ui.horizontal(|ui| {
            ui.label("时间");
            ui.add(TextEdit::singleline(&mut self.times[i]).desired_width(90.));
            if ui.button("完成").clicked() {
                self.menu = Menu::Closed;
            }
            if ui.button("清除时间").clicked() {
                self.all = true;
                self.menu = Menu::Closed;
            }
        });
        let index = NaiveTime::parse_from_str(&self.times[i], "%H:%M")
            .ok()
            .map_or(18, |t| (t - NaiveTime::MIN).num_minutes() / 30);
        let mut scroll = ScrollArea::vertical()
            .id_salt(("hours", i))
            .max_height(154.);
        if std::mem::take(&mut self.scroll_time) {
            scroll = scroll.vertical_scroll_offset((index - 2).max(0) as f32 * 27.);
        }
        scroll.show(ui, |ui| {
            for n in 0..48 {
                let text = format!("{:02}:{:02}", n / 2, n % 2 * 30);
                if ui
                    .add_sized(
                        [274., 23.],
                        Button::new(&text).selected(self.times[i] == text),
                    )
                    .clicked()
                {
                    self.times[i] = text;
                    self.menu = Menu::Closed;
                }
            }
        });
    }
    fn alarms(&mut self, ui: &mut Ui) {
        for m in [None, Some(0), Some(5), Some(30), Some(60), Some(1440)] {
            if ui.selectable_value(&mut self.alert, m, alarm(m)).clicked() {
                self.auto_alarm = false;
            }
        }
        ui.horizontal(|ui| {
            if ui
                .selectable_label(self.alert == Some(self.custom), "自定义")
                .clicked()
                || ui
                    .add(
                        DragValue::new(&mut self.custom)
                            .range(1..=525600)
                            .suffix(" 分钟前"),
                    )
                    .changed()
            {
                self.auto_alarm = false;
                self.alert = Some(self.custom);
            }
        });
        ui.add_enabled(
            self.alert.is_some(),
            Checkbox::new(&mut self.persistent, "持续提醒 · 可每 5 分钟再提醒"),
        );
        if self.alert.is_none() {
            self.persistent = false;
        }
        if ui.button("完成").clicked() {
            self.menu = Menu::Closed;
        }
    }
    fn repeats(&mut self, ui: &mut Ui) {
        let d = self.days[0];
        for k in [0, 1, 3, 4, 5, 2, 6, 7, 8, 9, 10, 11] {
            let label = match k {
                3 => format!(
                    "每周（周{}）",
                    WEEK[d.weekday().num_days_from_monday() as usize]
                ),
                4 => format!("每月（{}日）", d.day()),
                5 => format!("每年（{}月{}日）", d.month(), d.day()),
                _ => REPEAT[k].into(),
            };
            if ui.selectable_value(&mut self.repeat, k, label).clicked() {
                if k == 0 {
                    self.end = RepeatEnd::Never;
                }
                self.menu = Menu::Closed;
            }
        }
    }
    fn body(&mut self, ui: &mut Ui, today: NaiveDate) {
        ui.horizontal(|ui| {
            for (range, label) in [(false, "日期"), (true, "时间段")] {
                if ui
                    .add_sized(
                        [144., 29.],
                        Button::new(label).selected(range == self.range),
                    )
                    .clicked()
                {
                    self.range = range;
                    self.endpoint = 0;
                    self.browse(self.days[0]);
                    self.menu = Menu::Closed;
                }
            }
        });
        if self.range {
            ui.horizontal(|ui| {
                for i in 0..2 {
                    if ui
                        .selectable_label(
                            self.endpoint == i,
                            format!(
                                "{} {}",
                                ["开始", "结束"][i],
                                self.days[i].format("%Y/%m/%d")
                            ),
                        )
                        .clicked()
                    {
                        self.endpoint = i;
                        self.browse(self.days[i]);
                        self.menu = Menu::Closed;
                    }
                }
            });
            if ui.checkbox(&mut self.all, "全天").changed() {
                self.menu = Menu::Closed;
            }
        }
        self.calendar(ui, today);
        if !self.range || !self.all {
            for i in 0..=self.range as usize {
                let name = if self.range {
                    ["开始时间", "结束时间"][i]
                } else {
                    "时间"
                };
                self.row(
                    ui,
                    if self.all {
                        name.into()
                    } else if self.range {
                        format!("{name}  {}", self.times[i])
                    } else {
                        self.times[i].clone()
                    },
                    Menu::Time(i),
                );
                if self.menu == Menu::Time(i) {
                    self.all = false;
                    self.times(ui, i);
                }
            }
        }
        if self.auto_alarm {
            self.alert = (!self.all).then_some(0);
        }
        self.row(
            ui,
            if self.alert.is_none() {
                if self.all {
                    "提醒".into()
                } else {
                    "不提醒".into()
                }
            } else {
                format!(
                    "{}{}",
                    alarm(self.alert),
                    if self.persistent { " · 持续" } else { "" }
                )
            },
            Menu::Alarm,
        );
        if self.menu == Menu::Alarm {
            self.alarms(ui);
        }
        self.row(
            ui,
            repeat_text(self.repeat, self.days[0], self.interval),
            Menu::Repeat,
        );
        if self.menu == Menu::Repeat {
            self.repeats(ui);
        }
        if self.repeat == 11 {
            ui.horizontal(|ui| {
                ui.label("每隔");
                ui.add(
                    DragValue::new(&mut self.interval)
                        .range(1..=3650)
                        .suffix(" 天"),
                );
            });
        }
        if self.repeat > 0 {
            self.row(ui, end_text(self.end), Menu::End);
            match self.menu {
                Menu::End => {
                    for (i, label) in ["永不结束", "按日期结束", "按次数结束"].iter().enumerate()
                    {
                        let selected = match self.end {
                            RepeatEnd::Never => 0,
                            RepeatEnd::Until(_) => 1,
                            RepeatEnd::Count(_) => 2,
                        };
                        if ui.selectable_label(selected == i, *label).clicked() {
                            match i {
                                0 => {
                                    self.end = RepeatEnd::Never;
                                    self.menu = Menu::Closed;
                                }
                                1 => {
                                    let date = match self.end {
                                        RepeatEnd::Until(d) => d,
                                        _ => self.days[0] + Duration::days(7),
                                    };
                                    self.end_calendar = Some((date, month_cells(date)));
                                    self.menu = Menu::EndDate;
                                }
                                _ => {
                                    self.count = match self.end {
                                        RepeatEnd::Count(n) => n.to_string(),
                                        _ => "2".into(),
                                    };
                                    self.menu = Menu::EndCount;
                                }
                            }
                            ui.scroll_to_cursor(Some(Align::Center));
                        }
                    }
                }
                Menu::EndDate => {
                    let selected = match self.end {
                        RepeatEnd::Until(d) => d,
                        _ => self.days[0] + Duration::days(7),
                    };
                    let (month, cells) = self
                        .end_calendar
                        .get_or_insert_with(|| (selected, month_cells(selected)));
                    ui.push_id("end-calendar", |ui| {
                        ui.label("选择结束日期（含当天）");
                        if let Some(day) =
                            Self::grid(ui, today, month, cells, selected, None, Some(self.days[0]))
                        {
                            self.end = RepeatEnd::Until(day);
                            self.menu = Menu::Closed;
                        }
                        if ui.button("取消").clicked() {
                            self.menu = Menu::Closed;
                        }
                    });
                }
                Menu::EndCount => {
                    ui.horizontal(|ui| {
                        ui.add(
                            TextEdit::singleline(&mut self.count)
                                .desired_width(96.)
                                .char_limit(9),
                        );
                        ui.label("次后结束（不含本次）");
                    });
                    let count = self.count.trim().parse::<u32>().ok().filter(|n| *n > 0);
                    if count.is_none() {
                        ui.colored_label(RED, "请输入正整数");
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(count.is_some(), Button::new("确定").fill(BLUE))
                            .clicked()
                        {
                            self.end = RepeatEnd::Count(count.unwrap());
                            self.menu = Menu::Closed;
                        }
                        if ui.button("取消").clicked() {
                            self.menu = Menu::Closed;
                        }
                    });
                }
                _ => {}
            }
        }
        if self.all && self.alert.is_some() {
            ui.weak("全天提醒以首日 00:00 为准");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(s: &str) -> NaiveDateTime {
        read_date(s).unwrap()
    }
    #[test]
    fn draft_range_and_clear() {
        let now = at("2027-01-13 12:00");
        let mut t = Task::default();
        let mut p = Picker::new(&t, now);
        assert_eq!(p.cells.len(), 42);
        assert_eq!(p.cells[0].date.weekday().number_from_monday(), 1);
        p.range = true;
        p.all = false;
        p.times = ["23:00".into(), "08:15".into()];
        assert!(p.save(&mut t).is_err());
        assert!(t.start.is_none());
        p.endpoint = 1;
        p.pick(now.date() + Duration::days(1));
        p.alert = Some(37);
        p.persistent = true;
        p.save(&mut t).unwrap();
        assert_eq!(t.due, Some(at("2027-01-14 08:15")));
        assert!(t.ringing(at("2027-01-13 22:23")));
        t.snooze = Some(at("2027-01-13 22:28"));
        assert!(!t.ringing(at("2027-01-13 22:27")));
        assert!(t.ringing(at("2027-01-13 22:28")));
        clear(&mut t);
        assert!(t == Task::default());
    }
    #[test]
    fn special_repeats() {
        let base = at("2024-02-10 09:00");
        for (rule, expected) in [
            (8, "2024-03-10 09:00"),
            (9, "2025-01-29 09:00"),
            (11, "2024-02-13 09:00"),
            (10, "2024-02-11 09:00"),
            (6, "2024-02-18 09:00"),
            (7, "2024-02-11 09:00"),
        ] {
            let mut data = Data::default();
            let id = data.add(Task {
                due: Some(base),
                repeat: rule,
                interval: 3,
                ..Default::default()
            });
            data.toggle(id, base);
            assert_eq!(data.tasks[1].due, Some(at(expected)), "rule {rule}");
        }
    }
    #[test]
    fn repeat_limits() {
        let base = at("2026-12-13 21:00");
        assert_eq!(repeat_text(3, base.date(), 1), "每周的周日");
        for (end, total) in [
            (RepeatEnd::Count(4), 5),
            (RepeatEnd::Until(at("2026-12-20 00:00").date()), 2),
            (RepeatEnd::Until(base.date()), 1),
        ] {
            let mut t = Task::default();
            let mut p = Picker::new(&t, base);
            p.repeat = 3;
            p.end = end;
            p.save(&mut t).unwrap();
            let restored: Task = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
            assert_eq!(Picker::new(&restored, base).end, end);
            let mut data = Data::default();
            data.add(restored);
            for i in 0..total {
                let id = data.tasks[i].id;
                data.toggle(id, base + Duration::weeks(i as i64));
            }
            assert_eq!(data.tasks.len(), total);
            assert!(data
                .tasks
                .iter()
                .all(|t| t.repeat == 0 && t.repeat_end == RepeatEnd::Never));
        }
    }
    #[test]
    fn render_picker_modes() {
        let ctx = Context::default();
        let now = at("2027-01-13 12:00");
        let mut t = Task::default();
        let mut state = Some(Picker::new(&t, now));
        state.as_mut().unwrap().repeat = 3;
        for menu in [
            Menu::Time(0),
            Menu::Repeat,
            Menu::Alarm,
            Menu::End,
            Menu::EndDate,
            Menu::EndCount,
            Menu::Closed,
        ] {
            state.as_mut().unwrap().menu = menu;
            let _ = ctx.run(Default::default(), |ctx| {
                CentralPanel::default().show(ctx, |ui| editor(ui, &mut t, &mut state, now));
            });
        }
        assert!(t == Task::default());
    }
}

pub fn editor(ui: &mut Ui, t: &mut Task, state: &mut Option<Picker>, now: NaiveDateTime) {
    let color = if t.start.or(t.due).is_some() {
        LINK
    } else {
        DIM
    };
    let mut text = summary(t);
    if t.alert.is_some() {
        text.push_str(&format!(" · {}", alarm(t.alert)));
    }
    if t.repeat != 0 {
        text.push_str(&format!(
            " · {}",
            repeat_text(
                t.repeat,
                t.start.or(t.due).unwrap_or(now).date(),
                t.interval
            )
        ));
        if t.repeat_end != RepeatEnd::Never {
            text.push_str(&format!(" · {}", end_text(t.repeat_end)));
        }
    }
    let (rect, calendar) = ui.allocate_exact_size(vec2(18., 22.), Sense::click());
    icon(ui.painter(), rect.center(), &View::Calendar, color);
    let label = ui.add(
        Label::new(RichText::new(&text).color(color))
            .truncate()
            .sense(Sense::click()),
    );
    let anchor = calendar
        .union(label)
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(text);
    if anchor.clicked() {
        *state = if state.is_some() {
            None
        } else {
            Some(Picker::new(t, now))
        };
    }
    let Some(p) = state else {
        return;
    };
    let mut close = false;
    let area = Area::new(ui.id().with(("schedule", t.id)))
        .order(Order::Foreground)
        .fixed_pos(anchor.rect.left_bottom() + vec2(0., 4.))
        .show(ui.ctx(), |ui| {
            Frame::popup(ui.style())
                .fill(Color32::from_gray(36))
                .corner_radius(14)
                .inner_margin(12)
                .show(ui, |ui| {
                    ui.set_width(300.);
                    ui.spacing_mut().item_spacing = vec2(6., 4.);
                    ui.visuals_mut().selection.bg_fill = BLUE;
                    ScrollArea::vertical()
                        .max_height(
                            (ui.ctx().screen_rect().height() - anchor.rect.bottom() - 108.)
                                .max(160.),
                        )
                        .show(ui, |ui| p.body(ui, now.date()));
                    let valid = p.values();
                    if let Err(e) = &valid {
                        ui.colored_label(RED, e.to_string());
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                valid.is_ok() && !matches!(p.menu, Menu::EndCount | Menu::EndDate),
                                Button::new(RichText::new("确定").color(Color32::WHITE))
                                    .fill(BLUE)
                                    .min_size(vec2(132., 30.)),
                            )
                            .clicked()
                        {
                            close = p.save(t).is_ok();
                        }
                        if ui.add_sized([76., 30.], Button::new("清除")).clicked() {
                            clear(t);
                            close = true;
                        }
                        if ui.add_sized([76., 30.], Button::new("取消")).clicked() {
                            close = true;
                        }
                    });
                });
        });
    if close
        || ui.input(|i| i.key_pressed(Key::Escape))
        || (!anchor.clicked() && area.response.clicked_elsewhere())
    {
        *state = None;
    }
}
