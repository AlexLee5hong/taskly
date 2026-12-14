use chrono::{Datelike, Duration, Months, NaiveDate, NaiveDateTime};
use std::{
    fs::{self, File},
    io::Write,
    path::PathBuf,
};
pub struct Store {
    pub(super) path: PathBuf,
    _lock: File,
}
use serde::{Deserialize, Serialize};
use std::path::Path;

pub type Id = u64;
#[derive(Default, Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub enum RepeatEnd {
    #[default]
    Never,
    Until(NaiveDate),
    // Number of additional occurrences after this task.
    Count(u32),
}
#[derive(Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct Task {
    pub id: Id,
    pub parent: Id,
    pub list: String,
    pub title: String,
    pub notes: String,
    // Each block stores a local PNG id and the paragraph following it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<(u128, String)>,
    pub tags: String,
    pub priority: usize,
    pub checks: Vec<(bool, String)>,
    pub done: bool,
    pub start: Option<NaiveDateTime>,
    pub due: Option<NaiveDateTime>,
    pub repeat: usize,
    #[serde(default)]
    pub repeat_end: RepeatEnd,
    pub alert: Option<i64>,
    pub notified: bool,
    #[serde(default)]
    pub all_day: bool,
    #[serde(default)]
    pub persistent: bool,
    #[serde(default)]
    pub snooze: Option<NaiveDateTime>,
    #[serde(default)]
    pub interval: u16,
    #[serde(default)]
    pub review_step: usize,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub abandoned: bool,
    #[serde(default)]
    pub note: bool,
    #[serde(default)]
    pub focus_minutes: u32,
}
pub const REPEAT: [&str; 12] = [
    "不重复",
    "每天",
    "工作日（周一至五）",
    "每周",
    "每月",
    "每年",
    "工作日（含调休）",
    "休息日（含节假日）",
    "农历每月",
    "农历每年",
    "艾宾浩斯记忆法",
    "自定义",
];
pub const PRIORITY: [&str; 4] = ["无优先级", "低", "中", "高"];
#[derive(Default, Serialize, Deserialize, Clone, PartialEq)]
pub struct Data {
    seq: Id,
    pub lists: Vec<String>,
    pub tasks: Vec<Task>,
}
#[derive(Clone, PartialEq, Debug, Default)]
pub enum View {
    #[default]
    Inbox,
    Today,
    Week,
    Calendar,
    Matrix,
    All,
    Done,
    Abandoned,
    Notes,
    List(String),
    Tag(String),
}
impl View {
    pub fn name(&self) -> &str {
        match self {
            Self::Inbox => "收集箱",
            Self::Today => "今天",
            Self::Week => "最近七天",
            Self::Calendar => "日历",
            Self::Matrix => "四象限",
            Self::All => "全部待办",
            Self::Done => "已完成",
            Self::Abandoned => "已放弃",
            Self::Notes => "笔记",
            Self::List(s) | Self::Tag(s) => s,
        }
    }
}
impl Task {
    pub fn labels(&self) -> impl Iterator<Item = &str> {
        self.tags
            .split(|c: char| c.is_whitespace() || ",，#".contains(c))
            .filter(|s| !s.is_empty())
    }
    pub fn visible(&self, v: &View, today: NaiveDate) -> bool {
        if self.abandoned {
            return *v == View::Abandoned;
        }
        if self.note {
            return *v == View::Notes;
        }
        if self.done && !matches!(v, View::Calendar | View::Matrix) {
            return *v == View::Done;
        }
        let first = self.start.or(self.due).map(|x| x.date());
        let last = self.due.or(self.start).map(|x| x.date());
        match v {
            View::All | View::Matrix => true,
            View::Calendar => first
                .zip(last)
                .is_some_and(|(a, b)| a <= today && today <= b),
            View::Done | View::Abandoned | View::Notes => false,
            View::Inbox => self.list.is_empty(),
            View::List(s) => *s == self.list,
            View::Tag(s) => self.labels().any(|x| x == s),
            View::Today | View::Week => first.zip(last).is_some_and(|(a, b)| {
                b >= today && a < today + Duration::days(if *v == View::Today { 1 } else { 7 })
            }),
        }
    }
    pub fn reminder_at(&self) -> Option<NaiveDateTime> {
        if self.done || self.abandoned || self.note || self.notified {
            return None;
        }
        let at = self
            .start
            .or(self.due)?
            .checked_sub_signed(Duration::try_minutes(self.alert?)?)?;
        Some(self.snooze.map_or(at, |until| at.max(until)))
    }
    pub fn ringing(&self, now: NaiveDateTime) -> bool {
        self.reminder_at().is_some_and(|at| now >= at)
    }
    fn shift(&self, now: NaiveDateTime) -> Option<Duration> {
        let base = self.start.or(self.due)?;
        let mut n = 1;
        loop {
            let next = match self.repeat {
                1 => base + Duration::days(n),
                2 => {
                    let d = base + Duration::days(n);
                    if d.weekday().number_from_monday() > 5 {
                        n += 1;
                        continue;
                    }
                    d
                }
                3 => base + Duration::weeks(n),
                4 => base.checked_add_months(Months::new(n as u32))?,
                5 => base.checked_add_months(Months::new(n as u32 * 12))?,
                6..=9 => return crate::schedule::next_matching(base, now, self.repeat),
                10 => {
                    // Review on days 1, 2, 4, 7, 15 and 30 if completed on time.
                    let gap = *[1, 1, 2, 3, 8, 15].get(self.review_step)?;
                    let day = base.date().max(now.date()) + Duration::days(gap);
                    return Some(day.and_time(base.time()) - base);
                }
                11 => base + Duration::days(n * self.interval.max(1) as i64),
                _ => return None,
            };
            if next > now {
                return Some(next - base);
            }
            n += 1;
        }
    }
}
impl Data {
    pub fn get(&self, id: Id) -> Option<&Task> {
        self.tasks.iter().find(|t| t.id == id)
    }
    pub fn edit(&mut self, id: Id) -> &mut Task {
        self.tasks.iter_mut().find(|t| t.id == id).unwrap()
    }
    pub fn add(&mut self, mut t: Task) -> Id {
        self.seq += 1;
        t.id = self.seq;
        self.tasks.push(t);
        self.seq
    }
    pub fn depth(&self, mut id: Id) -> usize {
        let mut n = 0;
        while let Some(t) = self.get(id) {
            n += 1;
            id = t.parent;
        }
        n
    }
    pub fn branch(&self, id: Id) -> Vec<Id> {
        let mut ids = vec![id];
        // 关联已有任务后，子任务可能排在父任务之前。
        let mut i = 0;
        while i < ids.len() {
            let parent = ids[i];
            ids.extend(
                self.tasks
                    .iter()
                    .filter(|t| t.parent == parent)
                    .map(|t| t.id),
            );
            i += 1;
        }
        ids
    }
    pub fn remove(&mut self, id: Id) {
        let ids = self.branch(id);
        self.tasks.retain(|t| !ids.contains(&t.id));
    }
    /// 拖拽排序：把 id 连同整棵子任务树搬到 anchor 之前（after = false）或之后。
    /// 收集箱 / 清单的顺序就是 `tasks` 里的先后顺序，所以直接挪动数组元素即可；
    /// 不能把任务拖进自己的子树里（那样会断开父子关系），直接忽略。
    pub fn place(&mut self, id: Id, anchor: Id, after: bool) {
        if id == anchor || self.get(id).is_none() || self.get(anchor).is_none() {
            return;
        }
        let ids = self.branch(id);
        if ids.contains(&anchor) {
            return;
        }
        // 取出整棵子树（保持原有相对顺序），再插到锚点前面或后面。
        let (moved, rest): (Vec<Task>, Vec<Task>) = std::mem::take(&mut self.tasks)
            .into_iter()
            .partition(|t| ids.contains(&t.id));
        let at = rest.iter().position(|t| t.id == anchor).unwrap() + usize::from(after);
        let mut tasks = rest;
        tasks.splice(at..at, moved);
        self.tasks = tasks;
    }
    pub fn toggle(&mut self, id: Id, now: NaiveDateTime) {
        let t = self.get(id).unwrap().clone();
        self.edit(id).done = !t.done;
        if !t.done {
            let delta = t.shift(now);
            self.edit(id).repeat = 0;
            self.edit(id).repeat_end = RepeatEnd::Never;
            if let Some(delta) = delta {
                let mut next = t;
                next.start = next.start.map(|d| d + delta);
                next.due = next.due.map(|d| d + delta);
                next.notified = false;
                next.snooze = None;
                if next.repeat == 10 {
                    next.review_step += 1;
                    if next.review_step == 6 {
                        next.repeat = 0;
                    }
                }
                for c in &mut next.checks {
                    c.0 = false;
                }
                match next.repeat_end {
                    RepeatEnd::Until(limit) => {
                        let day = next.start.or(next.due).unwrap().date();
                        if day > limit {
                            return;
                        }
                        if day == limit {
                            next.repeat = 0;
                        }
                    }
                    RepeatEnd::Count(0) => return,
                    RepeatEnd::Count(1) => next.repeat = 0,
                    RepeatEnd::Count(n) => next.repeat_end = RepeatEnd::Count(n - 1),
                    RepeatEnd::Never => {}
                }
                if next.repeat == 0 {
                    next.repeat_end = RepeatEnd::Never;
                }
                self.add(next);
            }
        }
    }
}
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub fn open(path: &Path) -> Result<(Store, Data)> {
    let lock = File::options()
        .write(true)
        .read(true)
        .create(true)
        .truncate(false)
        .open(path.with_extension("lock"))?;
    lock.try_lock()?;
    let data = if path.try_exists()? {
        serde_json::from_slice(&fs::read(path)?)?
    } else {
        Data::default()
    };
    Ok((
        Store {
            path: path.into(),
            _lock: lock,
        },
        data,
    ))
}
pub fn save(db: &Store, data: &Data) -> Result<()> {
    let tmp = db.path.with_extension("tmp");
    let mut f = File::create(&tmp)?;
    f.write_all(&serde_json::to_vec(data)?)?;
    f.sync_all()?;
    drop(f);
    fs::rename(tmp, &db.path)?;
    Ok(())
}
