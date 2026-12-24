use super::marks::{self, Mark, Visible};
use crate::domain::{Motion, STILL, art};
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
use crate::domain::painting;
pub use crate::domain::painting::TextArea;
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
    let bytes = text.chars().fold(Vec::with_capacity(text.len()), |v, c| {
        crate::domain::codec::emit(v, c as u32)
    });
    String::from_utf8(bytes).expect("SVG UTF-8 编码异常")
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
    if let Some(bytes) = crate::domain::codec::ink(hex.as_bytes()) {
        return String::from_utf8(bytes.to_vec()).expect("ASCII 色值");
    }
    // Custom scenes may supply an unprefixed CSS value.
    let Some((r, g, b)) = crate::domain::codec::rgb(hex.trim_start_matches('#').as_bytes()) else {
        return hex.into();
    };
    let lifted = crate::domain::foreground(r, g, b);
    if lifted == (r, g, b) {
        return hex.into();
    }
    String::from_utf8(crate::domain::codec::hex(lifted).to_vec()).expect("ASCII 色值")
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

pub(super) fn pinned(c: &Canvas<'_>) -> bool {
    crate::domain::portrait_target(
        c.wide,
        c.video.is_some(),
        !c.meta["creative"]["portrait_template"].is_null(),
    )
}

pub fn portrait_signature(root: &Path, meta: &Value, name: &str) -> Result<String> {
    measure(&fonts(root)?, meta, name)
}

// Probe the actual registered scene, fonts and caption geometry. Never include
// the day's dialogue, artwork, dates or source frames in the stored signature.
fn measure(opt: &usvg::Options<'_>, source: &Value, name: &str) -> Result<String> {
    use serde_json::json;
    let meta = json!({"member_id":source["member_id"],"name":source["name"],"group":source["group"],
        "date":"2000-01-02","radio":false,"design":source["design"],"creative":{"name":name},
        "color":source["color"]});
    let clip = json!({"parts":[[0,10]],"cover_at":2,"title":"封面标题",
        "art":{"topic":"章节示例","chapters":[{"at":0,"label":"章节示例",
        "svg":"<circle cx='300' cy='150' r='20' fill='#777777'/>"}]}});
    let mut layers = vec![];
    for cover in [true, false] {
        let c = Canvas {
            meta: &meta,
            clip: &clip,
            cover,
            wide: false,
            video: Some([0, 0, 608, 1080]),
            accent: meta["color"]["main"]
                .as_str()
                .context("模板需要成员应援色")?,
            peaks: &[],
            total: 200,
            fps: 20.,
        };
        let scene = crate::scenes::design(&c, Some(name))
            .context("缺少已登记的竖屏场景，禁止替换为基础画面")?;
        let area = &scene.caption;
        let mut pix = background(&scene, opt)?;
        if let Some(motion) = scene.animate {
            draw(&mut pix, &motion(&c, 40, 0, 2.), opt)?;
        }
        let text = if cover {
            "封面标题"
        } else {
            "字幕推进\n固定位置"
        };
        let sample = Caption {
            active: (!cover).then_some((0, 6)),
            ..Caption::still(text, c.accent)
        };
        caption(&mut pix, area, sample, opt)?;
        layers.push(json!([
            area.center,
            area.width,
            area.height,
            area.size,
            area.color,
            crate::integrity::hash(pix.data())
        ]));
    }
    // Versioned opt-in keeps a previous member pin reproducible. Probe the
    // production clock, text painter and real scene across a chapter change.
    let samples = painting::calibration(
        name,
        &templates(source, "motion_templates"),
        &templates(source, "mark_templates"),
    );
    if !samples.frames.is_empty() {
        let mut probe = json!({"parts":[[0,4]],"lines":[[0,1.5,"第一句，正在说话"],[2,3.6,"第二句"]],
            "art":{"beats":[{"at":0.4,"level":3}],"chapters":[
                {"at":0,"label":"第一章","svg":"<circle cx='183' cy='120' r='48'/>"},
                {"at":2,"label":"第二章","svg":"<rect x='200' y='80' width='95' height='88'/>",
                 "layers":[{"at":2.45,"svg":"<circle cx='332' cy='99' r='36'/>"}]}]}});
        // Only templates registered for this calibration get the new probe.
        // Existing motion pins must remain reproducible without re-pinning.
        if samples.marked {
            probe["art"]["marks"] = json!([{"at":0.17,"end":1.3,"word":"第一句"},
                {"at":2.25,"end":3.1,"word":"二"}]);
        }
        let c = Canvas {
            meta: &meta,
            clip: &probe,
            cover: false,
            wide: false,
            video: Some([0, 0, 608, 1080]),
            accent: meta["color"]["main"].as_str().context("缺少主色")?,
            peaks: &[],
            total: 80,
            fps: 20.,
        };
        let mut painter = Painter::new(&c, opt, &vec![])?;
        for (f, at) in samples.frames {
            // portrait-v1 stores fixed geometry samples. Keep its phase
            // coordinates independent of subsequent production timing.
            let reference = crate::domain::motion::bounce((at - 400_000_000) / 1_000_000);
            let image = painter.paint(f, 0, at, Some(reference))?;
            layers.push(json!([f, crate::integrity::hash(image)]));
        }
    }
    Ok(crate::integrity::hash(&serde_json::to_vec(&(
        "portrait-v1",
        &meta["member_id"],
        name,
        illustrated(&meta, name),
        layers,
    ))?))
}

fn templates<'a>(meta: &'a Value, key: &str) -> Vec<Option<&'a str>> {
    meta["design"][key]
        .as_array()
        .into_iter()
        .flatten()
        .map(Value::as_str)
        .collect()
}
fn illustrated(meta: &Value, name: &str) -> bool {
    painting::registered(&templates(meta, "chapter_templates"), name)
}

// A valid non-portrait frame is not evidence of a verified portrait template.
pub(super) fn verify_portrait(
    c: &Canvas<'_>,
    opt: &usvg::Options<'_>,
) -> Result<Option<crate::domain::PortraitCheck>> {
    if !pinned(c) {
        return Ok(None);
    }
    let creative = &c.meta["creative"];
    let pin = &creative["portrait_template"];
    let name = pin["name"].as_str().context("竖屏模板名称缺失")?;
    let signature = measure(opt, c.meta, name)?;
    let check = crate::domain::fields::portrait(
        &crate::observe::fields(pin),&crate::observe::fields(creative),&crate::observe::fields(&c.clip["art"]),
        c.wide,c.video,name.as_bytes(),signature.as_bytes()
    ).context(
        "固定的竖屏模板与当前选择、人物区域或实际渲染不一致。请检查成员场景、字体和资源，不可自动换版"
    )?;
    crate::reply::put(serde_json::json!({"portrait_template":pin}));
    Ok(Some(check))
}

pub(crate) struct Features<'a> {
    pub format: art::Format,
    pub name: Option<&'a str>,
    pub chapters: art::Chapters,
    pub expressions: art::Expressions,
}

// The guide, preflight and painter must resolve overrides in the same order.
pub(super) fn features<'a>(
    meta: &'a Value,
    clip: &'a Value,
    radio: bool,
    wide: bool,
) -> Result<Features<'a>> {
    let requested = &clip["art"]["creative_name"];
    let format = art::format(radio, wide);
    let explicit = if requested.is_null() {
        None
    } else {
        Some(
            requested
                .as_str()
                .filter(|s| !s.is_empty())
                .context("请指定已登记的创意名称")?,
        )
    };
    let named = art::scene_name(format, explicit, meta["creative"]["name"].as_str());
    let capable = named.is_some_and(|name| illustrated(meta, name));
    let expressions = named
        .filter(|_| format == art::Format::Radio)
        .map(|name| crate::scene_expressions(&meta["design"], name))
        .unwrap_or_default();
    ensure!(
        art::registry(expressions),
        "角色部件登记须有唯一名称、通道和效果说明"
    );
    Ok(Features {
        format,
        name: named,
        chapters: art::chapters(radio, wide, capable),
        expressions,
    })
}

pub(super) fn panels(clip: &Value, mode: art::Chapters) -> Result<()> {
    let panels = !clip["art"]["chapters"].is_null();
    let needs_panels = matches!(mode, art::Chapters::Illustrated);
    ensure!(
        !needs_panels || panels,
        "本模板需要题图，请由 Codex 按内容补齐 art.chapters"
    );
    ensure!(
        !panels || !matches!(mode, art::Chapters::Off),
        "当前画面没有注册章节题图区，不能忽略已提供的题图"
    );
    if needs_panels && let Some(panels) = clip["art"]["chapters"].as_array() {
        ensure!(
            panels.iter().all(|p| p["svg"].is_string()),
            "竖屏直播每章必须有独立题图"
        );
    }
    Ok(())
}

pub(super) fn design(c: &Canvas<'_>) -> Result<Scene> {
    let requested = &c.clip["art"]["creative_name"];
    let spec = features(c.meta, c.clip, c.video.is_none(), c.wide)?;
    panels(c.clip, spec.chapters)?;
    let needs_panels = matches!(spec.chapters, art::Chapters::Illustrated);
    let named = spec.name;
    if let Some(name) = named {
        let resolved = crate::scenes::design(c, Some(name));
        ensure!(
            crate::domain::scene_allowed(
                true,
                resolved.is_some(),
                !requested.is_null() || pinned(c) || needs_panels,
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

struct Caption<'a> {
    text: &'a str,
    active: Option<(usize, usize)>,
    speaker: Option<&'a str>,
    accent: &'a str,
    effect: Motion,
    mark: Option<(Visible, &'a str)>,
}

impl<'a> Caption<'a> {
    fn still(text: &'a str, accent: &'a str) -> Self {
        Self {
            text,
            active: None,
            speaker: None,
            accent,
            effect: STILL,
            mark: None,
        }
    }
}

fn caption(
    target: &mut Pixmap,
    area: &TextArea,
    content: Caption<'_>,
    opt: &usvg::Options<'_>,
) -> Result<()> {
    let Caption {
        text,
        active,
        speaker,
        accent,
        effect,
        mark,
    } = content;
    if text.is_empty() {
        return Ok(());
    }
    let (cx, cy) = area.center;
    let accent = escape(accent);
    let color = escape(&area.color);
    let rows: Vec<_> = text.split('\n').collect();
    let first = rows.iter().position(|line| !line.trim().is_empty());
    let last = rows.iter().rposition(|line| !line.trim().is_empty());
    let mut size = area
        .size
        .min((area.height as f32 / (rows.len() as f32 * 1.26)) as u32);
    while size >= 28 {
        let mut body = String::new();
        let mut probe = String::new();
        let mut offset = 0;
        for (i, line) in rows.iter().enumerate() {
            let y =
                cy as f32 + size as f32 * (0.35 + (i as f32 - (rows.len() - 1) as f32 / 2.) * 1.26);
            let content = if let Some((lo, hi)) =
                active.and_then(|(a, b)| crate::domain::phrase_in_row(offset, line.len(), a, b))
            {
                let keyword = line.get(lo..hi).context("高亮短语跨越字符边界")?;
                format!(
                    r#"{}<tspan fill="{accent}">{}</tspan>{}"#,
                    escape(&line[..lo]),
                    escape(keyword),
                    escape(&line[hi..])
                )
            } else {
                escape(line)
            };
            let (name, open, close) =
                crate::domain::editing::dialogue_edges(speaker, first == Some(i), last == Some(i));
            let label = if name.is_empty() {
                name
            } else {
                format!(r#"<tspan fill="{accent}">{}</tspan>"#, escape(&name))
            };
            let opacity = effect.alpha as f32 / 1000.;
            let spaces = if active.is_none() && mark.is_none() && speaker.is_none() {
                r#" xml:space="preserve""#
            } else {
                ""
            };
            // Both edges affect centering. Measure the mark in exactly the
            // same text layout, without counting either edge as spoken text.
            let row = |inner: &str| {
                format!(
                    r#"<text{spaces} x="{cx}" y="{y}" font-size="{size}" fill="{color}" fill-opacity="{opacity}" stroke="none" font-weight="700" text-anchor="middle">{label}{open}{inner}{close}</text>"#
                )
            };
            body.push_str(&row(&content));
            if let Some((band, _)) = mark
                && let Some(measure) = band.probe_row(line, offset - i)?
            {
                probe.push_str(&row(&measure));
            }
            offset += line.len() + 1;
        }
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="1920" height="1080" font-family="{}">{body}</svg>"#,
            escape(&opt.font_family)
        );
        let tree = usvg::Tree::from_str(&svg, opt)?;
        let box_ = tree.root().abs_bounding_box();
        let ratio = (area.width as f32 / box_.width()).min(area.height as f32 / box_.height());
        if ratio >= 1. {
            check_ink(&tree)?;
            ensure!(
                box_.left() >= 0.
                    && box_.top() >= 0.
                    && box_.right() <= 1920.
                    && box_.bottom() <= 1080.,
                "字幕或标题越界"
            );
            let (x, y) = (cx as f32, cy as f32);
            let rx = (box_.right() - x).max(x - box_.left()).ceil() as u32;
            let ry = (box_.bottom() - y).max(y - box_.top()).ceil() as u32;
            let w = (area.width / 2).min(cx).min(1920u32.saturating_sub(cx));
            let h = (area.height / 2).min(cy).min(1080u32.saturating_sub(cy));
            let Some((scale, lift)) = crate::domain::placement(effect, rx, ry, w, h) else {
                size -= 1;
                continue;
            };
            let s = scale as f32 / 1000.;
            let transform =
                Transform::from_row(s, 0., 0., s, x * (1. - s), y * (1. - s) + lift as f32);
            if let Some((band, shade)) = mark {
                let bounds = resvg::tiny_skia::Rect::from_xywh(
                    x - w as f32,
                    y - h as f32,
                    (2 * w) as f32,
                    (2 * h) as f32,
                )
                .context("无效的字幕边界")?;
                band.paint(
                    target,
                    &probe,
                    opt,
                    transform,
                    bounds,
                    marks::BandStyle {
                        shade,
                        ink: &area.color,
                    },
                )?;
            }
            resvg::render(&tree, transform, &mut target.as_mut());
            return Ok(());
        }
        size = (size as f32 * ratio).floor() as u32;
    }
    bail!("字幕或标题超出排版区域，请分行或缩短：{text}")
}

// Inspect only the independent text layer. Decorative paths in the scene
// are allowed to use strokes, including those behind the caption area.
fn check_ink(tree: &usvg::Tree) -> Result<()> {
    let mut spans = vec![];
    for node in tree.root().children() {
        let usvg::Node::Text(t) = node else {
            bail!("字幕层只允许文字")
        };
        for chunk in t.chunks() {
            ensure!(
                chunk.spans().iter().all(|s| {
                    let d = s.decoration();
                    d.underline().is_none() && d.overline().is_none() && d.line_through().is_none()
                }),
                "字幕文字层禁止装饰线"
            );
            spans.extend(
                chunk
                    .spans()
                    .iter()
                    .map(|s| (s.fill().is_some(), s.stroke().is_some())),
            );
        }
    }
    ensure!(
        crate::domain::fill_only(&spans),
        "字幕及高亮必须有填色且禁止描边"
    );
    Ok(())
}

#[test]
fn caption_rejects_stroked_text_and_highlights() -> Result<()> {
    let opt = fonts(Path::new(crate::ROOT))?;
    for fragment in [
        r#"<text y="60" stroke="black">文字</text>"#,
        r#"<text y="60">普通<tspan stroke="black">高亮</tspan></text>"#,
        r#"<text y="60">普通<tspan text-decoration="underline">重点</tspan></text>"#,
    ] {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="1920" height="1080">{fragment}</svg>"#
        );
        let tree = usvg::Tree::from_str(&svg, &opt)?;
        assert!(check_ink(&tree).is_err());
    }
    Ok(())
}

#[test]
fn marker_pixels_are_independent_of_fill_speaker_reflow_and_cache() -> Result<()> {
    use serde_json::json;
    let opt = fonts(Path::new(crate::ROOT))?;
    let meta = json!({"member_id":"7","color":{"mark":"#00FF00"},
        "speakers":{"8":{"name":"嘉宾","color":"#FFFF00","mark":"#FFBBDD"}}});
    let plain = json!({"parts":[[0,4]],"guests":["8"],"lines":[[0,4,"我说，\n你听","听","8"]]});
    let mut marked = plain.clone();
    marked["art"] = json!({"marks":[{"at":0.5,"word":"我说","end":3.3}]});
    for video in [Some([0, 0, 608, 1080]), None] {
        let a = Canvas {
            meta: &meta,
            clip: &plain,
            accent: "#FF0000",
            cover: false,
            video,
            wide: false,
            peaks: &[0; 144],
            total: 80,
            fps: 20.,
        };
        let b = Canvas { clip: &marked, ..a };
        let mut p = Painter::new(&a, &opt, &vec![])?;
        let mut q = Painter::new(&b, &opt, &vec![])?;
        assert_eq!(p.cues[0].text, q.cues[0].text);
        assert_eq!(p.cues[0].steps, q.cues[0].steps);
        let (x, y) = p.scene.caption.center;
        // No beat and no scene animation. Changes within a single spoken
        // phrase must invalidate the cached raster on both entry and exit.
        let mut fills = vec![];
        for frame in [8, 16, 58, 68] {
            let t = frame as i64 * 50_000_000;
            let off = p.frame(frame, 0, t)?;
            let on = q.frame(frame, 0, t)?;
            let mut changed = 0;
            let mut yellow = [0, 0];
            for row in y - 119..y + 119 {
                for col in x - 400..x + 400 {
                    let i = (row * 1920 + col) as usize * 4;
                    let (before, after) = (&off[i..i + 3], &on[i..i + 3]);
                    assert_eq!(before == [255, 255, 0], after == [255, 255, 0]);
                    if after == [255, 255, 0] && col >= x {
                        yellow[usize::from(row > y)] += 1;
                    }
                    if before != after {
                        changed += 1;
                        assert!(col >= x - 2 && col < x + 180 && row < y, "{col} {row}");
                        assert!(after[0] >= before[0], "错用了主播色");
                    }
                }
            }
            if frame == 8 || frame == 68 {
                assert_eq!(changed, 0);
            } else {
                assert!(changed > 400);
            }
            fills.push(yellow);
        }
        assert_eq!(fills[0], fills[1]);
        assert_eq!(fills[2], fills[3]);
        assert!(fills[0][0] > 100 && fills[0][1] == 0 && fills[2][0] == 0 && fills[2][1] > 100);
    }
    Ok(())
}

#[test]
fn actual_live_and_radio_frames_fade_peak_and_recover() -> Result<()> {
    use serde_json::json;
    let opt = fonts(Path::new(crate::ROOT))?;
    let meta = json!({"member_id":"7"});
    let clip =
        json!({"parts":[[0,2]],"lines":[[0,2,"测试"]],"art":{"beats":[{"at":0.5,"level":3}]}});
    for video in [Some([0, 0, 608, 1080]), None] {
        let c = Canvas {
            meta: &meta,
            clip: &clip,
            accent: "#FFCC66",
            cover: false,
            wide: false,
            video,
            peaks: &[0; 144],
            total: 40,
            fps: 20.,
        };
        let mut painter = Painter::new(&c, &opt, &vec![])?;
        let (x, y) = painter.scene.caption.center;
        let mut widths = vec![];
        let mut brightest = vec![];
        for frame in 0..40 {
            let pixels = painter.frame(frame, 0, (frame as i64 * 50 + 25) * 1_000_000)?;
            let (mut lo, mut hi, mut red) = (1920, 0, 0);
            let (rows, trailing) = pixels.as_chunks::<{ 1920 * 4 }>();
            assert!(trailing.is_empty());
            assert_eq!(rows.len(), 1080);
            for row in rows.iter().skip(y as usize - 110).take(220) {
                let (rgba, _) = row.as_chunks::<4>();
                for (i, p) in rgba.iter().skip(x as usize - 240).take(480).enumerate() {
                    red = red.max(p[0]);
                    if p[0] > 170 {
                        lo = lo.min(i);
                        hi = hi.max(i);
                    }
                }
            }
            widths.push(hi.saturating_sub(lo));
            brightest.push(red);
        }
        assert!(
            brightest[0] < 120 && brightest[6] == 255 && brightest[39] < 120,
            "{brightest:?}"
        );
        assert!(
            widths[8] > 60 && widths[13] * 10 > widths[8] * 12,
            "{widths:?}"
        );
        assert!(widths[9..=13].windows(2).all(|w| w[0] <= w[1]));
        assert!(widths[13..=19].windows(2).all(|w| w[0] >= w[1]));
        assert_eq!(widths[8], widths[19]);
    }
    Ok(())
}

#[test]
fn live_and_radio_move_fill_without_moving_the_glyphs() -> Result<()> {
    use serde_json::json;
    let opt = fonts(Path::new(crate::ROOT))?;
    let meta = json!({"member_id":"7","speakers":{"8":{"name":"嘉宾","color":"#FFFF00"}}});
    for video in [Some([0, 0, 608, 1080]), None] {
        let mut clip = json!({"guests":["8"],"lines":[[0,4,"第一小句，\n第二小句","第一","8"]]});
        let sample = |clip: &Value| -> Result<_> {
            let canvas = Canvas {
                meta: &meta,
                clip,
                accent: "#FF0000",
                cover: false,
                wide: false,
                video,
                peaks: &[0; 144],
                total: 80,
                fps: 20.,
            };
            let mut painter = Painter::new(&canvas, &opt, &vec![])?;
            let (cx, cy) = painter.scene.caption.center;
            let mut hits = vec![];
            for (frame, at) in [(6, 300_000_000), (60, 3_000_000_000)] {
                let pixels = painter.frame(frame, 0, at)?;
                let mut rows = [0, 0];
                for (i, p) in pixels.as_chunks::<4>().0.iter().enumerate() {
                    let (x, y) = ((i % 1920) as u32, (i / 1920) as u32);
                    // Exclude the speaker label, decorative bars and waveform.
                    if x >= cx && x < cx + 240 && y.abs_diff(cy) < 115 && p[..3] == [255, 255, 0] {
                        rows[usize::from(y >= cy)] += 1;
                    }
                }
                hits.push(rows);
            }
            Ok(hits)
        };
        let hits = sample(&clip)?;
        assert!(
            hits[0][0] > 50 && hits[0][1] == 0 && hits[1][0] == 0 && hits[1][1] > 50,
            "{hits:?}"
        );
        clip["lines"][0][3] = Value::Null;
        assert_eq!(hits, sample(&clip)?);
    }
    Ok(())
}

pub(super) fn paint(c: &Canvas<'_>, opt: &usvg::Options<'_>, title: &str) -> Result<Pixmap> {
    let scene = design(c)?;
    let mut pix = background(&scene, opt)?;
    let headline = if c.clip.get("watch").is_some() {
        crate::plan::headline(c.clip)?
    } else {
        c.clip["art"]["headline"].as_str().unwrap_or(title)
    };
    caption(
        &mut pix,
        &scene.caption,
        Caption::still(headline, c.accent),
        opt,
    )?;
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
        let [_, r, g, b] = u32::from_str_radix(accent.trim_start_matches('#'), 16)?.to_be_bytes();
        for (i, peak) in c.peaks.iter().enumerate() {
            let color = if painting::elapsed(i, c.total, frame, count) {
                [r, g, b]
            } else {
                self.remaining
            };
            let left = x + i * w / count;
            let len = (w / count * 2 / 3).max(1);
            let height = (h * (*peak as usize) / 100).clamp(3.min(h), h);
            let top = y + (h - height) / 2;
            for row in top..top + height {
                if !painting::wave_row(pix.data_mut(), row, left, len, color) {
                    bail!("电台波形超出画布");
                }
            }
        }
        Ok(())
    }
}

use crate::domain::FrameKey;

pub(super) struct Painter<'a> {
    canvas: &'a Canvas<'a>,
    opt: &'a usvg::Options<'a>,
    scene: Scene,
    base: Pixmap,
    picture: Pixmap,
    last: Option<FrameKey>,
    beats: Vec<Option<(i64, u8)>>,
    marks: Vec<Vec<Mark>>,
    parts: Vec<(i64, i64)>,
    cues: Vec<super::progression::Line>,
    intervals: Vec<(i64, i64)>,
}

impl<'a> Painter<'a> {
    pub fn new(
        c: &'a Canvas<'a>,
        opt: &'a usvg::Options<'a>,
        speech: &super::progression::Speech,
    ) -> Result<Self> {
        let scene = design(c)?;
        let base = background(&scene, opt)?;
        let width = (scene.caption.width / scene.caption.size.max(1)).max(6) as usize;
        let mut cues = Vec::new();
        let beats = super::dynamics::beats(c.clip)?;
        let terms = super::progression::recurring(&c.clip["lines"]);
        for (i, l) in c.clip["lines"].as_array().into_iter().flatten().enumerate() {
            cues.push(super::progression::Line::new(
                l[2].as_str().unwrap_or_default(),
                crate::plan::nanos(&l[0])?,
                crate::plan::nanos(&l[1])?,
                speech,
                width,
                &terms,
                beats[i].map(|b| b.0),
            ));
        }
        Ok(Self {
            canvas: c,
            cues,
            beats,
            marks: marks::parse(c.clip)?,
            parts: super::dynamics::dialogue_windows(c.clip)?,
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
    pub fn frame(&mut self, frame: usize, part: usize, at: i64) -> Result<&[u8]> {
        self.paint(frame, part, at, None)
    }
    fn paint(
        &mut self,
        frame: usize,
        part: usize,
        at: i64,
        reference: Option<u32>,
    ) -> Result<&[u8]> {
        let c = self.canvas;
        let lines = c.clip["lines"].as_array().map_or(&[][..], Vec::as_slice);
        let lookup = self.intervals.partition_point(|(_, end)| *end <= at);
        let index = self
            .intervals
            .get(lookup)
            .filter(|(a, b)| crate::domain::subtitle(*a, *b, at))
            .map(|_| lookup);
        let (speaker, accent, shade) = if let Some(i) = index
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
                voice["mark"].as_str(),
            )
        } else {
            (None, c.accent, c.meta["color"]["mark"].as_str())
        };
        let accent = foreground(accent);
        let accent = accent.as_str();
        let steps = index.map_or(&[][..], |i| self.cues[i].steps.as_slice());
        let mut effect = index.map_or(STILL, |i| {
            crate::domain::motion_at(
                &self.intervals,
                i,
                at,
                self.parts
                    .get(part)
                    .copied()
                    .filter(|&(a, b)| a <= at && at < b),
                self.beats[i],
            )
        });
        if let Some(phase) = reference {
            effect.phase = phase;
        }
        let band = index.and_then(|i| marks::visible(&self.marks[i], at, effect.alpha));
        let motion = self
            .scene
            .animate
            .map(|f| f(c, frame, part, at as f64 / 1e9))
            .unwrap_or_default();
        let key = painting::instruction(index, steps, at, effect, band, motion.into_bytes());
        if painting::prepare(&mut self.last, &key) {
            self.picture.data_mut().copy_from_slice(self.base.data());
            if !key.motion.is_empty() {
                draw(
                    &mut self.picture,
                    std::str::from_utf8(&key.motion)?,
                    self.opt,
                )?;
            }
            if let Some(i) = key.index {
                let cue = &self.cues[i];
                caption(
                    &mut self.picture,
                    &self.scene.caption,
                    Caption {
                        text: &cue.text,
                        active: key.active,
                        speaker,
                        accent,
                        effect: key.effect,
                        mark: match key.band {
                            Some(v) => Some((v, shade.context("缺少发言人重点词底色")?)),
                            None => None,
                        },
                    },
                    self.opt,
                )?;
            }
            self.last = Some(key);
        }
        if let Some(w) = &self.scene.wave {
            w.draw(&mut self.picture, c, frame + 1, accent)?;
        }
        Ok(self.picture.data())
    }
}
