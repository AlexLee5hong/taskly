use super::*;

pub(super) const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

// 自绘组件和 egui 控件共享同一份 Visuals，不依赖进程全局状态。
pub(super) fn ink(ui: &Ui) -> Color32 {
    ui.visuals().text_color()
}
pub(super) fn dim(ui: &Ui) -> Color32 {
    ui.visuals().widgets.noninteractive.fg_stroke.color
}
pub(super) fn accent(ui: &Ui) -> Color32 {
    ui.visuals().hyperlink_color
}
pub(super) fn hover(ui: &Ui) -> Color32 {
    ui.visuals().widgets.hovered.weak_bg_fill
}
pub(super) fn active(ui: &Ui) -> Color32 {
    ui.visuals().selection.bg_fill
}
pub(super) fn line_color(ui: &Ui) -> Color32 {
    ui.visuals().widgets.noninteractive.bg_stroke.color
}

pub(super) fn primary(ui: &Ui, label: RichText) -> Button<'static> {
    Button::new(label.color(ui.visuals().panel_fill)).fill(accent(ui))
}

#[cfg(test)]
pub(super) fn configure(ctx: &Context) {
    apply_skin(ctx, Skin::Night);
}

/// 任务行的可拖拽形态：普通行不能拖；收集箱 / 清单按上下顺序拖；
/// 四象限按「拖到别的象限改判轻重缓急」拖。
#[derive(Clone, Copy, PartialEq)]
pub(super) enum RowMode {
    Plain,
    Sortable,
    Grab,
}

pub(super) fn apply_skin(ctx: &Context, skin: Skin) {
    let (paper, accent, dark) = skin.palette();
    ctx.set_theme(if dark { Theme::Dark } else { Theme::Light });
    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(7., 8.);
        s.spacing.button_padding = vec2(8., 5.);
        s.spacing.interact_size.y = 26.;
        for (style, size) in [
            (TextStyle::Body, 14.),
            (TextStyle::Button, 14.),
            (TextStyle::Heading, 19.),
            (TextStyle::Small, 12.),
        ] {
            s.text_styles.insert(style, FontId::proportional(size));
        }
        let v = &mut s.visuals;
        *v = if dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        let night = skin == Skin::Night;
        let tint = |amount: f32, gray| {
            if night {
                Color32::from_gray(gray)
            } else {
                paper.lerp_to_gamma(accent, amount)
            }
        };
        let ink = if dark { rgb(0xeceef4) } else { rgb(0x202633) };
        let dim = if dark { rgb(0xbac1cf) } else { rgb(0x4d5766) };
        v.panel_fill = paper;
        v.window_fill = tint(0.032, 36);
        v.faint_bg_color = tint(0.065, 35);
        v.extreme_bg_color = tint(0.045, 33);
        v.code_bg_color = v.faint_bg_color;
        v.selection.bg_fill = tint(0.16, 52);
        v.selection.stroke = Stroke::new(1_f32, accent);
        v.text_cursor.stroke.color = accent;
        v.override_text_color = Some(ink);
        v.hyperlink_color = accent;
        v.warn_fg_color = if dark { rgb(0xf6be4c) } else { rgb(0x844900) };
        v.error_fg_color = if dark { rgb(0xff9388) } else { rgb(0xb12332) };
        v.window_stroke = Stroke::new(1_f32, tint(0.24, 64));
        v.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, tint(0.14, 44));
        v.widgets.noninteractive.fg_stroke.color = dim;
        v.widgets.noninteractive.bg_fill = v.faint_bg_color;
        for (w, bg) in [
            (&mut v.widgets.inactive, tint(0.09, 45)),
            (&mut v.widgets.hovered, tint(0.115, 48)),
            (&mut v.widgets.active, v.selection.bg_fill),
            (&mut v.widgets.open, v.selection.bg_fill),
        ] {
            w.bg_fill = bg;
            w.weak_bg_fill = bg;
            w.bg_stroke.color = tint(0.25, 65);
            w.fg_stroke.color = ink;
        }
    });
    ctx.request_repaint();
}

pub(super) fn icon(ui: &Ui, c: Pos2, view: &View, color: Color32) {
    let p = ui.painter();
    let stroke = Stroke::new(1.35_f32, color);
    let line = |x, y, a, b| {
        p.line_segment([c + vec2(x, y), c + vec2(a, b)], stroke);
    };
    let square = || {
        p.rect_stroke(
            Rect::from_center_size(c, vec2(14., 14.)),
            3.,
            stroke,
            StrokeKind::Inside,
        );
    };
    let accent = accent(ui);
    let highlight = Stroke::new(stroke.width, accent);
    let at = |x, y| c + vec2(x, y);
    match view {
        View::Focus => {
            p.circle_stroke(at(0., 0.75), 6., stroke);
            line(-1.5, -7.5, 1.5, -7.5);
            line(0., -7.5, 0., -5.25);
            line(4.5, -3.75, 6., -5.25);
            p.line_segment([at(0., -2.25), at(0., 0.75)], highlight);
            p.line_segment([at(0., 0.75), at(2.25, 2.25)], highlight);
        }
        View::Stats => {
            // 柱状统计图：L 形坐标轴 + 三根高低递增的柱子，中间一根用强调蓝。
            line(-6.5, -6.5, -6.5, 6.);
            line(-6.5, 6., 6.5, 6.);
            for (x, top, main) in [(-2.75, 1.5, false), (0.5, -2.2, true), (3.75, -5., false)] {
                let bar = if main {
                    Stroke::new(2.6_f32, accent)
                } else {
                    Stroke::new(2.6_f32, color)
                };
                p.line_segment([at(x, top), at(x, 3.6)], bar);
            }
        }
        View::Today | View::Week => {
            square();
            line(-6., -2., 6., -2.);
            for x in [-3., 3.] {
                line(x, -8., x, -5.);
            }
            if *view == View::Today {
                p.circle_filled(c + vec2(0., 2.), 1.6, color);
            } else {
                line(-3., 2., 3., 2.);
            }
        }
        View::Abandoned => {
            square();
            line(-3., 0., 3., 0.);
        }
        View::Notes => {
            square();
            line(-4., -2., 4., -2.);
            line(-4., 2., 1., 2.);
        }
        View::Done => {
            square();
            line(-4., 0., -1., 3.);
            line(-1., 3., 4., -3.);
        }
        View::Inbox => {
            p.add(Shape::closed_line(
                vec![
                    at(-7., 0.75),
                    at(-5., -5.25),
                    at(5., -5.25),
                    at(7., 0.75),
                    at(7., 5.),
                    at(6., 6.),
                    at(-6., 6.),
                    at(-7., 5.),
                ],
                stroke,
            ));
            p.add(Shape::line(
                vec![
                    at(-6.75, 0.75),
                    at(-3., 0.75),
                    at(-1.5, 3.),
                    at(1.5, 3.),
                    at(3., 0.75),
                    at(6.75, 0.75),
                ],
                highlight,
            ));
        }
        View::Calendar => {
            p.rect_stroke(
                Rect::from_center_size(at(0., 0.75), vec2(13.5, 12.)),
                2.,
                stroke,
                StrokeKind::Middle,
            );
            line(-6.75, -1.5, 6.75, -1.5);
            for x in [-3., 3.] {
                line(x, -6.75, x, -3.75);
            }
            p.line_segment([at(-2.25, 2.25), at(-0.75, 3.75)], highlight);
            p.line_segment([at(-0.75, 3.75), at(2.25, 0.75)], highlight);
        }
        View::Matrix => {
            for x in [-4., 4.] {
                for y in [-4., 4.] {
                    let cell = Rect::from_center_size(at(x, y), vec2(5.5, 5.5));
                    if x > 0. && y < 0. {
                        p.rect_filled(cell, 1., accent);
                    } else {
                        p.rect_stroke(cell, 1., stroke, StrokeKind::Middle);
                    }
                }
            }
        }
        View::All => {
            for x in [-4., 4.] {
                for y in [-4., 4.] {
                    p.rect_stroke(
                        Rect::from_center_size(c + vec2(x, y), vec2(5.5, 5.5)),
                        1.,
                        stroke,
                        StrokeKind::Inside,
                    );
                }
            }
        }
        View::List(_) => {
            for y in [-4., 0., 4.] {
                line(-6., y, -4., y);
                line(-2., y, 7., y);
            }
        }
        View::Tag(_) => {
            for d in [-3., 3.] {
                line(-7., d, 7., d);
                line(d + 1., -7., d - 1., 7.);
            }
        }
    }
}

/// 优先级对应的旗子颜色：无 / 低 / 中 / 高，与四象限同色：
/// 高 = 重要且紧急·红，中 = 重要不紧急·黄，低 = 不重要但紧急·蓝，无 = 不重要不紧急·绿
pub(super) fn priority_colors(ui: &Ui) -> [Color32; 4] {
    let v = ui.visuals();
    [
        if v.dark_mode {
            rgb(0x3dcda7)
        } else {
            rgb(0x006a52)
        },
        if v.dark_mode {
            rgb(0x75b1ff)
        } else {
            rgb(0x2058a4)
        },
        v.warn_fg_color,
        v.error_fg_color,
    ]
}

/// 一排单选的彩色小旗子（无 / 低 / 中 / 高），选中的旗子带背景高亮。
/// 返回被点击的优先级索引，未点击时返回 None。
pub(super) fn priority_flags(ui: &mut Ui, priority: usize) -> Option<usize> {
    let hint = ["无优先级", "低优先级", "中优先级", "高优先级"];
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.;
        for (i, color) in priority_colors(ui).iter().enumerate() {
            let (r, res) = ui.allocate_exact_size(vec2(28., 22.), Sense::click());
            let p = ui.painter();
            if priority == i {
                p.rect_filled(r, 4., active(ui));
            } else if res.hovered() {
                p.rect_filled(r, 4., hover(ui));
            }
            let c = r.center();
            let s = Stroke::new(1.4_f32, *color);
            p.line_segment([c + vec2(-6., -6.), c + vec2(-6., 6.)], s);
            p.add(Shape::convex_polygon(
                vec![
                    c + vec2(-6., -6.),
                    c + vec2(5., -6.),
                    c + vec2(5., 1.),
                    c + vec2(-6., 1.),
                ],
                if i == 0 { Color32::TRANSPARENT } else { *color },
                s,
            ));
            if res
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(hint[i])
                .clicked()
            {
                picked = Some(i);
            }
        }
    });
    picked
}

pub(super) fn magnifier(p: &Painter, c: Pos2, color: Color32) {
    p.circle_stroke(c + vec2(-1., -1.), 5.2, Stroke::new(1.4_f32, color));
    p.line_segment(
        [c + vec2(2.6, 2.6), c + vec2(6.4, 6.4)],
        Stroke::new(1.8_f32, color),
    );
}

pub(super) fn empty_detail(ui: &mut Ui) {
    let r = ui.available_rect_before_wrap();
    let p = ui.painter();
    let shade = line_color(ui);
    let stroke = Stroke::new(1.3_f32, shade);
    for i in 0..32 {
        let c = r.min
            + vec2(
                ((i * 37) % 101) as f32 * r.width() / 101.,
                ((i * 59) % 97) as f32 * r.height() / 97.,
            );
        if i % 4 == 0 {
            for d in [vec2(3., 0.), vec2(0., 3.)] {
                p.line_segment([c - d, c + d], stroke);
            }
        } else {
            p.circle_filled(c, 1., shade);
        }
    }
    let c = r.center_bottom() - vec2(0., 85.);
    let at = |x: f32, y: f32| c + vec2(x + 0.32 * y, y - 0.32 * x);
    for x in [-54., 0.] {
        p.add(Shape::closed_line(
            vec![at(x, -34.), at(x + 54., -34.), at(x + 54., 34.), at(x, 34.)],
            stroke,
        ));
        for y in [-21., -11., -1.] {
            p.line_segment([at(x + 9., y), at(x + 42., y)], stroke);
        }
    }
    p.circle_stroke(at(-81., -20.), 15., stroke);
    p.line_segment([at(-88., -20.), at(-83., -15.)], stroke);
    p.line_segment([at(-83., -15.), at(-74., -25.)], stroke);
}

pub(super) fn task_row(
    ui: &mut Ui,
    t: &Task,
    selected: bool,
    now: NaiveDateTime,
    mode: RowMode,
    show_dates: bool,
) -> (bool, bool, bool, Response) {
    let sortable = mode == RowMode::Sortable;
    let grab = mode != RowMode::Plain;
    let date = t.due.or(t.start);
    let mut meta = Vec::new();
    if t.pinned {
        meta.push("置顶".to_string());
    }
    if t.focus_minutes > 0 {
        meta.push(format!("预计 {} 分钟", t.focus_minutes));
    }
    if show_dates && date.is_some() {
        meta.push(schedule::summary(t));
        if t.alert.is_some() {
            meta.push(schedule::alarm(t.alert));
        }
    }
    if t.repeat > 0 {
        meta.push(REPEAT[t.repeat].to_string());
    }
    meta.extend(t.labels().map(|s| format!("#{s}")));
    let h = if meta.is_empty() { 36. } else { 53. };
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let x = r.left() + if t.parent == 0 { 18. } else { 35. };
    let c = pos2(x, r.top() + 18.);
    // 可排序时行首留一条抓手机：它自带拖拽 sense，并且不能和复选框的点击区重叠——
    // 否则按住抓手拖动会被只有 click 的复选框吃掉，表现就是「拖不动」。
    let grip = sortable.then(|| {
        ui.interact(
            Rect::from_min_max(r.min, pos2(x - 4., r.bottom())),
            ui.id().with("grip"),
            Sense::click_and_drag(),
        )
        .on_hover_cursor(CursorIcon::Grab)
        .on_hover_text("按住拖动调整顺序")
    });
    let grip_hover = grip.as_ref().is_some_and(|g| g.hovered() || g.dragged());
    let check = ui
        .interact(
            Rect::from_min_max(
                pos2(if sortable { x - 4. } else { r.left() }, r.top()),
                pos2(x + 15., r.bottom()),
            ),
            ui.id().with("check"),
            if sortable {
                Sense::click_and_drag()
            } else {
                Sense::click()
            },
        )
        .on_hover_cursor(if grab {
            CursorIcon::Grab
        } else {
            CursorIcon::PointingHand
        });
    // 右侧删除按钮：交互区恒定占位（图标只在整行被悬停时才画），
    // 避免鼠标移到按钮上时因布局变化导致图标反复闪烁。
    let del_size = 24.;
    let del_rect = Rect::from_center_size(
        pos2(r.right() - del_size / 2. - 5., r.center().y),
        vec2(del_size, del_size),
    );
    let body = Rect::from_min_max(
        pos2(x + 15., r.top()),
        pos2(del_rect.left() - 2., r.bottom()),
    );
    let row = ui
        .interact(
            body,
            ui.id().with("title"),
            if sortable {
                Sense::click_and_drag()
            } else {
                Sense::click()
            },
        )
        .on_hover_cursor(if grab {
            CursorIcon::Grab
        } else {
            CursorIcon::PointingHand
        });
    // 行尾删除热区：与行本身共用悬停状态，只有指针落在这一行上时才可见可点。
    let del = ui
        .interact(del_rect, ui.id().with("del"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("删除任务");
    let hovered = row.hovered() || check.hovered() || grip_hover || del.hovered();
    let p = ui.painter();
    if selected || hovered {
        p.rect_filled(r, 5., if selected { active(ui) } else { hover(ui) });
    }
    // 可拖拽排序时，悬停显示抓手点，提示这一行可以按住拖动。
    if sortable && (row.hovered() || row.dragged() || grip_hover) {
        for dy in [-5., 0., 5.] {
            p.circle_filled(pos2(r.left() + 9., c.y + dy), 1.2, dim(ui));
        }
    }
    p.hline(r.x_range(), r.bottom(), Stroke::new(1_f32, line_color(ui)));
    let color = priority_colors(ui)[t.priority.min(3)];
    let b = Rect::from_center_size(c, vec2(13., 13.));
    if t.note || t.abandoned {
        icon(
            ui,
            c,
            if t.note {
                &View::Notes
            } else {
                &View::Abandoned
            },
            dim(ui),
        );
    } else if t.done {
        p.rect_filled(b, 3., active(ui));
        icon(ui, c, &View::Done, dim(ui));
    } else {
        p.rect_stroke(
            b,
            3.,
            Stroke::new(1.4_f32, if check.hovered() { ink(ui) } else { color }),
            StrokeKind::Inside,
        );
    }
    let clip = p.with_clip_rect(body.shrink2(vec2(4., 0.)));
    let title = clip.text(
        pos2(body.left() + 5., c.y),
        Align2::LEFT_CENTER,
        &t.title,
        FontId::proportional(14.),
        if t.done { dim(ui) } else { ink(ui) },
    );
    if t.done {
        clip.hline(
            title.x_range(),
            title.center().y,
            Stroke::new(1_f32, dim(ui)),
        );
    }
    let info = meta.join("    ");
    if !info.is_empty() {
        clip.text(
            pos2(body.left() + 5., c.y + 19.),
            Align2::LEFT_CENTER,
            &info,
            FontId::proportional(12.),
            if show_dates && !t.done && date.is_some_and(|d| d < now) {
                ui.visuals().error_fg_color
            } else {
                dim(ui)
            },
        );
    }
    // 悬停时在行尾浮现垃圾桶图标；点击交给调用方走原有的确认删除弹窗。
    if hovered {
        let ink = if del.hovered() {
            ui.visuals().error_fg_color
        } else {
            dim(ui)
        };
        let stroke = Stroke::new(1.3_f32, ink);
        let dc = del_rect.center();
        p.line_segment([dc + vec2(-5., -6.), dc + vec2(5., -6.)], stroke);
        p.line_segment([dc + vec2(-2., -7.5), dc + vec2(-2., -6.)], stroke);
        p.line_segment([dc + vec2(2., -7.5), dc + vec2(2., -6.)], stroke);
        p.add(Shape::closed_line(
            vec![
                dc + vec2(-4., -4.),
                dc + vec2(4., -4.),
                dc + vec2(3., 7.),
                dc + vec2(-3., 7.),
            ],
            stroke,
        ));
        for dx in [-1.8, 1.8] {
            p.line_segment(
                [dc + vec2(dx, -1.), dc + vec2(dx, 4.)],
                Stroke::new(1_f32, ink),
            );
        }
    }
    let mut response = row.union(check.clone());
    if let Some(grip) = grip {
        response = response.union(grip);
    }
    let clicked = row.clicked() || ((t.note || t.abandoned) && check.clicked());
    let mut hint = format!("{}\n{}", t.title, info);
    if sortable {
        hint.push_str("\n按住拖动可调整顺序");
    } else if grab {
        hint.push_str("\n按住拖到别的象限可改判轻重缓急");
    }
    row.on_hover_text(hint.trim());
    let toggle = check.clicked();
    check.on_hover_text(if t.done {
        "重新打开"
    } else {
        PRIORITY[t.priority]
    });
    (
        toggle && !t.note && !t.abandoned,
        clicked,
        del.clicked(),
        response,
    )
}
