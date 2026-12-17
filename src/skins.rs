use super::*;
use Skin::*;

const COLORS: [Skin; 12] = [
    White, Blue, Turquoise, Celadon, Reed, Apricot, Peach, Lilac, Sandalwood, Navy, Graphite, Night,
];
const COLUMNS: usize = 6;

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
        }
    }

    pub(super) fn palette(self) -> (Color32, Color32, bool) {
        let (_, _, _, paper, accent) = self.spec();
        (
            rgb(paper),
            rgb(accent),
            matches!(self, Night | Navy | Graphite),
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
        // 已移除的季节 / 城市皮肤在旧数据里回退到暗夜。
        for legacy in [
            "spring", "summer", "autumn", "winter", "guangzhou", "shanghai", "hangzhou", "shenzhen",
        ] {
            let json = format!(r#"{{"skin":"{legacy}"}}"#);
            assert_eq!(
                serde_json::from_str::<Preferences>(&json).unwrap().skin,
                Night
            );
        }
        let ctx = Context::default();
        for skin in COLORS {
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
        // T 恤轮廓：短袖、衣身和凹入的圆领，领口保留主题强调色。
        p.add(Shape::closed_line(
            vec![
                at(-3., -8.),
                at(-6., -8.),
                at(-11., -3.),
                at(-7., 0.),
                at(-6., -2.),
                at(-6., 9.),
                at(6., 9.),
                at(6., -2.),
                at(7., 0.),
                at(11., -3.),
                at(6., -8.),
                at(3., -8.),
                at(2., -5.5),
                at(0., -5.),
                at(-2., -5.5),
            ],
            stroke,
        ));
        p.add(Shape::line(
            vec![
                at(-3., -8.),
                at(-2., -5.5),
                at(0., -5.),
                at(2., -5.5),
                at(3., -8.),
            ],
            Stroke::new(1.5_f32, accent(ui)),
        ));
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
                    .inner_margin(18)
                    .corner_radius(16),
            )
            .show(ctx, |ui| {
                ui.set_width(408.);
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
                section(ui, "颜色主题", &COLORS, COLUMNS, &mut picked);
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
    let gap = 12.;
    let width = (ui.available_width() - 12. - gap * (columns - 1) as f32) / columns as f32;
    for row in skins.chunks(columns) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.add_space(4.);
            for &skin in row {
                let (r, res) = ui.allocate_exact_size(vec2(width, width + 25.), Sense::click());
                let res = res.on_hover_cursor(CursorIcon::PointingHand);
                if res.clicked() {
                    *picked = skin;
                }
                let selected = *picked == skin;
                let rect = Rect::from_min_size(r.min, vec2(width, width));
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
    if skin == Night {
        let at = |x, y| r.min + vec2(x * r.width(), y * r.height());
        for x in [0.3, 0.5, 0.7] {
            p.circle_filled(at(x, 0.5), 3.1, rgb(0x577cfa));
        }
    }
}
