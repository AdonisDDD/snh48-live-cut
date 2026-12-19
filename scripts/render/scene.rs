use anyhow::{Context, Result, bail, ensure};
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg,
};
use serde_json::Value;
use std::{env, path::Path};

// Project-specific code in Designs/scenes.rs can compose its own scene and animation.
#[allow(dead_code)]
pub struct Canvas<'a> {
    pub meta: &'a Value,
    pub clip: &'a Value,
    pub accent: &'a str,
    pub cover: bool,
    pub wide: bool,
    pub video: Option<[u32; 4]>,
    pub peaks: &'a [u8],
    pub total: usize,
    pub fps: f64,
}
pub struct TextArea {
    pub center: (u32, u32),
    pub width: u32,
    pub height: u32,
    pub size: u32,
    pub color: String,
}
pub struct Wave {
    pub rect: [usize; 4],
    pub remaining: [u8; 3],
}
type Animation = fn(&Canvas<'_>, usize, usize, f64) -> String;
pub struct Scene {
    pub background: String,
    pub caption: TextArea,
    pub wave: Option<Wave>,
    // Additional SVG elements in project coordinates, evaluated at the source time.
    pub animate: Option<Animation>,
}

pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub(super) fn fonts(root: &Path) -> Result<usvg::Options<'static>> {
    let mut opt = usvg::Options {
        resources_dir: Some(root.join("Designs")),
        ..Default::default()
    };
    let db = opt.fontdb_mut();
    let family = if let Some(path) = env::var_os("IDOLCUT_FONT") {
        db.load_font_file(path).context("无法读取 IDOLCUT_FONT")?;
        db.faces()
            .next()
            .and_then(|f| f.families.first())
            .map(|f| f.0.clone())
    } else {
        db.load_system_fonts();
        [
            "PingFang SC",
            "Hiragino Sans GB",
            "Heiti SC",
            "Noto Sans CJK SC",
            "Source Han Sans SC",
            "Noto Sans SC",
            "Microsoft YaHei",
            "WenQuanYi Zen Hei",
            "Songti SC",
        ]
        .into_iter()
        .find(|name| db.faces().any(|f| f.families.iter().any(|n| n.0 == *name)))
        .map(str::to_owned)
    }
    .context("缺少中文字体，请用 IDOLCUT_FONT 指定本机中文字体文件")?;
    db.set_sans_serif_family(&family);
    opt.font_family = family;
    Ok(opt)
}

fn draw(target: &mut Pixmap, fragment: &str, opt: &usvg::Options<'_>) -> Result<()> {
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="1920" height="1080" font-family="{}">{fragment}</svg>"#,
        escape(&opt.font_family)
    );
    let tree = usvg::Tree::from_str(&svg, opt).context("画面 SVG 无法解析")?;
    resvg::render(&tree, Transform::identity(), &mut target.as_mut());
    Ok(())
}

fn foreground(hex: &str) -> String {
    let Ok(rgb) = u32::from_str_radix(hex.trim_start_matches('#'), 16) else {
        return hex.into();
    };
    let [_, r, g, b] = rgb.to_be_bytes();
    if !crate::domain::dark(r, g, b) {
        return hex.into();
    }
    let [r, g, b] = [r, g, b].map(|c| crate::domain::tint(c, 255, 60));
    format!("#{r:02x}{g:02x}{b:02x}")
}

#[test]
fn foreground_keeps_light_colors_and_lifts_dark_ones() {
    assert_eq!(foreground("#FFFF00"), "#FFFF00");
    assert_eq!(foreground("#0000FF"), "#9999ff");
    let mut count = 0;
    for line in include_str!("../../references/palette.csv").lines().skip(1) {
        let color = foreground(line.split(',').nth(3).unwrap());
        let [_, r, g, b] = u32::from_str_radix(&color[1..], 16).unwrap().to_be_bytes();
        assert!(!crate::domain::dark(r, g, b));
        count += 1;
    }
    assert_eq!(count, 24);
}

impl Scene {
    pub fn basic(c: &Canvas<'_>) -> Self {
        let radio = c.video.is_none();
        let wide = c.wide;
        let accent = c.accent;
        let person = escape(c.meta["name"].as_str().unwrap_or_default());
        let group = escape(c.meta["group"].as_str().unwrap_or_default());
        let date = c.meta["date"].as_str().unwrap_or_default();
        let date = escape(date.get(..10).unwrap_or(date)).replace('-', ".");
        let kind = if radio { "电台" } else { "直播" };
        let (x, y, w, h, size) = if wide {
            (1250, 990, 1230, 150, 54)
        } else if radio {
            (960, 503, 1540, 385, 86)
        } else {
            (1264, 520, 1080, 424, 76)
        };
        let (left, top, footer, label) = if wide {
            (82, 970, 1031, 36)
        } else if radio {
            (200, 246, 932, 49)
        } else {
            (720, 246, 932, 49)
        };
        let bar = if wide {
            "M50 935v110"
        } else if radio {
            "M200 160h106"
        } else {
            "M720 160h106"
        };
        let background = format!(
            r##"
        <defs><radialGradient id="bg" cx="95%" cy="95%" r="80%"><stop stop-color="{accent}" stop-opacity=".24"/><stop offset="1" stop-color="{accent}" stop-opacity="0"/></radialGradient></defs>
        <path fill="#111824" d="M0 0h1920v1080H0z"/><path fill="url(#bg)" d="M0 0h1920v1080H0z"/>
        <path d="{bar}" stroke="{accent}" stroke-width="9"/>
        <text x="{left}" y="{top}" font-size="{label}" fill="white" font-weight="700">{group}　{person}</text>
        <text x="{left}" y="{footer}" font-size="32" fill="#d0d6e2">{date}　 /　{kind}</text>"##
        );
        let color = if c.cover && !wide {
            foreground(accent)
        } else {
            "#fffaf0".into()
        };
        Self {
            background,
            caption: TextArea {
                center: (x, y),
                width: w,
                height: h,
                size,
                color,
            },
            wave: radio.then_some(Wave {
                rect: [200, 730, 1520, 114],
                remaining: [123, 123, 156],
            }),
            animate: None,
        }
    }
}

pub(super) fn design(c: &Canvas<'_>) -> Result<Scene> {
    let requested = &c.clip["art"]["creative_name"];
    let named = if requested.is_null() {
        c.meta["creative"]["name"].as_str()
    } else {
        Some(
            requested
                .as_str()
                .filter(|s| !s.is_empty())
                .context("请指定已登记的创意名称")?,
        )
    };
    if let Some(name) = named {
        let resolved = crate::scenes::design(c, Some(name));
        ensure!(
            crate::domain::scene_allowed(
                true,
                resolved.is_some(),
                !requested.is_null(),
                c.meta["automatic"] == true
            ),
            "指定或默认创意尚未在该成员和类型下注册，不能自动使用基础画面"
        );
        if let Some(scene) = resolved {
            if c.cover {
                let design = serde_json::json!({"requested_design":name,"resolved_design":name,"fallback_used":false});
                println!("{design}");
                crate::reply::append("designs", design);
            }
            return Ok(scene);
        }
        if c.cover {
            eprintln!("当前创意仅有文字参考，使用成员或基础画面，请核对实际设计");
        }
    }
    let fallback = crate::scenes::design(c, None);
    if c.cover {
        let design = serde_json::json!({"requested_design":named,"resolved_design":if fallback.is_some(){"member"}else{"basic"},"fallback_used":named.is_some()});
        println!("{design}");
        crate::reply::append("designs", design);
    }
    Ok(fallback.unwrap_or_else(|| Scene::basic(c)))
}

fn background(scene: &Scene, opt: &usvg::Options<'_>) -> Result<Pixmap> {
    let mut pix = Pixmap::new(1920, 1080).context("无法创建画布")?;
    pix.fill(resvg::tiny_skia::Color::from_rgba8(17, 24, 36, 255));
    draw(&mut pix, &scene.background, opt)?;
    Ok(pix)
}

fn caption(
    target: &mut Pixmap,
    area: &TextArea,
    text: &str,
    keyword: &str,
    speaker: Option<&str>,
    accent: &str,
    opt: &usvg::Options<'_>,
) -> Result<()> {
    if text.is_empty() {
        return Ok(());
    }
    let (cx, cy) = area.center;
    let rows: Vec<_> = text.split('\n').collect();
    let mut size = area
        .size
        .min((area.height as f32 / (rows.len() as f32 * 1.26)) as u32);
    while size >= 28 {
        let mut body = String::new();
        for (i, line) in rows.iter().enumerate() {
            let y =
                cy as f32 + size as f32 * (0.35 + (i as f32 - (rows.len() - 1) as f32 / 2.) * 1.26);
            let content = if let Some((a, b)) = (!keyword.is_empty())
                .then(|| line.split_once(keyword))
                .flatten()
            {
                format!(
                    r#"{}<tspan fill="{accent}">{}</tspan>{}"#,
                    escape(a),
                    escape(keyword),
                    escape(b)
                )
            } else {
                escape(line)
            };
            let label = speaker
                .filter(|_| i == 0)
                .map(|name| format!(r#"<tspan fill="{accent}">{}　</tspan>"#, escape(name)))
                .unwrap_or_default();
            body.push_str(&format!(r#"<text x="{cx}" y="{y}" font-size="{size}" fill="{}" font-weight="700" text-anchor="middle">{label}{content}</text>"#,area.color));
        }
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="1920" height="1080" font-family="{}">{body}</svg>"#,
            escape(&opt.font_family)
        );
        let tree = usvg::Tree::from_str(&svg, opt)?;
        let box_ = tree.root().abs_bounding_box();
        let ratio = (area.width as f32 / box_.width()).min(area.height as f32 / box_.height());
        if ratio >= 1. {
            ensure!(
                box_.left() >= 0.
                    && box_.top() >= 0.
                    && box_.right() <= 1920.
                    && box_.bottom() <= 1080.,
                "字幕或标题越界"
            );
            resvg::render(&tree, Transform::identity(), &mut target.as_mut());
            return Ok(());
        }
        size = (size as f32 * ratio).floor() as u32;
    }
    bail!("字幕或标题超出排版区域，请分行或缩短：{text}")
}

pub(super) fn paint(c: &Canvas<'_>, opt: &usvg::Options<'_>, title: &str) -> Result<Pixmap> {
    let scene = design(c)?;
    let mut pix = background(&scene, opt)?;
    let headline = c.clip["art"]["headline"].as_str().unwrap_or(title);
    caption(&mut pix, &scene.caption, headline, "", None, c.accent, opt)?;
    if let Some(w) = &scene.wave {
        w.draw(&mut pix, c, c.total, &foreground(c.accent))?;
    }
    Ok(pix)
}

impl Wave {
    fn draw(&self, pix: &mut Pixmap, c: &Canvas<'_>, frame: usize, accent: &str) -> Result<()> {
        let [x, y, w, h] = self.rect;
        let count = c.peaks.len();
        ensure!(
            count > 0 && w >= count && crate::domain::rectangle(x, y, w, h),
            "电台波形区域无效"
        );
        let rgb = u32::from_str_radix(accent.trim_start_matches('#'), 16)?.to_be_bytes();
        for (i, peak) in c.peaks.iter().enumerate() {
            let color = if i as u128 * (c.total as u128) < frame as u128 * (count as u128) {
                &rgb[1..]
            } else {
                &self.remaining[..]
            };
            let left = x + i * w / count;
            let len = (w / count * 2 / 3).max(1);
            let height = (h * (*peak as usize) / 100).clamp(3.min(h), h);
            let top = y + (h - height) / 2;
            for row in top..top + height {
                let p = (row * 1920 + left) * 4;
                for pixel in pix.data_mut()[p..p + 4 * len].as_chunks_mut::<4>().0 {
                    pixel[..3].copy_from_slice(color);
                }
            }
        }
        Ok(())
    }
}

pub(super) struct Painter<'a> {
    opt: &'a usvg::Options<'a>,
    scene: Scene,
    base: Pixmap,
    picture: Pixmap,
    last: Option<(Option<usize>, String)>,
    intervals: Vec<(i64, i64)>,
}

impl<'a> Painter<'a> {
    pub fn new(c: &Canvas<'_>, opt: &'a usvg::Options<'a>) -> Result<Self> {
        let scene = design(c)?;
        let base = background(&scene, opt)?;
        Ok(Self {
            opt,
            scene,
            picture: base.clone(),
            base,
            last: None,
            intervals: c.clip["lines"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|l| Ok((crate::plan::nanos(&l[0])?, crate::plan::nanos(&l[1])?)))
                .collect::<Result<_>>()?,
        })
    }
    pub fn frame(&mut self, c: &Canvas<'_>, frame: usize, part: usize, at: i64) -> Result<&[u8]> {
        let lines = c.clip["lines"].as_array().map_or(&[][..], Vec::as_slice);
        let lookup = self.intervals.partition_point(|(_, end)| *end <= at);
        let index = self
            .intervals
            .get(lookup)
            .filter(|(a, b)| crate::domain::subtitle(*a, *b, at))
            .map(|_| lookup);
        let (speaker, accent) = if let Some(i) = index
            && c.clip["guests"].as_array().is_some_and(|g| !g.is_empty())
        {
            let id = lines[i]
                .get(4)
                .unwrap_or(&c.meta["member_id"])
                .as_str()
                .context("缺少发言人 ID")?;
            let voice = &c.meta["speakers"][id];
            (
                Some(voice["name"].as_str().context("发言人未核实")?),
                voice["color"].as_str().context("发言人应援色未补齐")?,
            )
        } else {
            (None, c.accent)
        };
        let accent = foreground(accent);
        let accent = accent.as_str();
        let at = at as f64 / 1e9;
        let motion = self
            .scene
            .animate
            .map(|f| f(c, frame, part, at))
            .unwrap_or_default();
        if !self
            .last
            .as_ref()
            .is_some_and(|(i, m)| *i == index && m == &motion)
        {
            self.picture.data_mut().copy_from_slice(self.base.data());
            if !motion.is_empty() {
                draw(&mut self.picture, &motion, self.opt)?;
            }
            if let Some(i) = index {
                let line = &lines[i];
                caption(
                    &mut self.picture,
                    &self.scene.caption,
                    line[2].as_str().unwrap_or_default(),
                    line.get(3).and_then(Value::as_str).unwrap_or(""),
                    speaker,
                    accent,
                    self.opt,
                )?;
            }
            self.last = Some((index, motion));
        }
        if let Some(w) = &self.scene.wave {
            w.draw(&mut self.picture, c, frame + 1, accent)?;
        }
        Ok(self.picture.data())
    }
}
