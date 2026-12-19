#[path = "../../domain/mod.rs"]
mod domain;
use gpui::{prelude::*, *};
use gpui_component::{
    Disableable, Root, Theme, ThemeMode,
    button::{Button, ButtonVariants},
};

struct Picker {
    colors: Vec<(&'static str, &'static str, u32)>,
    selected: Vec<usize>,
}
impl Render for Picker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut grid = div().flex().flex_col().gap_2();
        for row in 0..4 {
            let mut line = div().flex().gap_2();
            for column in 0..6 {
                let pos = domain::swatch(row, column).expect("固定色板越界");
                let (_, label, rgb_value) = self.colors[pos];
                let order = domain::rank(&self.selected, pos);
                let text = match order {
                    Some(0) => format!("主 · {label}"),
                    Some(i) => format!("{} · {label}", i + 1),
                    None => label.into(),
                };
                line = line.child(
                    div()
                        .id(("color", pos))
                        .w(px(106.))
                        .p_1()
                        .rounded_lg()
                        .border_2()
                        .border_color(rgb(if order.is_some() { 0x40377d } else { 0xf7f7fb }))
                        .bg(white())
                        .cursor_pointer()
                        .hover(|el| el.border_color(rgb(0x9994cf)))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .w_full()
                                .h(px(46.))
                                .rounded_md()
                                .border_1()
                                .border_color(rgba(0x00000019))
                                .bg(rgb(rgb_value)),
                        )
                        .child(div().text_sm().child(text))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            domain::toggle(&mut this.selected, pos);
                            cx.notify();
                        })),
                );
            }
            grid = grid.child(line);
        }
        let summary = match self.selected.first() {
            Some(&i) => format!(
                "主色为{}，已选 {} 色",
                self.colors[i].1,
                self.selected.len()
            ),
            None => "请点选主色，再依次点选辅色".to_string(),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .p(px(22.))
            .gap_4()
            .bg(rgb(0xf7f7fb))
            .text_color(rgb(0x232238))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("选择应援色"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(0x67667a))
                            .child("再次点击可取消，序号随选择顺序更新"),
                    ),
            )
            .child(grid)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(summary)
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                Button::new("cancel")
                                    .label("取消")
                                    .on_click(|_, _, cx| cx.quit()),
                            )
                            .child(
                                Button::new("save")
                                    .primary()
                                    .label("保存选择")
                                    .disabled(self.selected.is_empty())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if !this.selected.is_empty() {
                                            println!(
                                                "{}",
                                                this.selected
                                                    .iter()
                                                    .map(|&i| this.colors[i].0)
                                                    .collect::<Vec<_>>()
                                                    .join(",")
                                            );
                                            cx.quit()
                                        }
                                    })),
                            ),
                    ),
            )
    }
}
fn main() {
    if std::env::args().skip(1).eq(["--check"]) {
        if include_str!("../../../references/palette.csv")
            .lines()
            .skip(1)
            .count()
            != 24
        {
            std::process::exit(1);
        }
        return;
    }
    if std::env::args().len() != 1 {
        eprintln!("仅可点选内置色卡");
        std::process::exit(2)
    }
    let colors = include_str!("../../../references/palette.csv")
        .lines()
        .skip(1)
        .map(|line| {
            let mut f = line.split(',');
            (
                f.next().unwrap(),
                f.next().unwrap(),
                u32::from_str_radix(&f.nth(1).unwrap()[1..], 16).unwrap(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(colors.len(), 24);
    gpui_platform::application()
        .with_assets(gpui_kit_assets::AllAssets)
        .run(move |cx| {
            gpui_component::init(cx);
            gpui_component::set_locale("zh-CN");
            Theme::change(ThemeMode::Light, None, cx);
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            let bounds = Bounds::centered(None, size(px(720.), px(500.)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    is_resizable: false,
                    titlebar: Some(TitlebarOptions {
                        title: Some("IdolCut · 应援色".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                move |window, cx| {
                    let view = cx.new(|_| Picker {
                        colors,
                        selected: vec![],
                    });
                    cx.new(|cx| Root::new(view, window, cx))
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true)
        });
}
