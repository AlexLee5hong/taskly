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
    /// 标记完成的时刻；旧数据或未完成任务为 None。统计页的完成趋势按它归日。
    #[serde(default)]
    pub done_at: Option<NaiveDateTime>,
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
/// 一条专注记录：番茄倒计时或正计时跑完 / 提前结束都会落一条。
#[derive(Default, Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Session {
    pub id: Id,
    /// 关联任务；0 表示没有关联任务。
    pub task: Id,
    pub start: NaiveDateTime,
    /// 实际专注的秒数。
    pub secs: u32,
    /// 番茄计时（倒计时）还是正计时。
    #[serde(default)]
    pub pomodoro: bool,
    /// 是否完整跑完当前阶段（提前点结束为 false）。
    #[serde(default)]
    pub complete: bool,
}
/// 番茄专注的时长设置，随数据一起保存。
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct FocusSettings {
    pub focus: u32,
    pub rest: u32,
    pub long_rest: u32,
    /// 每完成几个番茄进入一次长休息。
    pub long_every: u32,
    /// 番茄完成后是否自动开始休息。
    pub auto_rest: bool,
}
impl Default for FocusSettings {
    fn default() -> Self {
        Self {
            focus: 25,
            rest: 5,
            long_rest: 15,
            long_every: 4,
            auto_rest: true,
        }
    }
}
/// 专注页右上角概览用的汇总。
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub struct Stats {
    pub today_pomodoros: usize,
    pub today_secs: u64,
    pub total_pomodoros: usize,
    pub total_secs: u64,
}
/// 概览里的时长写法：0m / 45s / 25m / 23h 34m。
pub fn clock(secs: u64) -> String {
    let (h, m) = (secs / 3600, secs % 3600 / 60);
    if h > 0 {
        format!("{h}h {m}m")
    } else if m > 0 {
        format!("{m}m")
    } else if secs > 0 {
        format!("{secs}s")
    } else {
        "0m".into()
    }
}
/// 圆环里的倒计时写法：25:00，超过一小时补上小时位。
pub fn mmss(secs: u32) -> String {
    let (h, m, s) = (secs / 3600, secs % 3600 / 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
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
    #[serde(default)]
    pub sessions: Vec<Session>,
    #[serde(default)]
    pub focus: FocusSettings,
    #[serde(default)]
    pub preferences: Preferences,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub name: String,
    pub avatar_color: usize,
    // 每帧会克隆 Data 做变更检测，只共享缩略图，不复制图片内容。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<std::sync::Arc<[u8]>>,
    pub home: View,
    pub hide_counts: bool,
    pub hide_completed: bool,
    pub skin: Skin,
}

// 使用稳定的名称保存，不依赖面板中卡片的排列顺序。旧数据保留原来的暗色外观。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Skin {
    White,
    Blue,
    Turquoise,
    Celadon,
    Reed,
    Apricot,
    Peach,
    Lilac,
    Sandalwood,
    Navy,
    Graphite,
    #[default]
    #[serde(other)]
    Night,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub enum View {
    #[default]
    Inbox,
    Today,
    Week,
    Calendar,
    Matrix,
    Focus,
    Stats,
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
            Self::Focus => "番茄专注",
            Self::Stats => "统计",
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
            View::Done | View::Abandoned | View::Notes | View::Focus | View::Stats => false,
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
    /// 已完成列表的展示顺序：置顶在前，其余按完成时间倒序（刚完成的排最上面），
    /// 没有完成时间的旧数据排在有时刻的任务之后。
    pub fn sort_done(&self, ids: &mut [Id]) {
        ids.sort_by_key(|id| done_order_key(self.get(*id).unwrap()));
    }
    pub fn log(&mut self, mut s: Session) -> Id {
        self.seq += 1;
        s.id = self.seq;
        let id = s.id;
        self.sessions.push(s);
        id
    }
    /// 番茄只统计完整跑完的番茄；专注时长把正计时和提前结束的都算进去。
    pub fn stats(&self, today: NaiveDate) -> Stats {
        let mut out = Stats::default();
        for s in &self.sessions {
            out.total_secs += u64::from(s.secs);
            out.total_pomodoros += usize::from(s.pomodoro && s.complete);
            if s.start.date() == today {
                out.today_secs += u64::from(s.secs);
                out.today_pomodoros += usize::from(s.pomodoro && s.complete);
            }
        }
        out
    }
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
        self.edit(id).done_at = if t.done { None } else { Some(now) };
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
                next.done_at = None;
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
/// 已完成任务的排序键：置顶在前，其余按完成时间倒序。
pub fn done_order_key(t: &Task) -> (bool, std::cmp::Reverse<Option<NaiveDateTime>>) {
    (!t.pinned, std::cmp::Reverse(t.done_at))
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
