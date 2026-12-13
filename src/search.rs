use super::*;
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::Id as WidgetId;
use std::ops::Range;

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Filter {
    #[default]
    All,
    Todo,
    Done,
    Archived,
}

impl Filter {
    pub(super) const ALL: [Self; 4] = [Self::All, Self::Todo, Self::Done, Self::Archived];
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Todo => "待办",
            Self::Done => "完成",
            Self::Archived => "归档",
        }
    }
    fn accepts(self, t: &Task) -> bool {
        match self {
            Self::All => true,
            Self::Todo => !t.done && !t.abandoned && !t.note,
            Self::Done => t.done && !t.abandoned,
            Self::Archived => t.abandoned,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Group {
    Task,
    Note,
    List,
    Tag,
}

impl Group {
    fn name(self) -> &'static str {
        match self {
            Self::Task => "任务",
            Self::Note => "笔记",
            Self::List => "清单",
            Self::Tag => "标签",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Hit {
    Task(Id),
    List(String),
    Tag(String),
}

#[derive(Clone)]
pub(super) struct Entry {
    pub hit: Hit,
    title: String,
    sub: String,
    score: i32,
    group: Group,
    dim: bool,
}

#[derive(Default)]
pub(super) struct Search {
    pub open: bool,
    query: String,
    filter: Filter,
    cursor: usize,
    moved: bool,
    focus: bool,
}

pub(super) enum Action {
    Close,
    Pick(Hit),
}

impl Search {
    pub(super) fn open_now(&mut self) {
        if !self.open {
            self.query.clear();
            self.cursor = 0;
        }
        self.open = true;
        self.focus = true;
    }
    pub(super) fn close(&mut self) {
        self.open = false;
        self.focus = false;
    }
    pub(super) fn toggle(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open_now();
        }
    }
    pub(super) fn is_open(&self) -> bool {
        self.open
    }
}

/// 关键字按空格拆分，全部命中才算匹配（相当于 AND 过滤）。
fn terms(q: &str) -> Vec<String> {
    q.split_whitespace()
        .map(|s| s.trim_start_matches(['#', '＃']).to_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

fn score(t: &Task, terms: &[String]) -> Option<i32> {
    let title = t.title.to_lowercase();
    let notes = t.notes.to_lowercase();
    let tags = t.tags.to_lowercase();
    let list = t.list.to_lowercase();
    let mut total = 0;
    for term in terms {
        if title.starts_with(term.as_str()) {
            total += if title == *term { 120 } else { 80 };
        } else if title.contains(term.as_str()) {
            total += 50;
        } else if tags.contains(term.as_str()) {
            total += 24;
        } else if list.contains(term.as_str()) {
            total += 16;
        } else if notes.contains(term.as_str()) {
            total += 10;
        } else {
            return None;
        }
    }
    Some(total)
}

fn plain_score(text: &str, terms: &[String]) -> Option<i32> {
    let lower = text.to_lowercase();
    let mut total = 0;
    for term in terms {
        if lower.starts_with(term.as_str()) {
            total += 60;
        } else if lower.contains(term.as_str()) {
            total += 30;
        } else {
            return None;
        }
    }
    Some(total)
}

fn describe(t: &Task) -> String {
    let mut parts = Vec::new();
    if !t.list.is_empty() {
        parts.push(t.list.clone());
    }
    if t.note {
        parts.push("笔记".into());
    }
    if t.abandoned {
        parts.push("已归档".into());
    } else if t.done {
        parts.push("已完成".into());
    }
    if t.parent != 0 {
        parts.push("子任务".into());
    }
    if t.start.or(t.due).is_some() {
        parts.push(schedule::summary(t));
    }
    parts.extend(t.labels().map(|s| format!("#{s}")));
    parts.join("   ·   ")
}

pub(super) fn entries(data: &Data, query: &str, filter: Filter) -> Vec<Entry> {
    let terms = terms(query);
    if terms.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for t in &data.tasks {
        if !filter.accepts(t) || (t.note && filter != Filter::All) {
            continue;
        }
        let Some(score) = score(t, &terms) else {
            continue;
        };
        out.push(Entry {
            hit: Hit::Task(t.id),
            title: t.title.clone(),
            sub: describe(t),
            score,
            group: if t.note { Group::Note } else { Group::Task },
            dim: t.done || t.abandoned,
        });
    }
    out.sort_by_key(|e| (e.group as u8, -e.score));
    let mut nav = Vec::new();
    for l in &data.lists {
        if let Some(score) = plain_score(l, &terms) {
            nav.push(Entry {
                hit: Hit::List(l.clone()),
                title: l.clone(),
                sub: "清单".into(),
                score,
                group: Group::List,
                dim: false,
            });
        }
    }
    let tags: BTreeSet<&str> = data.tasks.iter().flat_map(|t| t.labels()).collect();
    for tag in tags {
        if let Some(score) = plain_score(tag, &terms) {
            nav.push(Entry {
                hit: Hit::Tag(tag.to_owned()),
                title: format!("#{tag}"),
                sub: "标签".into(),
                score,
                group: Group::Tag,
                dim: false,
            });
        }
    }
    nav.sort_by_key(|e| -e.score);
    out.extend(nav);
    out.truncate(200);
    out
}

fn merge(mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.sort_by_key(|r| (r.start, r.end));
    let mut out: Vec<Range<usize>> = Vec::new();
    for r in ranges {
        match out.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => out.push(r),
        }
    }
    out
}

fn highlight(text: &str, terms: &[String], size: f32, color: Color32) -> LayoutJob {
    let lower = text.to_lowercase();
    let format = |color| TextFormat {
        font_id: FontId::proportional(size),
        color,
        ..Default::default()
    };
    let mut job = LayoutJob::default();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    if lower.len() != text.len() {
        job.append(text, 0., format(color));
        return job;
    }
    let mut found: Vec<Range<usize>> = Vec::new();
    for term in terms {
        let mut from = 0;
        while let Some(at) = lower[from..].find(term.as_str()) {
            let start = from + at;
            found.push(start..start + term.len());
            from = start + term.len();
        }
    }
    let hot = TextFormat {
        font_id: FontId::proportional(size),
        color: Color32::from_rgb(158, 199, 255),
        background: Color32::from_rgb(45, 63, 94),
        ..Default::default()
    };
    let mut last = 0;
    for range in merge(found) {
        if range.start > last {
            job.append(&text[last..range.start], 0., format(color));
        }
        job.append(&text[range.clone()], 0., hot.clone());
        last = range.end;
    }
    if last < text.len() {
        job.append(&text[last..], 0., format(color));
    }
    job
}

fn header(ui: &mut Ui, group: Group) {
    ui.add_space(6.);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.), Sense::hover());
    ui.painter().text(
        pos2(rect.left() + 10., rect.center().y),
        Align2::LEFT_CENTER,
        group.name(),
        FontId::proportional(11.),
        Color32::from_gray(126),
    );
}

fn row(ui: &mut Ui, entry: &Entry, selected: bool, terms: &[String]) -> Response {
    let h = if entry.sub.is_empty() { 32. } else { 46. };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    let p = ui.painter();
    if selected || resp.hovered() {
        p.rect_filled(
            rect.expand2(vec2(4., 0.)),
            6.,
            if selected {
                Color32::from_gray(58)
            } else {
                Color32::from_gray(43)
            },
        );
    }
    let mut title = highlight(
        &entry.title,
        terms,
        14.,
        if entry.dim { DIM } else { Color32::from_gray(232) },
    );
    title.wrap.max_width = (rect.width() - 26.).max(60.);
    let galley = ui.fonts(|f| f.layout_job(title));
    let y = if entry.sub.is_empty() {
        rect.center().y - galley.size().y * 0.5
    } else {
        rect.top() + 6.
    };
    p.galley(pos2(rect.left() + 10., y), galley, INK);
    if !entry.sub.is_empty() {
        let mut sub = highlight(&entry.sub, terms, 11.5, DIM);
        sub.wrap.max_width = (rect.width() - 26.).max(60.);
        let galley = ui.fonts(|f| f.layout_job(sub));
        p.galley(pos2(rect.left() + 10., rect.top() + 26.), galley, DIM);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

pub(super) fn window(ctx: &Context, state: &mut Search, entries: &[Entry]) -> Option<Action> {
    let mut action = None;
    let mut pick: Option<Hit> = None;
    if entries.is_empty() {
        state.cursor = 0;
    } else if state.cursor >= entries.len() {
        state.cursor = entries.len() - 1;
    }
    let screen = ctx.screen_rect();
    Area::new(WidgetId::new("taskly_search_dim"))
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, 0., Color32::from_black_alpha(120));
        });
    let terms = terms(&state.query);
    Window::new("搜索")
        .id(WidgetId::new("taskly_search"))
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .anchor(Align2::CENTER_TOP, vec2(0., 78.))
        .frame(
            Frame::new()
                .fill(Color32::from_gray(31))
                .corner_radius(12)
                .stroke(Stroke::new(1_f32, Color32::from_gray(64)))
                .inner_margin(Margin::same(12)),
        )
        .show(ctx, |ui| {
            ui.set_width(496.);
            let (down, up, enter, esc) = ui.input_mut(|i| {
                (
                    i.consume_key(Modifiers::NONE, Key::ArrowDown),
                    i.consume_key(Modifiers::NONE, Key::ArrowUp),
                    i.consume_key(Modifiers::NONE, Key::Enter),
                    i.consume_key(Modifiers::NONE, Key::Escape),
                )
            });
            if esc {
                action = Some(Action::Close);
            }
            if !entries.is_empty() {
                if down {
                    state.cursor = (state.cursor + 1).min(entries.len() - 1);
                    state.moved = true;
                }
                if up {
                    state.cursor = state.cursor.saturating_sub(1);
                    state.moved = true;
                }
            }
            if enter {
                pick = entries.get(state.cursor).map(|e| e.hit.clone());
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.;
                let (r, _) = ui.allocate_exact_size(vec2(18., 30.), Sense::hover());
                magnifier(ui.painter(), r.center(), DIM);
                let w = (ui.available_width() - 30.).max(120.);
                let resp = ui.add_sized(
                    [w, 30.],
                    TextEdit::singleline(&mut state.query)
                        .frame(false)
                        .hint_text("搜索任务、描述、清单或标签"),
                );
                if state.focus {
                    resp.request_focus();
                    state.focus = false;
                }
                let close = ui
                    .add(Button::new(RichText::new("×").size(16.).color(DIM)).frame(false))
                    .on_hover_text("关闭搜索（Esc）");
                if close.clicked() {
                    action = Some(Action::Close);
                }
            });
            ui.add_space(2.);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                for filter in Filter::ALL {
                    let active = state.filter == filter;
                    let (r, resp) = ui.allocate_exact_size(vec2(52., 24.), Sense::click());
                    if active {
                        ui.painter().rect_filled(r, 5., Color32::from_gray(58));
                    } else if resp.hovered() {
                        ui.painter().rect_filled(r, 5., Color32::from_gray(42));
                    }
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        filter.name(),
                        FontId::proportional(12.5),
                        if active { INK } else { DIM },
                    );
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        state.filter = filter;
                        state.cursor = 0;
                    }
                }
            });
            ui.add_space(2.);
            ui.separator();
            ScrollArea::vertical()
                .id_salt("search_rows")
                .max_height(356.)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.;
                    if entries.is_empty() {
                        ui.add_space(30.);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(if terms.is_empty() {
                                    "输入关键字开始搜索"
                                } else {
                                    "没有找到匹配的内容"
                                })
                                .color(DIM),
                            );
                        });
                        ui.add_space(30.);
                        return;
                    }
                    let mut group = None;
                    for (i, entry) in entries.iter().enumerate() {
                        if group != Some(entry.group) {
                            group = Some(entry.group);
                            header(ui, entry.group);
                        }
                        let selected = i == state.cursor;
                        let resp = row(ui, entry, selected, &terms);
                        if resp.clicked() {
                            pick = Some(entry.hit.clone());
                        }
                        if selected && state.moved {
                            resp.scroll_to_me(Some(Align::Center));
                        }
                    }
                });
            state.moved = false;
            ui.add_space(4.);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("↑↓ 选择    Enter 打开    Esc 关闭")
                        .small()
                        .color(Color32::from_gray(120)),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !entries.is_empty() {
                        ui.label(
                            RichText::new(format!("{} 项", entries.len()))
                                .small()
                                .color(Color32::from_gray(120)),
                        );
                    }
                });
            });
        });
    if let Some(hit) = pick {
        return Some(Action::Pick(hit));
    }
    action
}

impl App {
    fn open_hit(&mut self, hit: Hit) {
        match hit {
            Hit::Task(id) => {
                if let Some(t) = self.data.get(id) {
                    let view = if t.note {
                        View::Notes
                    } else if t.abandoned {
                        View::Abandoned
                    } else if t.done {
                        View::Done
                    } else if !t.list.is_empty() {
                        View::List(t.list.clone())
                    } else {
                        View::Inbox
                    };
                    self.view = view;
                }
                self.select(id);
            }
            Hit::List(name) => {
                self.view = View::List(name);
                self.select(0);
            }
            Hit::Tag(name) => {
                self.view = View::Tag(name);
                self.select(0);
            }
        }
    }
    pub(super) fn search_window(&mut self, ctx: &Context) {
        if !self.search.is_open() {
            return;
        }
        let entries = entries(&self.data, &self.search.query, self.search.filter);
        match window(ctx, &mut self.search, &entries) {
            Some(Action::Close) => self.search.close(),
            Some(Action::Pick(hit)) => {
                self.search.close();
                self.open_hit(hit);
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (Data, Id, Id, Id) {
        let mut data = Data::default();
        data.lists.push("研发计划".into());
        let a = data.add(Task {
            title: "写周报".into(),
            ..Default::default()
        });
        let b = data.add(Task {
            title: "周会纪要".into(),
            notes: "整理周报模板".into(),
            list: "研发计划".into(),
            tags: "#周报".into(),
            ..Default::default()
        });
        let c = data.add(Task {
            title: "买咖啡".into(),
            done: true,
            ..Default::default()
        });
        (data, a, b, c)
    }

    #[test]
    fn matches_fields_and_ranks() {
        let (data, a, b, _) = sample();
        let hits = entries(&data, "周报", Filter::All);
        // 两条任务命中，标签 #周报 作为导航项附在末尾
        assert_eq!(hits.len(), 3);
        assert_eq!(hits[0].hit, Hit::Task(a));
        assert_eq!(hits[1].hit, Hit::Task(b));
        assert!(matches!(hits[2].hit, Hit::Tag(_)));
        // 多个关键字按 AND 匹配
        assert_eq!(entries(&data, "周 报", Filter::All).len(), 3);
        assert!(entries(&data, "不存在的词", Filter::All).is_empty());
        assert!(entries(&data, "  ", Filter::All).is_empty());
    }

    #[test]
    fn filters_scope_results() {
        let (data, _, _, c) = sample();
        assert_eq!(entries(&data, "买咖啡", Filter::Todo).len(), 0);
        assert_eq!(entries(&data, "买咖啡", Filter::Done).len(), 1);
        assert_eq!(entries(&data, "咖啡", Filter::All)[0].hit, Hit::Task(c));
        let mut data = data;
        data.edit(c).abandoned = true;
        assert_eq!(entries(&data, "咖啡", Filter::Done).len(), 0);
        assert_eq!(entries(&data, "咖啡", Filter::Archived).len(), 1);
    }

    #[test]
    fn lists_and_tags_are_navigable() {
        let (data, _, _, _) = sample();
        let hits = entries(&data, "研发", Filter::All);
        assert!(hits.iter().any(|e| e.hit == Hit::List("研发计划".into())));
        let hits = entries(&data, "#周报", Filter::All);
        assert_eq!(hits.len(), 3);
        assert!(matches!(hits.last().unwrap().hit, Hit::Tag(_)));
    }

    #[test]
    fn renders_and_picks() {
        let path = std::env::temp_dir().join(format!(
            "taskly-search-{}-{}.json",
            std::process::id(),
            Local::now().timestamp_nanos_opt().unwrap()
        ));
        let (db, mut data) = open(&path).unwrap();
        let id = data.add(Task {
            title: "搜索渲染".into(),
            tags: "#测试".into(),
            ..Default::default()
        });
        let mut app = App::new(db, data);
        app.search.open_now();
        app.search.query = "搜".into();
        let ctx = Context::default();
        configure(&ctx);
        let output = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 700.))),
                ..Default::default()
            },
            |ctx| app.search_window(ctx),
        );
        assert!(!output.shapes.is_empty());
        assert!(app.search.is_open());
        app.open_hit(Hit::Task(id));
        assert!(matches!(app.view, View::Inbox));
        assert_eq!(app.selected, id);
        std::fs::remove_file(path.with_extension("lock")).ok();
        std::fs::remove_file(path).ok();
    }
}
