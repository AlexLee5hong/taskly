use super::*;
use Skin::*;

const COLORS: [Skin; 12] = [
    White, Blue, Turquoise, Celadon, Reed, Apricot, Peach, Lilac, Sandalwood, Navy, Graphite, Night,
];
const SEASONS: [Skin; 4] = [Spring, Summer, Autumn, Winter];
const CITIES: [Skin; 4] = [Guangzhou, Shanghai, Hangzhou, Shenzhen];

impl Skin {
    // 名称、预览渐变、工作区底色、强调色。浅色主题的强调色比色卡更深，以便阅读小字。
    fn spec(self) -> (&'static str, u32, u32, u32, u32) {
        match self {
            White => ("默认", 0xffffff, 0xf4f5f8, 0xffffff, 0x2453bf),
            Blue => ("晴蓝", 0x769aff, 0x4369f3, 0xf3f7ff, 0x194db8),
            Turquoise => ("松石", 0x85dfcc, 0x21bfa2, 0xeffbf8, 0x006456),
            Celadon => ("秘青", 0x96cbcb, 0x57a9b4, 0xeff9fa, 0x145c68),
            Reed => ("蒹葭", 0xe4f0df, 0xabcc93, 0xf5faef, 0x406024),
            Apricot => ("杏黄", 0xffd080, 0xffa854, 0xfff8ed, 0x8d4600),
            Peach => ("桃夭", 0xffb6b3, 0xe87d92, 0xfff4f5, 0xa12b53),
            Lilac => ("暮山紫", 0xe8d4ed, 0x9ca3e1, 0xf7f5ff, 0x6141a9),
            Sandalwood => ("沉香", 0xcbb0a0, 0xa17d60, 0xf9f5f0, 0x784625),
            Navy => ("藏蓝", 0x3e5087, 0x242f50, 0x161e36, 0x9abaff),
            Graphite => ("灰色", 0x51545c, 0x303541, 0x23262e, 0xc0cce0),
            Night => ("暗夜", 0x222222, 0x181818, 0x1a1a1a, 0x75b1ff),
            Spring => ("春季", 0xd8efaa, 0xa8db97, 0xf1fbee, 0x246530),
            Summer => ("夏季", 0xc5f6fa, 0x61cbe8, 0xeffaff, 0x005e84),
            Autumn => ("秋季", 0xffe4c4, 0xf9af7f, 0xfff5ed, 0x9a3b17),
            Winter => ("冬季", 0xafcdf5, 0xe0efff, 0xf3f8fe, 0x365893),
            Guangzhou => ("广州", 0xf8c0b4, 0x8b87ce, 0xfff6f9, 0x873d66),
            Shanghai => ("上海", 0x66c6cb, 0xffefa7, 0xf0f9f7, 0x14615f),
            Hangzhou => ("杭州", 0x9657be, 0xffb5aa, 0x261e35, 0xefadff),
            Shenzhen => ("深圳", 0x155274, 0x43c7bf, 0x102831, 0x6ce0d1),
        }
    }

    pub(super) fn palette(self) -> (Color32, Color32, bool) {
        let (_, _, _, paper, accent) = self.spec();
        (
            rgb(paper),
            rgb(accent),
            matches!(self, Night | Navy | Graphite | Hangzhou | Shenzhen),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_skins_roundtrip_and_keep_text_legible() {
        fn luminance(color: Color32) -> f32 {
            let [r, g, b, _] = Rgba::from(color).to_array();
            0.2126 * r + 0.7152 * g + 0.0722 * b
        }
        for json in [r#"{}"#, r#"{"skin":"unknown"}"#] {
            assert_eq!(
                serde_json::from_str::<Preferences>(json).unwrap().skin,
                Night
            );
        }
        let ctx = Context::default();
        for skin in COLORS.into_iter().chain(SEASONS).chain(CITIES) {
            let json = serde_json::to_string(&skin).unwrap();
            assert_eq!(serde_json::from_str::<Skin>(&json).unwrap(), skin);
            apply_skin(&ctx, skin);
            let v = &ctx.style().visuals;
            for bg in [
                v.panel_fill,
                v.window_fill,
                v.faint_bg_color,
                v.selection.bg_fill,
            ] {
                for fg in [
                    v.text_color(),
                    v.widgets.noninteractive.fg_stroke.color,
                    v.hyperlink_color,
                ] {
                    let (a, b) = (luminance(bg), luminance(fg));
                    let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                    assert!(contrast >= 4.5, "{skin:?}: {fg:?} on {bg:?} = {contrast}");
                }
            }
        }
    }
}

impl App {
    pub(super) fn skin_button(&mut self, ui: &mut Ui) {
        let (r, res) = ui.allocate_exact_size(Vec2::splat(34.), Sense::click());
        let hot = self.skins_open || res.hovered();
        let p = ui.painter();
        if hot {
            p.rect_filled(r, 7., active(ui));
        }
        let c = r.center();
        let at = |x, y| c + vec2(x, y);
        let stroke = Stroke::new(1.5_f32, if hot { ink(ui) } else { dim(ui) });
        p.rect_stroke(
            Rect::from_min_max(at(-8., -8.), at(6., -1.)),
            2.,
            stroke,
            StrokeKind::Middle,
        );
        p.add(Shape::line(
            vec![
                at(6., -5.),
                at(9., -5.),
                at(9., 1.),
                at(-1., 3.),
                at(-1., 5.),
            ],
            stroke,
        ));
        p.line_segment([at(-1., 4.), at(-1., 9.)], Stroke::new(3_f32, accent(ui)));
        p.line_segment(
            [at(-5., -4.5), at(3., -4.5)],
            Stroke::new(1.6_f32, accent(ui)),
        );
        if res
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("皮肤")
            .clicked()
        {
            self.search.close();
            self.drag = None;
            self.matrix_drag = None;
            self.skins_open = true;
        }
    }

    pub(super) fn skin_window(&mut self, ctx: &Context) {
        if !self.skins_open {
            return;
        }
        let skin = self.data.preferences.skin;
        let mut picked = skin;
        let mut close = false;
        let modal = Modal::new("taskly-skins".into())
            .frame(
                Frame::window(&ctx.style())
                    .inner_margin(22)
                    .corner_radius(16),
            )
            .show(ctx, |ui| {
                ui.set_width(616.);
                let gallery_height = (ctx.screen_rect().height() - 138.).clamp(100., 490.);
                ui.set_height(gallery_height + 52.);
                ui.horizontal(|ui| {
                    ui.heading("皮肤");
                    ui.colored_label(dim(ui), format!("当前 · {}", skin.spec().0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        close = ui
                            .add(Button::new(RichText::new("×").size(19.)).frame(false))
                            .on_hover_text("关闭")
                            .clicked();
                        ui.label(RichText::new("点击即保存").small().color(dim(ui)));
                    });
                });
                ui.separator();
                ScrollArea::vertical()
                    .id_salt("skin-gallery")
                    .max_height(gallery_height)
                    .show(ui, |ui| {
                        section(ui, "颜色主题", &COLORS, 8, &mut picked);
                        section(ui, "季节系列", &SEASONS, 4, &mut picked);
                        section(ui, "城市系列", &CITIES, 4, &mut picked);
                    });
            });
        if picked != skin {
            self.data.preferences.skin = picked;
            apply_skin(ctx, picked);
        }
        self.skins_open = !close && !modal.should_close();
    }
}

fn section(ui: &mut Ui, title: &str, skins: &[Skin], columns: usize, picked: &mut Skin) {
    ui.add_space(4.);
    ui.label(RichText::new(title).strong().size(15.));
    let gap = 14.;
    let width = (ui.available_width() - 12. - gap * (columns - 1) as f32) / columns as f32;
    let height = if columns == 8 { width } else { 68. };
    for row in skins.chunks(columns) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.add_space(4.);
            for &skin in row {
                let (r, res) = ui.allocate_exact_size(vec2(width, height + 25.), Sense::click());
                let res = res.on_hover_cursor(CursorIcon::PointingHand);
                if res.clicked() {
                    *picked = skin;
                }
                let selected = *picked == skin;
                let rect = Rect::from_min_size(r.min, vec2(width, height));
                let p = ui.painter();
                preview(p, rect, skin);
                let stroke = if selected {
                    Stroke::new(2_f32, accent(ui))
                } else if res.hovered() || res.has_focus() {
                    Stroke::new(1_f32, dim(ui))
                } else {
                    Stroke::new(1_f32, line_color(ui))
                };
                p.rect_stroke(
                    if selected { rect.expand(2.) } else { rect },
                    10.,
                    stroke,
                    StrokeKind::Middle,
                );
                if selected {
                    let c = rect.right_bottom() - vec2(6., 6.);
                    p.circle_filled(c, 10., accent(ui));
                    p.circle_stroke(c, 10., Stroke::new(1.5_f32, ui.visuals().window_fill));
                    p.add(Shape::line(
                        vec![c + vec2(-4., 0.), c + vec2(-1., 3.), c + vec2(4., -3.)],
                        Stroke::new(1.8_f32, ui.visuals().panel_fill),
                    ));
                }
                p.text(
                    rect.center_bottom() + vec2(0., 15.),
                    Align2::CENTER_CENTER,
                    skin.spec().0,
                    FontId::proportional(13.),
                    if selected { accent(ui) } else { ink(ui) },
                );
            }
        });
    }
}

// 只利用清单下方已有的空白，不抢滚动空间，也不把插画叠在文字上。
pub(super) fn sidebar_scene(ui: &Ui, skin: Skin, bottom: f32) {
    let area = ui.max_rect().shrink(6.);
    let h = area.width() * 0.48;
    if !COLORS.contains(&skin) && area.bottom() - bottom > h + 10. {
        let mut p = ui.painter().clone();
        p.set_opacity(0.8);
        preview(
            &p,
            Rect::from_min_size(area.left_bottom() - vec2(0., h), vec2(area.width(), h)),
            skin,
        );
    }
}

fn preview(p: &Painter, r: Rect, skin: Skin) {
    let (_, top, bottom, _, _) = skin.spec();
    let (top, bottom) = (rgb(top), rgb(bottom));
    // 圆角渐变：沿四角逐点着色，只提交一张小网格。
    let mut mesh = Mesh::default();
    let radius = 9.;
    mesh.colored_vertex(r.center(), top.lerp_to_gamma(bottom, 0.5));
    let inner = r.shrink(radius);
    for (i, corner) in [
        inner.right_bottom(),
        inner.left_bottom(),
        inner.left_top(),
        inner.right_top(),
    ]
    .into_iter()
    .enumerate()
    {
        for j in 0..=6 {
            let a = (i as f32 + j as f32 / 6.) * std::f32::consts::FRAC_PI_2;
            let pos = corner + Vec2::angled(a) * radius;
            mesh.colored_vertex(
                pos,
                top.lerp_to_gamma(bottom, (pos.y - r.top()) / r.height()),
            );
        }
    }
    let n = mesh.vertices.len() as u32 - 1;
    for i in 1..=n {
        mesh.add_triangle(0, i, i % n + 1);
    }
    p.add(mesh);
    let at = |x, y| r.min + vec2(x * r.width(), y * r.height());
    let white = Color32::from_white_alpha(215);
    let line = |a, b, w: f32, color| {
        p.line_segment([a, b], Stroke::new(w, color));
    };
    if skin == Night {
        for x in [0.3, 0.5, 0.7] {
            p.circle_filled(at(x, 0.5), 3.1, rgb(0x577cfa));
        }
    } else if SEASONS.contains(&skin) {
        p.circle_filled(at(0.76, 0.27), 9., white);
        if skin == Summer {
            for i in 0..13 {
                let x = 0.08 + (i * 37 % 68) as f32 / 100.;
                let y = 0.17 + (i * 29 % 70) as f32 / 100.;
                line(
                    at(x, y),
                    at(x + 0.13, y),
                    2.,
                    Color32::from_white_alpha(130),
                );
            }
            p.add(Shape::convex_polygon(
                vec![at(0.34, 0.58), at(0.44, 0.58), at(0.44, 0.24)],
                white,
                Stroke::NONE,
            ));
            p.add(Shape::convex_polygon(
                vec![at(0.46, 0.58), at(0.54, 0.58), at(0.46, 0.34)],
                rgb(0xff795c),
                Stroke::NONE,
            ));
            line(at(0.33, 0.65), at(0.55, 0.65), 4., rgb(0x21698b));
        } else {
            let (tree, hill) = match skin {
                Spring => (rgb(0x32835b), rgb(0x82c878)),
                Autumn => (rgb(0xd66425), rgb(0xf29b58)),
                _ => (rgb(0x456697), white),
            };
            for (x, y, w) in [(0.32, 0.64, 0.26), (0.61, 0.48, 0.31)] {
                p.add(Shape::convex_polygon(
                    vec![at(x - w, 0.88), at(x, y), at(x + w, 0.88)],
                    hill,
                    Stroke::NONE,
                ));
            }
            for (x, y) in [(0.18, 0.46), (0.27, 0.32), (0.81, 0.44)] {
                line(at(x, 0.81), at(x, y), 2., tree);
                p.add(Shape::convex_polygon(
                    vec![at(x - 0.055, 0.69), at(x, y - 0.08), at(x + 0.055, 0.69)],
                    tree,
                    Stroke::NONE,
                ));
            }
            if skin == Winter {
                for i in 0..16 {
                    p.circle_filled(
                        at(
                            0.08 + (i * 31 % 83) as f32 / 100.,
                            0.1 + (i * 17 % 53) as f32 / 100.,
                        ),
                        1.2,
                        white,
                    );
                }
            }
        }
    } else if CITIES.contains(&skin) {
        p.circle_filled(at(0.28, 0.32), 11., white);
        let skyline = Color32::from_black_alpha(88);
        for i in 0..12 {
            let x = 0.06 + i as f32 * 0.074;
            let y = 0.79 - ((i * 13 + top.g() as usize) % 7) as f32 * 0.045;
            p.rect_filled(
                Rect::from_min_max(at(x, y), at(x + 0.068, 0.86)),
                1.,
                skyline,
            );
        }
        let tower = rgb(0x394968);
        line(at(0.65, 0.13), at(0.65, 0.85), 2., tower);
        match skin {
            Guangzhou => {
                for d in [-0.04, 0.04] {
                    line(at(0.65 + d, 0.28), at(0.65 - d, 0.85), 3., tower);
                }
            }
            Shanghai => {
                for (y, rad) in [(0.38, 4.), (0.64, 7.)] {
                    p.circle_filled(at(0.65, y), rad, tower);
                }
            }
            Hangzhou => {
                for i in 0..4 {
                    let w = 0.04 + i as f32 * 0.012;
                    let y = 0.31 + i as f32 * 0.12;
                    line(at(0.65 - w, y), at(0.65 + w, y), 3., tower);
                }
            }
            _ => {
                p.add(Shape::convex_polygon(
                    vec![at(0.59, 0.85), at(0.65, 0.19), at(0.71, 0.85)],
                    tower,
                    Stroke::NONE,
                ));
            }
        }
        line(at(0.06, 0.86), at(0.94, 0.86), 1.5, white);
    }
}
