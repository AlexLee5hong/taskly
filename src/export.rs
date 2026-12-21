//! 当前页签任务列表导出为 Excel（.xlsx）。
//!
//! 项目刻意不引入需要 C 编译器的依赖，也没有额外的 zip crate：
//! xlsx 本质是一个 zip 包，这里用「stored（不压缩）」方式手写最小 zip 容器，
//! 配合 SpreadsheetML 的几个固定 XML 部件即可被 Excel / WPS 正常打开。
use super::*;
use chrono::NaiveDateTime;
use std::path::PathBuf;

const HEADERS: [&str; 12] = [
    "标题",
    "状态",
    "所属清单",
    "优先级",
    "开始时间",
    "截止时间",
    "提醒",
    "重复",
    "标签",
    "子任务",
    "描述",
    "完成时间",
];
const WIDTHS: [u32; 12] = [36, 9, 14, 10, 18, 18, 16, 18, 16, 26, 42, 18];

fn status(t: &Task) -> &'static str {
    if t.note {
        "笔记"
    } else if t.abandoned {
        "已放弃"
    } else if t.done {
        "已完成"
    } else {
        "待办"
    }
}

fn when(d: Option<NaiveDateTime>, all_day: bool) -> String {
    d.map(|d| {
        if all_day {
            d.format("%Y-%m-%d").to_string()
        } else {
            d.format("%Y-%m-%d %H:%M").to_string()
        }
    })
    .unwrap_or_default()
}

fn reminder(t: &Task) -> String {
    let Some(alert) = t.alert else {
        return String::new();
    };
    let mut s = schedule::alarm(Some(alert));
    if t.persistent {
        s.push_str("（持续）");
    }
    if let Some(until) = t.snooze {
        s.push_str(&format!("，已延后至 {}", until.format("%m-%d %H:%M")));
    }
    s
}

fn subtasks(t: &Task) -> String {
    t.checks
        .iter()
        .map(|(done, text)| format!("{} {}", if *done { "[x]" } else { "[ ]" }, text.trim()))
        .collect::<Vec<_>>()
        .join("\n")
}

fn description(t: &Task) -> String {
    let mut out = t.notes.trim().to_string();
    for (_, tail) in &t.pictures {
        let tail = tail.trim();
        if tail.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(tail);
    }
    out
}

fn row(t: &Task) -> Vec<String> {
    vec![
        t.title.clone(),
        status(t).into(),
        if t.list.trim().is_empty() {
            "收集箱".into()
        } else {
            t.list.clone()
        },
        PRIORITY[t.priority.min(PRIORITY.len() - 1)].into(),
        when(t.start, t.all_day),
        when(t.due, t.all_day),
        reminder(t),
        if t.repeat > 0 {
            REPEAT[t.repeat.min(REPEAT.len() - 1)].into()
        } else {
            String::new()
        },
        t.labels().collect::<Vec<_>>().join(" "),
        subtasks(t),
        description(t),
        when(t.done_at, false),
    ]
}

/// 当前页签展示的任务（与界面一致：未完成在上、已完成折叠区在下，各自置顶优先）。
pub fn table(data: &Data, view: &View, today: NaiveDate) -> Vec<Vec<String>> {
    let active: Vec<&Task> = data
        .tasks
        .iter()
        .filter(|t| t.visible(view, today))
        .collect();
    let completed: Vec<&Task> = if !data.preferences.hide_completed
        && matches!(view, View::Inbox | View::List(_) | View::All | View::Tag(_))
    {
        data.tasks
            .iter()
            .filter(|t| {
                t.done
                    && !t.abandoned
                    && !t.note
                    && match view {
                        View::Inbox => t.list.is_empty(),
                        View::List(s) => &t.list == s,
                        View::All => true,
                        View::Tag(s) => t.labels().any(|x| x == s),
                        _ => false,
                    }
            })
            .collect()
    } else {
        Vec::new()
    };
    let (mut active, mut completed) = (active, completed);
    if *view == View::Done {
        active.sort_by_key(|t| done_order_key(t));
    } else {
        active.sort_by_key(|t| !t.pinned);
    }
    completed.sort_by_key(|t| done_order_key(t));
    active.into_iter().chain(completed).map(row).collect()
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // XML 1.0 不允许除制表、换行、回车以外的控制字符
            c if (c as u32) < 0x20 && c != '\n' && c != '\t' && c != '\r' => {}
            _ => out.push(c),
        }
    }
    out
}

fn col_name(mut i: usize) -> String {
    let mut s = String::new();
    i += 1;
    while i > 0 {
        let r = (i - 1) % 26;
        s.insert(0, (b'A' + r as u8) as char);
        i = (i - 1) / 26;
    }
    s
}

/// 工作表名：去掉 Excel 不允许的字符并限制 31 个字符。
pub fn sheet_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !":\\/?*[]".contains(*c))
        .take(31)
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        "任务列表".into()
    } else {
        cleaned.to_string()
    }
}

pub fn file_name(view: &str, now: NaiveDateTime) -> String {
    let safe: String = view
        .chars()
        .filter(|c| !"\\/:*?\"<>|\r\n\t".contains(*c))
        .collect();
    let name = safe.trim();
    format!(
        "Taskly-{}-{}.xlsx",
        if name.is_empty() { "任务列表" } else { name },
        now.format("%Y%m%d-%H%M")
    )
}

/// 用户只输入了文件名时补上 .xlsx 扩展名。
fn with_xlsx(path: PathBuf) -> PathBuf {
    if path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("xlsx"))
    {
        path
    } else {
        let mut s = path.into_os_string();
        s.push(".xlsx");
        PathBuf::from(s)
    }
}

fn sheet_xml(rows: &[Vec<String>]) -> String {
    let last_col = col_name(HEADERS.len() - 1);
    let total = rows.len() + 1;
    let mut x = String::new();
    x.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n");
    x.push_str("<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">");
    x.push_str(&format!("<dimension ref=\"A1:{last_col}{total}\"/>"));
    x.push_str("<sheetViews><sheetView workbookViewId=\"0\"><pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/><selection pane=\"bottomLeft\" activeCell=\"A2\" sqref=\"A2\"/></sheetView></sheetViews>");
    x.push_str("<sheetFormatPr defaultRowHeight=\"16\"/>");
    x.push_str("<cols>");
    for (i, w) in WIDTHS.iter().enumerate() {
        x.push_str(&format!(
            "<col min=\"{n}\" max=\"{n}\" width=\"{w}\" customWidth=\"1\"/>",
            n = i + 1
        ));
    }
    x.push_str("</cols><sheetData>");
    x.push_str("<row r=\"1\" ht=\"22\" customHeight=\"1\">");
    for (c, h) in HEADERS.iter().enumerate() {
        x.push_str(&format!(
            "<c r=\"{}{}\" s=\"1\" t=\"inlineStr\"><is><t>{}</t></is></c>",
            col_name(c),
            1,
            escape(h)
        ));
    }
    x.push_str("</row>");
    for (r, row) in rows.iter().enumerate() {
        let rn = r + 2;
        x.push_str(&format!("<row r=\"{rn}\">"));
        for c in 0..HEADERS.len() {
            let val = row.get(c).map(String::as_str).unwrap_or("");
            if val.is_empty() {
                // 空单元格也要写出并套用边框样式，保证整个内容区域都有网格线。
                x.push_str(&format!("<c r=\"{}{rn}\" s=\"2\"/>", col_name(c)));
                continue;
            }
            x.push_str(&format!(
                "<c r=\"{}{rn}\" s=\"2\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                col_name(c),
                escape(val)
            ));
        }
        x.push_str("</row>");
    }
    x.push_str("</sheetData>");
    x.push_str(&format!("<autoFilter ref=\"A1:{last_col}{total}\"/>"));
    x.push_str("</worksheet>");
    x
}

const STYLES_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="2"><font><sz val="11"/><name val="Microsoft YaHei"/></font><font><b/><sz val="11"/><name val="Microsoft YaHei"/></font></fonts><fills count="3"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor rgb="FFDDEBF7"/><bgColor indexed="64"/></patternFill></fill></fills><borders count="2"><border><left/><right/><top/><bottom/><diagonal/></border><border><left style="thin"><color rgb="FFB0B7C3"/></left><right style="thin"><color rgb="FFB0B7C3"/></right><top style="thin"><color rgb="FFB0B7C3"/></top><bottom style="thin"><color rgb="FFB0B7C3"/></bottom><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="3"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="2" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="center" vertical="center"/></xf><xf numFmtId="0" fontId="0" fillId="0" borderId="1" xfId="0" applyBorder="1" applyAlignment="1"><alignment vertical="top" wrapText="1"/></xf></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#;

fn workbook_xml(sheet: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="{}" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
        escape(sheet)
    )
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// 最小 zip 写入器：所有条目以 stored（不压缩）方式保存，足够容纳几 MB 的 XML。
struct Zip {
    data: Vec<u8>,
    central: Vec<u8>,
    count: u16,
    time: u16,
    date: u16,
}

impl Zip {
    fn new(now: NaiveDateTime) -> Self {
        let (h, m, s) = (
            chrono::Timelike::hour(&now) as u16,
            chrono::Timelike::minute(&now) as u16,
            chrono::Timelike::second(&now) as u16,
        );
        let (y, mo, d) = (
            chrono::Datelike::year(&now) as u16,
            chrono::Datelike::month(&now) as u16,
            chrono::Datelike::day(&now) as u16,
        );
        Self {
            data: Vec::new(),
            central: Vec::new(),
            count: 0,
            time: (h << 11) | (m << 5) | (s / 2),
            date: ((y.saturating_sub(1980)) << 9) | (mo << 5) | d,
        }
    }

    fn add(&mut self, name: &str, body: &str) {
        let name = name.as_bytes();
        let bytes = body.as_bytes();
        let crc = crc32(bytes);
        let len = bytes.len() as u32;
        let offset = self.data.len() as u32;
        let push16 = |v: &mut Vec<u8>, x: u16| v.extend_from_slice(&x.to_le_bytes());
        let push32 = |v: &mut Vec<u8>, x: u32| v.extend_from_slice(&x.to_le_bytes());
        push32(&mut self.data, 0x0403_4b50);
        push16(&mut self.data, 20);
        push16(&mut self.data, 0x0800); // UTF-8 文件名
        push16(&mut self.data, 0); // stored
        push16(&mut self.data, self.time);
        push16(&mut self.data, self.date);
        push32(&mut self.data, crc);
        push32(&mut self.data, len);
        push32(&mut self.data, len);
        push16(&mut self.data, name.len() as u16);
        push16(&mut self.data, 0);
        self.data.extend_from_slice(name);
        self.data.extend_from_slice(bytes);

        push32(&mut self.central, 0x0201_4b50);
        push16(&mut self.central, 20);
        push16(&mut self.central, 20);
        push16(&mut self.central, 0x0800);
        push16(&mut self.central, 0);
        push16(&mut self.central, self.time);
        push16(&mut self.central, self.date);
        push32(&mut self.central, crc);
        push32(&mut self.central, len);
        push32(&mut self.central, len);
        push16(&mut self.central, name.len() as u16);
        push16(&mut self.central, 0); // extra
        push16(&mut self.central, 0); // comment
        push16(&mut self.central, 0); // disk
        push16(&mut self.central, 0); // internal attr
        push32(&mut self.central, 0); // external attr
        push32(&mut self.central, offset);
        self.central.extend_from_slice(name);
        self.count += 1;
    }

    fn finish(mut self) -> Vec<u8> {
        let start = self.data.len() as u32;
        let size = self.central.len() as u32;
        self.data.extend_from_slice(&self.central);
        let push16 = |v: &mut Vec<u8>, x: u16| v.extend_from_slice(&x.to_le_bytes());
        let push32 = |v: &mut Vec<u8>, x: u32| v.extend_from_slice(&x.to_le_bytes());
        push32(&mut self.data, 0x0605_4b50);
        push16(&mut self.data, 0);
        push16(&mut self.data, 0);
        push16(&mut self.data, self.count);
        push16(&mut self.data, self.count);
        push32(&mut self.data, size);
        push32(&mut self.data, start);
        push16(&mut self.data, 0);
        self.data
    }
}

pub fn xlsx_bytes(sheet: &str, rows: &[Vec<String>], now: NaiveDateTime) -> Vec<u8> {
    let mut zip = Zip::new(now);
    zip.add(
        "[Content_Types].xml",
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/></Types>"#,
    );
    zip.add(
        "_rels/.rels",
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
    );
    zip.add("xl/workbook.xml", &workbook_xml(sheet));
    zip.add(
        "xl/_rels/workbook.xml.rels",
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#,
    );
    zip.add("xl/styles.xml", STYLES_XML);
    zip.add("xl/worksheets/sheet1.xml", &sheet_xml(rows));
    zip.finish()
}

pub fn write_xlsx(path: &std::path::Path, sheet: &str, rows: &[Vec<String>], now: NaiveDateTime) -> std::io::Result<()> {
    std::fs::write(path, xlsx_bytes(&sheet_name(sheet), rows, now))
}

#[cfg(windows)]
pub fn choose_path(default_name: &str) -> std::io::Result<Option<PathBuf>> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::core::w;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
    let mut buf: Vec<u16> = default_name.encode_utf16().collect();
    buf.push(0);
    buf.resize(32768, 0);
    // SAFETY: 同步调用；过滤器与扩展名以 NUL 结尾，路径缓冲区有 nMaxFile 个 UTF-16 单元。
    let ok = unsafe {
        let mut dialog = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: GetActiveWindow(),
            lpstrTitle: w!("导出任务列表"),
            lpstrFilter: w!("Excel 工作簿 (*.xlsx)\0*.xlsx\0"),
            lpstrFile: buf.as_mut_ptr(),
            nMaxFile: buf.len() as u32,
            lpstrDefExt: w!("xlsx"),
            Flags: OFN_OVERWRITEPROMPT
                | OFN_PATHMUSTEXIST
                | OFN_NOCHANGEDIR
                | OFN_HIDEREADONLY
                | OFN_EXPLORER,
            ..Default::default()
        };
        GetSaveFileNameW(&mut dialog)
    };
    if ok == 0 {
        // 用户在对话框里取消时 CommDlgExtendedError 返回 0。
        let code = unsafe { CommDlgExtendedError() };
        return if code == 0 {
            Ok(None)
        } else {
            Err(std::io::Error::other(format!("无法打开保存对话框 ({code})")))
        };
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let path: PathBuf = OsString::from_wide(&buf[..len]).into();
    Ok(Some(with_xlsx(path)))
}

#[cfg(not(windows))]
pub fn choose_path(default_name: &str) -> std::io::Result<Option<PathBuf>> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let downloads = home.join("Downloads");
    let dir = if downloads.is_dir() { downloads } else { home };
    Ok(Some(with_xlsx(dir.join(default_name))))
}

impl App {
    pub(super) fn export_current(&mut self, now: NaiveDateTime) {
        let rows = table(&self.data, &self.view, now.date());
        let name = file_name(self.view.name(), now);
        match choose_path(&name) {
            Ok(Some(path)) => match write_xlsx(&path, self.view.name(), &rows, now) {
                Ok(()) => {
                    self.error.clear();
                    self.toast = Some((
                        format!("已导出 {} 条任务：{}", rows.len(), path.display()),
                        std::time::Instant::now(),
                    ));
                }
                Err(err) => self.error = format!("导出失败：{err}"),
            },
            Ok(None) => {}
            Err(err) => self.error = format!("导出失败：{err}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    #[test]
    fn crc32_known_vector() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn xml_escape_and_cols() {
        assert_eq!(escape("a<b>&\"c\"\u{1}"), "a&lt;b&gt;&amp;&quot;c&quot;");
        assert_eq!(col_name(0), "A");
        assert_eq!(col_name(11), "L");
        assert_eq!(col_name(26), "AA");
    }

    #[test]
    fn table_matches_views_and_includes_completed() {
        let now = date("2026-12-17 10:00");
        let today = now.date();
        let mut data = Data::default();
        data.add(Task {
            title: "周内任务".into(),
            due: Some(date("2026-12-19 09:00")),
            priority: 3,
            tags: "研发 重要".into(),
            checks: vec![(true, "子项一".into()), (false, "子项二".into())],
            ..Default::default()
        });
        data.add(Task {
            title: "下周任务".into(),
            due: Some(date("2026-12-30 09:00")),
            ..Default::default()
        });
        let rows = table(&data, &View::Week, today);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0][0], "周内任务");
        assert_eq!(rows[0][3], "高");
        assert_eq!(rows[0][8], "研发 重要");
        assert_eq!(rows[0][9], "[x] 子项一\n[ ] 子项二");

        // 收集箱：已完成的任务也按界面「已完成」区域一并导出，置顶在前。
        let mut data = Data::default();
        data.add(Task {
            title: "已完成项".into(),
            list: String::new(),
            done: true,
            done_at: Some(now),
            ..Default::default()
        });
        data.add(Task {
            title: "普通项".into(),
            ..Default::default()
        });
        data.add(Task {
            title: "置顶项".into(),
            pinned: true,
            ..Default::default()
        });
        let rows = table(&data, &View::Inbox, today);
        let titles: Vec<&str> = rows.iter().map(|r| r[0].as_str()).collect();
        assert_eq!(titles, vec!["置顶项", "普通项", "已完成项"]);
        assert_eq!(rows[2][1], "已完成");
        assert_eq!(rows[0][2], "收集箱");
        // 其余视图不混入已完成任务
        assert!(table(&data, &View::Today, today).is_empty());
    }

    #[test]
    fn sheet_and_file_names_are_sanitized() {
        assert_eq!(sheet_name("最近七天"), "最近七天");
        assert_eq!(sheet_name("a/b:c*?[x]"), "abcx");
        assert_eq!(sheet_name("   "), "任务列表");
        let name = file_name("最近七天", date("2026-12-17 14:45"));
        assert_eq!(name, "Taskly-最近七天-20261217-1445.xlsx");
        assert_eq!(
            with_xlsx(PathBuf::from(r"C:\tmp\a.b")),
            PathBuf::from(r"C:\tmp\a.b.xlsx")
        );
        assert_eq!(
            with_xlsx(PathBuf::from(r"C:\tmp\a.XLSX")),
            PathBuf::from(r"C:\tmp\a.XLSX")
        );
    }

    #[test]
    fn xlsx_contains_worksheet_parts_and_cells() {
        let now = date("2026-12-17 14:45");
        let rows = vec![vec!["标题<&>".to_string(), "待办".to_string()]];
        let bytes = xlsx_bytes("最近七天", &rows, now);
        assert_eq!(&bytes[..4], b"PK\x03\x04");
        // 结束记录
        assert_eq!(&bytes[bytes.len() - 22..bytes.len() - 18], b"PK\x05\x06");
        let text = String::from_utf8_lossy(&bytes);
        for part in [
            "[Content_Types].xml",
            "_rels/.rels",
            "xl/workbook.xml",
            "xl/worksheets/sheet1.xml",
            "xl/styles.xml",
        ] {
            assert!(text.contains(part), "缺少部件 {part}");
        }
        assert!(text.contains("标题&lt;&amp;&gt;"));
        assert!(text.contains("name=\"最近七天\""));
        assert!(text.contains("autoFilter ref=\"A1:L2\""));
        // 空单元格也必须存在并带样式（s="2" 有边框），否则表格右侧会出现无边框空白
        assert!(text.contains("<c r=\"C2\" s=\"2\"/>"));
        assert!(text.contains("<c r=\"L2\" s=\"2\"/>"));
        let rows = vec![
            vec!["标题<&>".to_string(), "待办".to_string()],
            vec!["多行\n描述".to_string(), "已完成".to_string()],
        ];
        let bytes = xlsx_bytes("最近七天", &rows, now);
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("多行\n描述"));
        // 压缩包中央目录记录 6 个部件，文件大小合理且结尾完整
        assert_eq!(bytes[bytes.len() - 12..bytes.len() - 10], [6, 0]);
        assert!(bytes.len() > 4000);
    }
}
