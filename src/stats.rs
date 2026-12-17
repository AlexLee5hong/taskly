use super::*;
use chrono::{Datelike, Duration, Timelike};
use std::collections::BTreeMap;

/// 统计页顶部三分页，对应参考图的 总览 / 任务 / 专注。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Tab {
    #[default]
    Overview,
    Tasks,
    Focus,
}

const GAP: f32 = 14.;

/// 涨/跌/持平的语义色由当前皮肤决定，纯计算函数只返回语气，渲染时再取色。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tone {
    Up,
    Down,
    Flat,
}

fn tone_color(ui: &Ui, tone: Tone) -> Color32 {
    match tone {
        Tone::Up => priority_colors(ui)[0],
        Tone::Down => ui.visuals().error_fg_color,
        Tone::Flat => dim(ui),
    }
}

/// 图例 / 圆环共用的分类色板，跟随皮肤的强调色与语义色。
fn palette(ui: &Ui) -> [Color32; 6] {
    let v = ui.visuals();
    let pc = priority_colors(ui);
    [
        accent(ui),
        v.warn_fg_color,
        pc[0],
        v.error_fg_color,
        if v.dark_mode { rgb(0xca87f1) } else { rgb(0x8340ac) },
        if v.dark_mode { rgb(0x56b6d6) } else { rgb(0x0f6f8c) },
    ]
}

#[derive(Clone, Copy, PartialEq)]
enum ChartKind {
    Line,
    Bar,
}

#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Count,
    Seconds,
}

/// 对齐 1 分钟左右到整分钟的 y 轴刻度：4 等分网格，上限取"整齐"的步长。
fn axis_max(raw: f32, unit: Unit) -> f32 {
    let raw = raw.max(0.);
    let step_raw = raw / 4.;
    let steps: &[f32] = match unit {
        Unit::Count => &[1., 2., 4., 5., 10., 20., 40., 50., 100., 200., 400., 500., 1000., 2000., 5000.],
        Unit::Seconds => &[60., 120., 300., 600., 900., 1800., 3600., 7200., 10800., 21600., 43200., 86400.],
    };
    let step = steps
        .iter()
        .copied()
        .find(|s| *s >= step_raw)
        .unwrap_or(*steps.last().unwrap());
    step * 4.
}

fn is_done(t: &Task) -> bool {
    t.done && !t.abandoned && !t.note
}

fn is_open(t: &Task) -> bool {
    !t.done && !t.abandoned && !t.note
}

fn done_on(data: &Data, day: NaiveDate) -> usize {
    data.tasks
        .iter()
        .filter(|t| is_done(t) && t.done_at.is_some_and(|d| d.date() == day))
        .count()
}

fn done_range(data: &Data, from: NaiveDate, to: NaiveDate) -> usize {
    data.tasks
        .iter()
        .filter(|t| {
            is_done(t)
                && t.done_at.is_some_and(|d| {
                    let day = d.date();
                    day >= from && day <= to
                })
        })
        .count()
}

/// 某天的专注总时长（秒）与完整番茄数。
fn focus_on(data: &Data, day: NaiveDate) -> (u64, usize) {
    let mut secs = 0u64;
    let mut pomo = 0usize;
    for s in &data.sessions {
        if s.start.date() == day {
            secs += u64::from(s.secs);
            pomo += usize::from(s.pomodoro && s.complete);
        }
    }
    (secs, pomo)
}

fn focus_days(data: &Data) -> usize {
    let days: BTreeSet<NaiveDate> = data.sessions.iter().map(|s| s.start.date()).collect();
    days.len()
}

/// 已完成的按清单归类（收集箱归一起），数量降序。
fn done_by_list(data: &Data) -> Vec<(String, f32)> {
    let mut map: BTreeMap<String, usize> = BTreeMap::new();
    for t in data.tasks.iter().filter(|t| is_done(t)) {
        let name = if t.list.trim().is_empty() {
            "收集箱".to_string()
        } else {
            t.list.clone()
        };
        *map.entry(name).or_default() += 1;
    }
    let mut v: Vec<(String, usize)> = map.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v.into_iter().map(|(n, c)| (n, c as f32)).collect()
}

/// 专注时长按关联任务所在清单归类，未关联任务的单独列出。
fn focus_by_list(data: &Data) -> Vec<(String, f32)> {
    let mut map: BTreeMap<String, u64> = BTreeMap::new();
    for s in &data.sessions {
        let name = match data.get(s.task) {
            Some(t) if t.list.trim().is_empty() => "收集箱".to_string(),
            Some(t) => t.list.clone(),
            None => "未关联任务".to_string(),
        };
        *map.entry(name).or_default() += u64::from(s.secs);
    }
    let mut v: Vec<(String, u64)> = map.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v.into_iter().map(|(n, s)| (n, s as f32)).collect()
}

fn last_days(today: NaiveDate, n: i64) -> Vec<NaiveDate> {
    (0..n).rev().map(|i| today - Duration::days(i)).collect()
}

fn day_label(day: NaiveDate, today: NaiveDate) -> String {
    if day == today {
        "今天".into()
    } else {
        format!("{}日", day.day())
    }
}

/// "↑ 比前一天多 2 个" / "↓ 比前一天少 10m" / "与前一天持平"。
fn compare_text(cur: u64, prev: u64, span: &str, is_time: bool) -> (String, Tone) {
    if cur == prev {
        return (format!("与{span}持平"), Tone::Flat);
    }
    let up = cur > prev;
    let diff = if up { cur - prev } else { prev - cur };
    let amount = if is_time {
        clock(diff)
    } else {
        format!("{diff} 个")
    };
    let text = format!(
        "{} 比{span}{} {amount}",
        if up { "↑" } else { "↓" },
        if up { "多" } else { "少" }
    );
    (text, if up { Tone::Up } else { Tone::Down })
}

/// 统一卡片容器：暗色 / 浅色皮肤下的抬升底色，固定宽高，内容自己在里面排。
fn card<R>(ui: &mut Ui, w: f32, h: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let fill = ui.visuals().faint_bg_color;
    Frame::new()
        .fill(fill)
        .corner_radius(10.)
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width((w - 32.).max(20.));
            ui.set_height((h - 32.).max(20.));
            // 卡片常放在 ui.horizontal 里，Frame 会继承父级的横向布局；
            // 显式切回纵向，否则卡内的标题、图表等会横向并排把卡片撑出屏幕。
            ui.vertical(|ui| add(ui)).inner
        })
        .inner
}

fn card_head(ui: &mut Ui, w: f32, title: &str, right: Option<&str>) {
    let (r, _) = ui.allocate_exact_size(vec2(w, 22.), Sense::hover());
    let (title_color, pill_fill, sub_color) = (ink(ui), ui.visuals().widgets.inactive.weak_bg_fill, dim(ui));
    let p = ui.painter();
    p.text(
        pos2(r.left(), r.center().y),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(14.),
        title_color,
    );
    if let Some(text) = right {
        let g = p.layout_no_wrap(text.to_owned(), FontId::proportional(11.), sub_color);
        let pill = Rect::from_min_size(
            pos2(r.right() - g.size().x - 16., r.center().y - 10.),
            vec2(g.size().x + 16., 20.),
        );
        p.rect_filled(pill, 10., pill_fill);
        p.galley(
            pos2(pill.left() + 8., pill.center().y - g.size().y / 2.),
            g,
            sub_color,
        );
    }
}

/// 概览卡里的单个大数字：数值 / 说明 / 可选的日环比。
fn stat_block(
    ui: &mut Ui,
    w: f32,
    h: f32,
    value: &str,
    label: &str,
    sub: Option<(&str, Color32)>,
) {
    let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let (accent_color, label_color) = (accent(ui), dim(ui));
    let p = ui.painter();
    let cx = r.center().x;
    p.text(
        pos2(cx, r.top() + h * 0.30),
        Align2::CENTER_CENTER,
        value,
        FontId::proportional(23.),
        accent_color,
    );
    p.text(
        pos2(cx, r.top() + h * 0.62),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(11.5),
        label_color,
    );
    if let Some((text, color)) = sub {
        p.text(
            pos2(cx, r.top() + h * 0.85),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(10.5),
            color,
        );
    }
}

fn chart(
    ui: &mut Ui,
    w: f32,
    h: f32,
    kind: ChartKind,
    labels: &[String],
    values: &[f32],
    unit: Unit,
    color: Color32,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(w, h.max(60.)), Sense::hover());
    let (grid_color, text_color, empty_bar) = (
        line_color(ui),
        dim(ui),
        ui.visuals().widgets.inactive.weak_bg_fill,
    );
    let p = ui.painter();
    let (pad_l, pad_r, pad_t, pad_b) = (38., 10., 6., 20.);
    let plot = Rect::from_min_max(
        pos2(rect.left() + pad_l, rect.top() + pad_t),
        pos2(rect.right() - pad_r, rect.bottom() - pad_b),
    );
    let max = axis_max(values.iter().copied().fold(0f32, f32::max), unit);
    for i in 0..=4 {
        let frac = i as f32 / 4.;
        let y = plot.bottom() - frac * plot.height();
        p.hline(plot.x_range(), y, Stroke::new(1_f32, grid_color));
        let v = max * frac;
        let text = match unit {
            Unit::Count => format!("{}", v.round() as i64),
            Unit::Seconds => clock(v.round() as u64),
        };
        p.text(
            pos2(rect.left() + pad_l - 7., y),
            Align2::RIGHT_CENTER,
            text,
            FontId::proportional(10.5),
            text_color,
        );
    }
    let n = values.len().max(1);
    let slot = plot.width() / n as f32;
    let x_at = |i: usize| plot.left() + slot * (i as f32 + 0.5);
    for (i, lab) in labels.iter().enumerate() {
        if !lab.is_empty() {
            p.text(
                pos2(x_at(i), rect.bottom() - 8.),
                Align2::CENTER_CENTER,
                lab,
                FontId::proportional(10.5),
                text_color,
            );
        }
    }
    match kind {
        ChartKind::Bar => {
            let bw = (slot * 0.34).clamp(4., 16.);
            for (i, &v) in values.iter().enumerate() {
                let x = x_at(i);
                let frac = (v / max).clamp(0., 1.);
                if frac > 0.001 {
                    let top = plot.bottom() - frac * plot.height();
                    p.rect_filled(
                        Rect::from_min_max(pos2(x - bw / 2., top), pos2(x + bw / 2., plot.bottom())),
                        2.,
                        color,
                    );
                } else {
                    // 零值留一小截灰色占位，柱子不显得凭空消失。
                    p.rect_filled(
                        Rect::from_min_max(
                            pos2(x - bw / 2., plot.bottom() - 2.),
                            pos2(x + bw / 2., plot.bottom()),
                        ),
                        1.,
                        empty_bar,
                    );
                }
            }
        }
        ChartKind::Line => {
            let pts: Vec<Pos2> = values
                .iter()
                .enumerate()
                .map(|(i, &v)| {
                    pos2(
                        x_at(i),
                        plot.bottom() - (v / max).clamp(0., 1.) * plot.height(),
                    )
                })
                .collect();
            let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 44);
            for seg in pts.windows(2) {
                let (a, b) = (seg[0], seg[1]);
                if (a.y - plot.bottom()).abs() < 0.5 && (b.y - plot.bottom()).abs() < 0.5 {
                    continue;
                }
                p.add(Shape::convex_polygon(
                    vec![pos2(a.x, plot.bottom()), a, b, pos2(b.x, plot.bottom())],
                    fill,
                    Stroke::NONE,
                ));
            }
            if pts.len() > 1 {
                p.add(Shape::line(pts.clone(), Stroke::new(2_f32, color)));
            }
            for pt in &pts {
                p.circle_filled(*pt, 2.6, color);
            }
        }
    }
}

fn chart_card(
    ui: &mut Ui,
    w: f32,
    h: f32,
    title: &str,
    right: Option<&str>,
    sub: Option<&str>,
    kind: ChartKind,
    unit: Unit,
    labels: &[String],
    values: &[f32],
    color: Color32,
) {
    card_head(ui, w, title, right);
    ui.add_space(4.);
    let mut chart_h = h - 32. - 22. - 4.;
    if let Some(s) = sub {
        let (r, _) = ui.allocate_exact_size(vec2(w, 18.), Sense::hover());
        let sub_color = dim(ui);
        ui.painter().text(
            pos2(r.left(), r.center().y),
            Align2::LEFT_CENTER,
            s,
            FontId::proportional(11.),
            sub_color,
        );
        chart_h -= 18.;
    }
    chart(ui, w, chart_h, kind, labels, values, unit, color);
}

/// 圆环图：parts 已按数值降序，颜色按索引从调色板取。
fn donut(ui: &mut Ui, size: f32, parts: &[(String, f32, Color32)], center: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let (empty_track, text_color, center_color) = (
        ui.visuals().widgets.inactive.weak_bg_fill,
        dim(ui),
        ink(ui),
    );
    let p = ui.painter();
    let c = r.center();
    let rad = size * 0.5 - 10.;
    let total: f32 = parts.iter().map(|x| x.1).sum();
    if total <= 0. {
        p.circle_stroke(c, rad, Stroke::new(16_f32, empty_track));
        p.text(
            c,
            Align2::CENTER_CENTER,
            "暂无数据",
            FontId::proportional(12.5),
            text_color,
        );
        return;
    }
    let thick = 16_f32;
    let mut start = -std::f32::consts::FRAC_PI_2;
    let gap = if parts.len() > 1 { 0.035 } else { 0. };
    for (_, v, col) in parts {
        let sweep = (v / total) * std::f32::consts::TAU;
        let a0 = start + gap * 0.5;
        let a1 = start + sweep - gap * 0.5;
        if a1 > a0 {
            if a1 - a0 >= std::f32::consts::TAU - 0.01 {
                p.circle_stroke(c, rad, Stroke::new(thick, *col));
            } else {
                let steps = (((a1 - a0) / 0.08).ceil() as usize).max(2);
                let pts: Vec<Pos2> = (0..=steps)
                    .map(|i| {
                        let a = a0 + (a1 - a0) * i as f32 / steps as f32;
                        c + vec2(a.cos(), a.sin()) * rad
                    })
                    .collect();
                p.add(Shape::line(pts, Stroke::new(thick, *col)));
            }
        }
        start += sweep;
    }
    p.text(
        c,
        Align2::CENTER_CENTER,
        center,
        FontId::proportional(15.),
        center_color,
    );
}

fn legend_item(ui: &mut Ui, w: f32, name: &str, value: &str, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(w, 22.), Sense::hover());
    let (name_color, value_color) = (ink(ui), dim(ui));
    let p = ui.painter();
    p.circle_filled(pos2(r.left() + 5., r.center().y), 3.5, color);
    let clip = p.with_clip_rect(Rect::from_min_max(
        pos2(r.left() + 14., r.top()),
        pos2(r.right() - 78., r.bottom()),
    ));
    clip.text(
        pos2(r.left() + 14., r.center().y),
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(12.),
        name_color,
    );
    p.text(
        pos2(r.right(), r.center().y),
        Align2::RIGHT_CENTER,
        value,
        FontId::proportional(11.),
        value_color,
    );
}

/// 环形图 + 右侧图例，一张卡片内部用；没有数据时圆环里显示"暂无数据"。
fn donut_card(
    ui: &mut Ui,
    w: f32,
    h: f32,
    title: &str,
    right: Option<&str>,
    parts: &[(String, f32)],
    center: &str,
    format_value: impl Fn(f32) -> String,
    empty_hint: &str,
) {
    card_head(ui, w, title, right);
    ui.add_space(10.);
    let pal = palette(ui);
    let colored: Vec<(String, f32, Color32)> = parts
        .iter()
        .enumerate()
        .map(|(i, (n, v))| (n.clone(), *v, pal[i % pal.len()]))
        .collect();
    let total: f32 = parts.iter().map(|p| p.1).sum();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.;
        let size = 142.0_f32.min(h - 32. - 22. - 10.);
        donut(ui, size, &colored, center);
        ui.vertical(|ui| {
            let legend_w = (w - size - 14.).max(40.);
            if parts.is_empty() {
                ui.add_space(8.);
                let c = dim(ui);
                ui.colored_label(c, empty_hint);
            } else {
                for (i, (name, v)) in parts.iter().take(5).enumerate() {
                    let pct = if total > 0. {
                        v / total * 100.
                    } else {
                        0.
                    };
                    legend_item(
                        ui,
                        legend_w,
                        name,
                        &format!("{} · {:.0}%", format_value(*v), pct),
                        pal[i % pal.len()],
                    );
                }
                if parts.len() > 5 {
                    let c = dim(ui);
                    ui.colored_label(c, format!("其余 {} 项", parts.len() - 5));
                }
            }
        });
    });
}

fn row_start(ui: &mut Ui) -> (f32, f32) {
    let w = ui.available_width();
    (w, ((w - GAP) / 2.).floor())
}

impl App {
    fn stats_header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            ui.add_sized(
                [160., 30.],
                Label::new(RichText::new("统计").heading().strong()).halign(Align::Min),
            );
            let total = ui.available_width();
            let pill_w = 3. * 68. + 2. * 2. + 6.;
            ui.add_space(((total - pill_w) * 0.5).max(0.));
            let pill_fill = ui.visuals().faint_bg_color;
            Frame::new()
                .fill(pill_fill)
                .corner_radius(15.)
                .inner_margin(Margin::symmetric(3, 3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.;
                        for (tab, label) in [
                            (Tab::Overview, "总览"),
                            (Tab::Tasks, "任务"),
                            (Tab::Focus, "专注"),
                        ] {
                            let on = self.stats_tab == tab;
                            let (r, res) = ui.allocate_exact_size(vec2(68., 24.), Sense::click());
                            if on {
                                ui.painter().rect_filled(r, 12., active(ui));
                            } else if res.hovered() {
                                ui.painter().rect_filled(r, 12., hover(ui));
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
                                .clicked()
                            {
                                self.stats_tab = tab;
                            }
                        }
                    });
                });
        });
    }

    pub(super) fn stats_view(&mut self, ui: &mut Ui, now: NaiveDateTime) {
        self.stats_header(ui);
        ui.add_space(10.);
        let today = now.date();
        ScrollArea::vertical()
            .id_salt("stats-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                match self.stats_tab {
                    Tab::Overview => self.stats_overview(ui, today),
                    Tab::Tasks => self.stats_tasks(ui, today),
                    Tab::Focus => self.stats_focus(ui, today),
                }
                ui.add_space(4.);
            });
    }

    fn summary_strip(&mut self, ui: &mut Ui, w: f32) {
        let total_tasks = self.data.tasks.iter().filter(|t| !t.note).count();
        let done = self.data.tasks.iter().filter(|t| is_done(t)).count();
        let lists = self.data.lists.len();
        let fdays = focus_days(&self.data);
        let total_focus = clock(self.data.sessions.iter().map(|s| u64::from(s.secs)).sum());
        card(ui, w, 68., |ui| {
            ui.add_space(8.);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 7.;
                for (val, label) in [
                    (total_tasks.to_string(), "任务"),
                    (done.to_string(), "已完成"),
                    (lists.to_string(), "清单"),
                    (fdays.to_string(), "专注天数"),
                ] {
                    ui.label(RichText::new(val).size(18.).strong().color(ink(ui)));
                    ui.label(RichText::new(label).size(12.).color(dim(ui)));
                    ui.add_space(16.);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("累计专注 {total_focus}"))
                            .size(12.5)
                            .color(accent(ui)),
                    );
                });
            });
        });
    }

    fn overview_metrics(&mut self, ui: &mut Ui, w: f32, today: NaiveDate) {
        card_head(ui, w, "概览", None);
        ui.add_space(6.);
        let st = self.data.stats(today);
        let done_total = self.data.tasks.iter().filter(|t| is_done(t)).count();
        let today_done = done_on(&self.data, today);
        let cw = w / 3.;
        let rows: [[(&str, String); 3]; 2] = [
            [
                ("今日完成", today_done.to_string()),
                ("今日专注", clock(st.today_secs)),
                ("今日番茄", st.today_pomodoros.to_string()),
            ],
            [
                ("总完成", done_total.to_string()),
                ("总专注", clock(st.total_secs)),
                ("总番茄", st.total_pomodoros.to_string()),
            ],
        ];
        for row in rows {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.;
                for (label, val) in row {
                    stat_block(ui, cw, 82., &val, label, None);
                }
            });
        }
    }

    fn stats_overview(&mut self, ui: &mut Ui, today: NaiveDate) {
        let (w, col) = row_start(ui);
        let inner = col - 32.;
        self.summary_strip(ui, w);
        ui.add_space(GAP);
        let days = last_days(today, 7);
        let labels: Vec<String> = days.iter().map(|d| day_label(*d, today)).collect();
        let done_vals: Vec<f32> = days.iter().map(|d| done_on(&self.data, *d) as f32).collect();
        let secs_vals: Vec<f32> = days.iter().map(|d| focus_on(&self.data, *d).0 as f32).collect();
        let pomo_vals: Vec<f32> = days.iter().map(|d| focus_on(&self.data, *d).1 as f32).collect();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            card(ui, col, 240., |ui| self.overview_metrics(ui, inner, today));
            card(ui, col, 240., |ui| {
                let c = accent(ui);
                chart_card(
                    ui,
                    inner,
                    240.,
                    "最近完成趋势",
                    Some("最近 7 天"),
                    None,
                    ChartKind::Line,
                    Unit::Count,
                    &labels,
                    &done_vals,
                    c,
                );
            });
        });
        ui.add_space(GAP);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            card(ui, col, 240., |ui| {
                let c = accent(ui);
                chart_card(
                    ui,
                    inner,
                    240.,
                    "最近专注时长趋势",
                    Some("最近 7 天"),
                    None,
                    ChartKind::Line,
                    Unit::Seconds,
                    &labels,
                    &secs_vals,
                    c,
                );
            });
            card(ui, col, 240., |ui| {
                let c = accent(ui);
                chart_card(
                    ui,
                    inner,
                    240.,
                    "最近番茄数趋势",
                    Some("最近 7 天"),
                    None,
                    ChartKind::Bar,
                    Unit::Count,
                    &labels,
                    &pomo_vals,
                    c,
                );
            });
        });
    }

    fn stats_tasks(&mut self, ui: &mut Ui, today: NaiveDate) {
        let (w, col) = row_start(ui);
        let inner = col - 32.;
        let yday = today - Duration::days(1);
        let done_total = self.data.tasks.iter().filter(|t| is_done(t)).count();
        let open_total = self.data.tasks.iter().filter(|t| is_open(t)).count();
        let today_done = done_on(&self.data, today);
        let yday_done = done_on(&self.data, yday);
        let monday = today - Duration::days(today.weekday().num_days_from_monday() as i64);
        let week_done = done_range(&self.data, monday, today);
        let last_week_done = done_range(&self.data, monday - Duration::days(7), yday - Duration::days(7));
        let rate = if done_total + open_total > 0 {
            done_total as f64 / (done_total + open_total) as f64 * 100.
        } else {
            0.
        };
        let cmp_today = compare_text(today_done as u64, yday_done as u64, "前一天", false);
        let cmp_week = compare_text(week_done as u64, last_week_done as u64, "上周", false);

        // 概览：今日完成 / 本周完成 / 完成率 / 待办中
        card(ui, w, 132., |ui| {
            card_head(ui, w - 32., "概览", None);
            ui.add_space(4.);
            let cw = (w - 32.) / 4.;
            let (today_tone, week_tone) = (tone_color(ui, cmp_today.1), tone_color(ui, cmp_week.1));
            let hint = dim(ui);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.;
                stat_block(
                    ui,
                    cw,
                    74.,
                    &today_done.to_string(),
                    "今日完成",
                    Some((&cmp_today.0, today_tone)),
                );
                stat_block(
                    ui,
                    cw,
                    74.,
                    &week_done.to_string(),
                    "本周完成",
                    Some((&cmp_week.0, week_tone)),
                );
                stat_block(
                    ui,
                    cw,
                    74.,
                    &format!("{rate:.0}%"),
                    "累计完成率",
                    Some(("已完成 / 全部任务", hint)),
                );
                stat_block(
                    ui,
                    cw,
                    74.,
                    &open_total.to_string(),
                    "待办中",
                    Some(("未完成任务", hint)),
                );
            });
        });
        ui.add_space(GAP);

        let days = last_days(today, 7);
        let labels: Vec<String> = days.iter().map(|d| day_label(*d, today)).collect();
        let done_vals: Vec<f32> = days.iter().map(|d| done_on(&self.data, *d) as f32).collect();
        let by_list = done_by_list(&self.data);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            card(ui, col, 240., |ui| {
                let c = accent(ui);
                chart_card(
                    ui,
                    inner,
                    240.,
                    "最近完成趋势",
                    Some("最近 7 天"),
                    None,
                    ChartKind::Line,
                    Unit::Count,
                    &labels,
                    &done_vals,
                    c,
                );
            });
            card(ui, col, 240., |ui| {
                donut_card(
                    ui,
                    inner,
                    240.,
                    "已完成分类统计",
                    Some("按清单"),
                    &by_list,
                    &done_total.to_string(),
                    |v| format!("{} 个", v.round() as usize),
                    "暂无已完成任务",
                );
            });
        });
        ui.add_space(GAP);

        // 待办优先级分布：与四象限 / 旗子同色。
        let open_counts: [usize; 4] = std::array::from_fn(|p| {
            self.data
                .tasks
                .iter()
                .filter(|t| is_open(t) && t.priority.min(3) == p)
                .count()
        });
        let labels_p = ["无优先级", "低", "中", "高"];
        card(ui, w, 200., |ui| {
            let inner_w = w - 32.;
            card_head(ui, inner_w, "待办优先级分布", Some("当前待办"));
            ui.add_space(4.);
            let (track_color, label_color, value_color) = (
                ui.visuals().widgets.inactive.weak_bg_fill,
                dim(ui),
                ink(ui),
            );
            let flag_colors = priority_colors(ui);
            for (i, count) in open_counts.iter().enumerate() {
                let (r, _) = ui.allocate_exact_size(vec2(inner_w, 32.), Sense::hover());
                let p = ui.painter();
                p.text(
                    pos2(r.left(), r.center().y),
                    Align2::LEFT_CENTER,
                    labels_p[i],
                    FontId::proportional(12.),
                    label_color,
                );
                let track = Rect::from_min_max(
                    pos2(r.left() + 64., r.center().y - 6.),
                    pos2(r.right() - 54., r.center().y + 6.),
                );
                p.rect_filled(track, 6., track_color);
                let frac = if open_total > 0 {
                    *count as f32 / open_total as f32
                } else {
                    0.
                };
                if frac > 0. {
                    let fill = Rect::from_min_max(
                        track.min,
                        pos2(
                            track.left() + (track.width() * frac).max(8.),
                            track.bottom(),
                        ),
                    );
                    p.rect_filled(fill, 6., flag_colors[i]);
                }
                p.text(
                    pos2(r.right(), r.center().y),
                    Align2::RIGHT_CENTER,
                    format!("{count} 个"),
                    FontId::proportional(12.),
                    value_color,
                );
            }
        });
    }

    fn stats_focus(&mut self, ui: &mut Ui, today: NaiveDate) {
        let (w, col) = row_start(ui);
        let inner = col - 32.;
        let yday = today - Duration::days(1);
        let st = self.data.stats(today);
        let (today_secs, today_pomo) = focus_on(&self.data, today);
        let (yday_secs, yday_pomo) = focus_on(&self.data, yday);
        let cmp_pomo = compare_text(today_pomo as u64, yday_pomo as u64, "前一天", false);
        let cmp_secs = compare_text(today_secs, yday_secs, "前一天", true);

        // 概览：今日番茄 / 总番茄 / 今日专注时长 / 总专注时长
        card(ui, w, 130., |ui| {
            let inner_w = w - 32.;
            card_head(ui, inner_w, "概览", None);
            ui.add_space(4.);
            let cw = inner_w / 4.;
            let (pomo_tone, secs_tone) = (tone_color(ui, cmp_pomo.1), tone_color(ui, cmp_secs.1));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.;
                stat_block(
                    ui,
                    cw,
                    72.,
                    &today_pomo.to_string(),
                    "今日番茄",
                    Some((&cmp_pomo.0, pomo_tone)),
                );
                stat_block(
                    ui,
                    cw,
                    72.,
                    &st.total_pomodoros.to_string(),
                    "总番茄",
                    None,
                );
                stat_block(
                    ui,
                    cw,
                    72.,
                    &clock(today_secs),
                    "今日专注时长",
                    Some((&cmp_secs.0, secs_tone)),
                );
                stat_block(ui, cw, 72., &clock(st.total_secs), "总专注时长", None);
            });
        });
        ui.add_space(GAP);

        let days = last_days(today, 7);
        let labels: Vec<String> = days.iter().map(|d| day_label(*d, today)).collect();
        let secs_vals: Vec<f32> = days.iter().map(|d| focus_on(&self.data, *d).0 as f32).collect();
        let by_list = focus_by_list(&self.data);
        let week_total: f32 = secs_vals.iter().sum();
        let avg = format!("每日平均：{}", clock((week_total / 7.) as u64));
        let total_focus = if st.total_secs > 0 {
            clock(st.total_secs)
        } else {
            String::new()
        };

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            card(ui, col, 300., |ui| {
                donut_card(
                    ui,
                    inner,
                    300.,
                    "专注详情",
                    Some("按清单"),
                    &by_list,
                    &total_focus,
                    |v| clock(v as u64),
                    "暂无专注记录",
                );
            });
            card(ui, col, 300., |ui| self.focus_recent(ui, inner));
        });
        ui.add_space(GAP);

        // 专注趋势（近 7 天）与最佳专注时间（0–23 点）
        let hours: Vec<f32> = (0..24)
            .map(|h| {
                self.data
                    .sessions
                    .iter()
                    .filter(|s| s.start.hour() == h)
                    .map(|s| u64::from(s.secs))
                    .sum::<u64>() as f32
            })
            .collect();
        let hour_labels: Vec<String> = (0..24)
            .map(|h| {
                if h % 3 == 0 {
                    format!("{h:02}:00")
                } else {
                    String::new()
                }
            })
            .collect();
        let peak = hours
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .filter(|(_, v)| **v > 0.)
            .map(|(h, _)| format!("{h:02}:00 最专注"))
            .unwrap_or_else(|| "暂无".into());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            card(ui, col, 250., |ui| {
                let c = accent(ui);
                chart_card(
                    ui,
                    inner,
                    250.,
                    "专注趋势",
                    Some("最近 7 天"),
                    Some(&avg),
                    ChartKind::Line,
                    Unit::Seconds,
                    &labels,
                    &secs_vals,
                    c,
                );
            });
            card(ui, col, 250., |ui| {
                let c = accent(ui);
                chart_card(
                    ui,
                    inner,
                    250.,
                    "最佳专注时间",
                    Some(&peak),
                    None,
                    ChartKind::Bar,
                    Unit::Seconds,
                    &hour_labels,
                    &hours,
                    c,
                );
            });
        });
        ui.add_space(GAP);

        card(ui, w, 250., |ui| self.focus_heatmap(ui, w - 32., today));
    }

    fn focus_recent(&mut self, ui: &mut Ui, w: f32) {
        let n = self.data.sessions.len();
        let count_label = if n > 0 {
            format!("{n} 条")
        } else {
            "暂无".into()
        };
        card_head(ui, w, "专注记录", Some(count_label.as_str()));
        ui.add_space(4.);
        let mut list: Vec<&Session> = self.data.sessions.iter().collect();
        list.sort_by_key(|s| std::cmp::Reverse(s.start));
        if list.is_empty() {
            ui.add_space(70.);
            let c = dim(ui);
            ui.vertical_centered(|ui| ui.colored_label(c, "还没有专注记录"));
            return;
        }
        let mut jump = None;
        let mut last_day: Option<NaiveDate> = None;
        let mut used = 0f32;
        let avail = 232.;
        for s in list {
            let day = s.start.date();
            let new_day = last_day != Some(day);
            let cost = 34. + if new_day { 17. } else { 0. };
            if used + cost > avail {
                break;
            }
            used += cost;
            if new_day {
                last_day = Some(day);
                let (hr, _) = ui.allocate_exact_size(vec2(w, 17.), Sense::hover());
                let day_color = dim(ui);
                ui.painter().text(
                    pos2(hr.left(), hr.center().y),
                    Align2::LEFT_CENTER,
                    day.format("%Y年%-m月%-d日").to_string(),
                    FontId::proportional(11.),
                    day_color,
                );
            }
            let (row, res) = ui.allocate_exact_size(vec2(w, 34.), Sense::click());
            if res.hovered() {
                ui.painter().rect_filled(row, 6., hover(ui));
            }
            let accent = if s.pomodoro {
                accent(ui)
            } else {
                ui.visuals().warn_fg_color
            };
            let (text_dim, text_ink) = (dim(ui), ink(ui));
            let p = ui.painter();
            let c = pos2(row.left() + 9., row.top() + 17.);
            p.circle_stroke(c, 5., Stroke::new(1.3_f32, accent));
            p.line_segment([c, c + vec2(0., -3.)], Stroke::new(1.2_f32, accent));
            p.line_segment([c, c + vec2(2.2, 1.)], Stroke::new(1.2_f32, accent));
            let title = self
                .data
                .get(s.task)
                .map(|t| t.title.clone())
                .unwrap_or_else(|| "未关联任务".into());
            let end = s.start + Duration::seconds(i64::from(s.secs));
            let tx = row.left() + 22.;
            p.text(
                pos2(tx, row.top() + 10.),
                Align2::LEFT_CENTER,
                format!("{} - {}", s.start.format("%H:%M"), end.format("%H:%M")),
                FontId::proportional(10.5),
                text_dim,
            );
            let clip = p.with_clip_rect(Rect::from_min_max(
                pos2(tx, row.top() + 17.),
                pos2(row.right() - 54., row.bottom()),
            ));
            clip.text(
                pos2(tx, row.top() + 25.),
                Align2::LEFT_CENTER,
                &title,
                FontId::proportional(12.5),
                if s.task == 0 { text_dim } else { text_ink },
            );
            p.text(
                pos2(row.right() - 4., c.y),
                Align2::RIGHT_CENTER,
                clock(u64::from(s.secs)),
                FontId::proportional(11.5),
                text_dim,
            );
            if res
                .on_hover_cursor(if s.task == 0 {
                    CursorIcon::Default
                } else {
                    CursorIcon::PointingHand
                })
                .on_hover_text(title)
                .clicked()
                && s.task != 0
            {
                jump = Some(s.task);
            }
        }
        if let Some(id) = jump {
            self.open_task(id);
        }
    }

    fn focus_heatmap(&mut self, ui: &mut Ui, w: f32, today: NaiveDate) {
        let weeks: i64 = 30;
        card_head(ui, w, "专注热力图", Some("过去 30 周"));
        ui.add_space(6.);
        let cell = 13.;
        let gap = 3.;
        let step = cell + gap;
        let grid_w = weeks as f32 * step - gap;
        let area_h = 16. + 7. * step + 22.;
        let (area, _) = ui.allocate_exact_size(vec2(w, area_h), Sense::hover());
        let start = today
            - Duration::days(today.weekday().num_days_from_monday() as i64 + (weeks - 1) * 7);
        let mut secs_by_day: BTreeMap<NaiveDate, u64> = BTreeMap::new();
        for s in &self.data.sessions {
            *secs_by_day.entry(s.start.date()).or_default() += u64::from(s.secs);
        }
        let p = ui.painter();
        let text_color = dim(ui);
        let acc = accent(ui);
        let tint = |alpha: u8| Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), alpha);
        let shades = [
            ui.visuals().widgets.inactive.weak_bg_fill,
            tint(64),
            tint(120),
            tint(190),
            acc,
        ];
        let left = area.left() + (((area.width() - 24.) - grid_w) * 0.5).max(0.) + 24.;
        let top = area.top() + 16.;
        let mut last_month = 0;
        for col in 0..weeks {
            let first = start + Duration::days(col * 7);
            if first.month() != last_month {
                last_month = first.month();
                p.text(
                    pos2(left + col as f32 * step - 2., area.top() + 7.),
                    Align2::LEFT_CENTER,
                    format!("{last_month}月"),
                    FontId::proportional(10.),
                    text_color,
                );
            }
        }
        for (row, label) in [(0usize, "一"), (2, "三"), (4, "五"), (6, "日")] {
            p.text(
                pos2(left - 7., top + row as f32 * step + cell * 0.5),
                Align2::RIGHT_CENTER,
                label,
                FontId::proportional(9.5),
                text_color,
            );
        }
        for col in 0..weeks {
            for row in 0..7 {
                let day = start + Duration::days(col * 7 + row as i64);
                if day > today {
                    continue;
                }
                let r = Rect::from_min_size(
                    pos2(left + col as f32 * step, top + row as f32 * step),
                    Vec2::splat(cell),
                );
                let secs = secs_by_day.get(&day).copied().unwrap_or(0);
                let mins = secs / 60;
                let level = if secs == 0 {
                    0
                } else if mins < 15 {
                    1
                } else if mins < 30 {
                    2
                } else if mins < 60 {
                    3
                } else {
                    4
                };
                p.rect_filled(r, 2.5, shades[level]);
                let res = ui.interact(
                    r,
                    ui.id().with(("heat", day.num_days_from_ce())),
                    Sense::hover(),
                );
                if res.hovered() {
                    res.on_hover_text(if secs == 0 {
                        format!("{} · 未专注", day.format("%Y-%m-%d"))
                    } else {
                        format!("{} · 专注 {}", day.format("%Y-%m-%d"), clock(secs))
                    });
                }
            }
        }
        // 图例：右下角 少 → 多。
        let lw = 16. + 5. * step + 16.;
        let lx = area.right() - lw;
        let ly = top + 7. * step + 2.;
        let mut x = lx;
        p.text(
            pos2(x, ly + cell * 0.5),
            Align2::LEFT_CENTER,
            "少",
            FontId::proportional(10.),
            text_color,
        );
        x += 16.;
        for c in shades {
            p.rect_filled(Rect::from_min_size(pos2(x, ly), Vec2::splat(cell)), 2.5, c);
            x += step;
        }
        p.text(
            pos2(x + 2., ly + cell * 0.5),
            Align2::LEFT_CENTER,
            "多",
            FontId::proportional(10.),
            text_color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(s: &str) -> NaiveDateTime {
        read_date(s).unwrap()
    }

    fn sample() -> Data {
        let mut data = Data::default();
        data.lists.push("工作".into());
        let a = data.add(Task {
            title: "写周报".into(),
            list: "工作".into(),
            done: true,
            done_at: Some(ts("2026-12-16 10:00")),
            ..Default::default()
        });
        data.add(Task {
            title: "旧任务".into(),
            done: true,
            done_at: None,
            ..Default::default()
        });
        data.add(Task {
            title: "待办".into(),
            priority: 2,
            ..Default::default()
        });
        data.add(Task {
            title: "副任务".into(),
            list: "工作".into(),
            priority: 3,
            ..Default::default()
        });
        for (start, secs, pomodoro, complete, task) in [
            ("2026-12-16 09:00", 1500, true, true, a),
            ("2026-12-16 14:00", 600, false, false, 0),
            ("2026-12-15 20:00", 1800, true, true, a),
        ] {
            data.log(Session {
                start: ts(start),
                secs,
                pomodoro,
                complete,
                task,
                ..Default::default()
            });
        }
        data
    }

    #[test]
    fn aggregates_completion_and_focus() {
        let data = sample();
        let today = ts("2026-12-16 12:00").date();
        assert_eq!(done_on(&data, today), 1);
        assert_eq!(done_on(&data, today - Duration::days(1)), 0);
        assert_eq!(done_range(&data, today - Duration::days(7), today), 1);
        assert_eq!(
            data.tasks.iter().filter(|t| is_done(t)).count(),
            2,
            "旧任务没有完成时间，但计入累计完成"
        );
        assert_eq!(
            data.tasks.iter().filter(|t| is_open(t)).count(),
            2,
            "笔记和已放弃不算待办"
        );
        assert_eq!(focus_on(&data, today), (2100, 1));
        assert_eq!(focus_on(&data, today - Duration::days(1)), (1800, 1));
        assert_eq!(focus_days(&data), 2);
        assert_eq!(
            done_by_list(&data),
            vec![("工作".to_string(), 1.), ("收集箱".to_string(), 1.)],
            "数量相同时按清单名排序"
        );
        assert_eq!(
            focus_by_list(&data),
            vec![("工作".to_string(), 3300.), ("未关联任务".to_string(), 600.)]
        );
        assert_eq!(last_days(today, 7).last().copied(), Some(today));
        assert_eq!(day_label(today, today), "今天");
        assert_eq!(day_label(today - Duration::days(1), today), "15日");
    }

    #[test]
    fn comparison_and_axis_helpers() {
        assert_eq!(compare_text(3, 3, "前一天", false), ("与前一天持平".into(), Tone::Flat));
        let (t, tone) = compare_text(4, 2, "前一天", false);
        assert_eq!(t, "↑ 比前一天多 2 个");
        assert_eq!(tone, Tone::Up);
        let (t, tone) = compare_text(600, 1500, "前一天", true);
        assert_eq!(t, "↓ 比前一天少 15m");
        assert_eq!(tone, Tone::Down);
        assert_eq!(axis_max(0., Unit::Count), 4.);
        assert_eq!(axis_max(3., Unit::Count), 4.);
        assert_eq!(axis_max(7., Unit::Count), 8.);
        assert_eq!(axis_max(0., Unit::Seconds), 240.);
        assert_eq!(axis_max(1500., Unit::Seconds), 2400.);
    }

    #[test]
    fn toggle_records_and_clears_done_at() {
        let mut data = Data::default();
        let id = data.add(Task {
            title: "完成我".into(),
            ..Default::default()
        });
        let now = ts("2026-12-16 15:30");
        assert_eq!(data.get(id).unwrap().done_at, None);
        data.toggle(id, now);
        assert_eq!(data.get(id).unwrap().done_at, Some(now));
        data.toggle(id, ts("2026-12-16 16:00"));
        assert_eq!(data.get(id).unwrap().done_at, None);
    }

    /// 在真实 CentralPanel 里渲染统计页：三个分页都能显示，点击分页会切换。
    #[test]
    fn stats_page_renders_tabs_and_switches() {
        let path = std::env::temp_dir().join(format!(
            "taskly-stats-{}-{}.json",
            std::process::id(),
            Local::now().timestamp_nanos_opt().unwrap()
        ));
        let (db, _) = open(&path).unwrap();
        let mut app = App::new(db, sample());
        app.view = View::Stats;
        let ctx = Context::default();
        configure(&ctx);
        let now = ts("2026-12-16 12:00");
        let mut frame = |events: Vec<Event>| {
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
        };
        let at = |out: &FullOutput, want: &str| {
            out.shapes.iter().find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == want => Some(t.pos + t.galley.size() * 0.5),
                _ => None,
            })
        };
        // 统计页所有文字都必须落在 1000px 视口内，防止卡片内容横向排开把页面撑出屏幕。
        let assert_inside = |out: &FullOutput, page: &str| {
            for s in &out.shapes {
                if let Shape::Text(t) = &s.shape {
                    let visual = t.visual_bounding_rect();
                    assert!(
                        visual.min.x >= 0. && visual.max.x <= 1000.,
                        "{page} 文字超出屏幕：{:?} 范围 {visual:?}",
                        t.galley.text()
                    );
                }
            }
        };
        let out = frame(vec![]);
        let title = at(&out, "统计").expect("统计页标题");
        assert!(title.y < 60., "标题在顶部: {title:?}");
        for text in ["总览", "任务", "专注", "概览", "最近完成趋势", "最近专注时长趋势", "最近番茄数趋势"] {
            assert!(at(&out, text).is_some(), "总览页应显示：{text}");
        }
        assert!(
            out.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text().contains("累计专注"))),
            "顶部概览条应有累计专注"
        );
        assert_inside(&out, "总览");

        // 点击「任务」分页
        let press_at = |pos: Pos2, pressed: bool| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let tab = at(&out, "任务").expect("任务分页按钮");
        frame(vec![Event::PointerMoved(tab)]);
        frame(vec![Event::PointerMoved(tab), press_at(tab, true)]);
        let out = frame(vec![Event::PointerMoved(tab), press_at(tab, false)]);
        for text in ["今日完成", "已完成分类统计", "待办优先级分布"] {
            assert!(at(&out, text).is_some(), "任务页应显示：{text}");
        }
        assert_inside(&out, "任务");

        // 再点击「专注」分页
        let tab = at(&out, "专注").expect("专注分页按钮");
        frame(vec![Event::PointerMoved(tab)]);
        frame(vec![Event::PointerMoved(tab), press_at(tab, true)]);
        let out = frame(vec![Event::PointerMoved(tab), press_at(tab, false)]);
        for text in ["今日番茄", "专注详情", "专注记录", "专注趋势", "最佳专注时间", "专注热力图"] {
            assert!(at(&out, text).is_some(), "专注页应显示：{text}");
        }
        assert_inside(&out, "专注");
        assert_eq!(app.stats_tab, Tab::Focus);
        drop(app);
        let _ = std::fs::remove_file(path.with_extension("lock"));
        let _ = std::fs::remove_file(path);
    }
}
