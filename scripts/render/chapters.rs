//! Per-story vector drawings are part of the clip signature, never the member template.
use super::{Canvas, Context, Result, Value, ensure};
use crate::domain::{art, story as script, vector};
use crate::plan::{denied_title, project};
use resvg::usvg;

impl super::scene::Features<'_> {
    pub(crate) fn guide(&self) -> Value {
        use art::Format::*;
        let radio = self.format == Radio;
        let chapters = match self.chapters {
            art::Chapters::Off => "unsupported",
            art::Chapters::Optional => "array_or_null",
            art::Chapters::Illustrated => "illustrated_array",
        };
        let (format, focus) = match self.format {
            Radio => (
                "radio",
                "只听原声，记录语气、停顿和环境声。角色动作属后期创作，只用于正片，不能归给主播。复审声画配合、波形与封面原图。",
            ),
            Portrait => (
                "portrait",
                "竖屏直播保留可见人物、动作和互动，核对人物区、遮挡、字幕、封面及模板题图区。看不清的表情不推断。",
            ),
            Landscape => (
                "landscape",
                "横屏直播保留原构图、多人互动与关键画面文字，检查封面、字幕带和视频区。画外只记声音，不套竖屏模板。",
            ),
        };
        let components = self
            .expressions
            .iter()
            .map(|c| {
                serde_json::json!({
                    "name":c.name,"channel":c.channel,"effect":c.effect,"opaque":c.opaque,
                    "strength_percent":[if c.opaque {100} else {1},100]
                })
            })
            .collect::<Vec<_>>();
        let mut reactions =
            serde_json::json!({"required":!components.is_empty(),"components":components});
        if !self.expressions.is_empty() {
            reactions["event"] = Value::from(
                "[原片起秒,原片止秒,name,整数强度百分比]，按起点排序。同 channel 区间互斥，不同 channel 可自由重叠。保持原样填 []。",
            );
        }
        serde_json::json!({
            "format":format,"focus":focus,
            "cover_at":if radio {"forbidden"} else {"required"},
            "video_rect":if radio {"forbidden"} else {"optional"},
            "storyboard":{"intent":"这条想让观众听懂或感受到什么",
                "parts":"与 parts 逐段对应的分镜数组，每段一组，首镜从段首起",
                "shot":{"at":"原片秒","source":if radio {"实际听到的原声"} else {"原片可见和可听的事实"},
                    "purpose":"叙事作用","treatment":"后期处理与取舍"}},
            "creative_name":self.name, "chapters":chapters,
            "reactions":reactions,
            "beats":"array", "marks":"array"
        })
    }

    // Never insert empty decisions into the draft. Require the author to supply
    // each applicable choice, then check its payload on the original clock.
    pub(crate) fn check(&self, clip: &Value, rate: crate::domain::Rate) -> Result<()> {
        super::shot_frames(clip, rate)?;
        use art::Missing::*;
        let doc = project(clip, |s| s);
        ensure!(
            art::video_fields(self.format, &doc),
            "电台省略 cover_at 和 art.video_rect。直播请核对两个字段的位置"
        );
        let keys = self.expressions;
        let cuts = super::dynamics::parts(clip)?;
        if let Some(field) = art::check(&doc, self.chapters, &cuts, keys) {
            let message = match field {
                Drawing(i) => anyhow::bail!("art.chapters 第 {} 章缺少独立题图", i + 1),
                Event(i, issue) => {
                    let reason = match issue {
                        art::Issue::Format => {
                            "须为 [原片开始秒,原片结束秒,部件名,整数强度百分比]，时间须为非负数且精度不细于纳秒"
                        }
                        art::Issue::Strength => {
                            "强度须符合该部件的 strength_percent 范围，遮盖层须满强度"
                        }
                        art::Issue::Duration => "结束时间须晚于起点",
                        art::Issue::Conflict => "起点乱序或同一 channel 的两个部件重叠",
                        art::Issue::Unknown => "角色表情名未在当前电台场景登记",
                        art::Issue::Outside => "角色表情不在保留区间或跨越跳切",
                    };
                    anyhow::bail!(
                        "art.reactions 第 {} 项{reason}。可用的电台角色表情为 {}",
                        i + 1,
                        keys.iter().map(|c| c.name).collect::<Vec<_>>().join("、")
                    )
                }
                Alias => {
                    "chapters、reactions、beats 和 marks 只能写在 art 内，请移除对应的顶层字段"
                }
                Chapter => match self.chapters {
                    art::Chapters::Off => "当前画面不支持 art.chapters，请移除章节",
                    art::Chapters::Illustrated => "art.chapters 需要非空章节数组，每章均须提供题图",
                    art::Chapters::Optional => "请填写非空 art.chapters 数组，无章节时明确写 null",
                },
                Reaction if keys.is_empty() => {
                    "当前场景不支持电台角色动效，请省略 art.reactions。真人表情只在原视频中观察"
                }
                Reaction => {
                    "请填写电台正片的后期角色表情数组 art.reactions，保留角色默认神态时写 []"
                }
                Beat => "请按原声填写 art.beats 数组，无重音时写 []",
                Mark => "请按字幕填写 art.marks 数组，无重点词时写 []",
            };
            anyhow::bail!("{message}");
        }
        Ok(())
    }
}

// Keep artwork self-contained. No text, style sheets, links, files or ids that
// could reach out of the drawing and change the surrounding page.
fn drawing(fragment: &str) -> Result<()> {
    ensure!(fragment.len() <= 65536, "单张题图过大");
    let svg = vector::document(fragment);
    let doc = usvg::roxmltree::Document::parse(&svg).context("题图 SVG 无法解析")?;
    let root = doc.root_element();
    for node in root.descendants().skip(1) {
        if node.is_text() && node.text().is_some_and(|s| s.trim().is_empty()) {
            continue;
        }
        ensure!(
            vector::allowed(
                node.is_element(),
                node.tag_name().namespace(),
                node.tag_name().name()
            ),
            "题图仅支持自包含矢量图形"
        );
        for a in node.attributes() {
            ensure!(
                vector::attribute(a.namespace(), a.name(), a.value()),
                "题图属性不允许引用外部内容"
            );
        }
    }
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default())?;
    let b = tree.root().abs_stroke_bounding_box();
    ensure!(
        vector::bounds(
            b.left().to_bits(),
            b.top().to_bits(),
            b.right().to_bits(),
            b.bottom().to_bits()
        ),
        "题图须在 600 × 300 画区内"
    );
    let guide = script::art_guide();
    let mut pix =
        resvg::tiny_skia::Pixmap::new(guide.width, guide.height).context("无法创建题图画布")?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::identity(),
        &mut pix.as_mut(),
    );
    ensure!(vector::visible(pix.data()), "题图为空");
    Ok(())
}

pub fn validate(clip: &Value) -> Result<()> {
    super::dynamics::beats(clip)?;
    super::marks::parse(clip)?;
    let panels = &clip["art"]["chapters"];
    if panels.is_null() {
        return Ok(());
    }
    let panels =
        script::read(&project(panels, |s| s)).context("章节或图层缺少必填字段、时间或类型无效")?;
    let parts = super::dynamics::parts(clip)?;
    ensure!(
        script::timeline(&panels, &parts),
        "章节和图层须在保留片段内按序开始，首章从最早剪点开始，图层终点晚于起点且不跨章"
    );
    for (i, panel) in panels.iter().enumerate() {
        let label = panel.label;
        if !script::permitted(panel, &crate::titles::screen(label)) {
            return denied_title(&format!("art.chapters[{i}].label"));
        }
        ensure!(
            script::heading(label),
            "章节名须在 1 至 14 字之间，不能换行"
        );
        // Radio chapters may only have a caption. The actual portrait scene
        // checks for a base drawing on every chapter, including previews.
        if let Some(svg) = panel.svg {
            drawing(svg).with_context(|| format!("第 {} 张题图无效", i + 1))?;
        }
        for layer in &panel.layers {
            drawing(layer.svg)?;
        }
    }
    Ok(())
}

// Artwork and text have separate opacity envelopes. No reference to camera
// opacity is passed to either one. Artwork lives in a clipped local viewport.
#[allow(dead_code)]
pub struct Story<'a> {
    pub label: &'a str,
    pub opacity: f64,
    pub image: String,
}

// The public animation hook takes seconds and returns an opacity in [0,1].
// Keep the two binary64 operations at this boundary. All selection, layering
// and SVG opacity spelling use integer nanoseconds and permille.
fn source_ns(seconds: f64) -> i64 {
    (seconds * 1_000_000_000.0).round() as i64
}
fn fraction(weight: u32) -> f64 {
    weight as f64 / 1000.0
}
fn panels(clip: &Value) -> Option<Vec<script::Panel<'_>>> {
    script::read(&project(&clip["art"]["chapters"], |s| s))
}

// Authored at original timestamps. A hold before the next reveal never
// displays its illustration early, even when the next shot is a jump cut.
#[allow(dead_code)]
pub fn story<'a>(c: &'a Canvas<'_>, frame: usize, seconds: f64) -> Option<Story<'a>> {
    let panels = panels(c.clip)?;
    let angle = if c.cover {
        0.
    } else {
        (frame as f64 / c.fps * 1.85).sin() * 1.4
    };
    let dy = if c.cover {
        0.
    } else {
        (frame as f64 / c.fps * 2.75).sin() * 5.
    };
    let f = script::frame(
        &panels,
        source_ns(seconds),
        c.cover,
        &angle.to_string(),
        &format!("{dy:.2}"),
    )?;
    Some(Story {
        label: f.label,
        opacity: fraction(f.opacity),
        image: f.image,
    })
}

// An opaque replacement (e.g. closed eyelids) must hide the original features
// throughout the interval. Other expressions enter and leave gently.
#[allow(dead_code)]
pub fn reactions(
    c: &Canvas<'_>,
    seconds: f64,
    components: art::Expressions,
) -> Vec<(&'static str, f64)> {
    let now = source_ns(seconds).max(0) as u64;
    let list = project(&c.clip["art"]["reactions"], |s| s);
    art::compose(list.rows(), components, now, c.cover, c.video.is_some())
        .into_iter()
        .filter(|(_, w)| *w > 0)
        .map(|(name, w)| (name, fraction(w)))
        .collect()
}

// The enclosing scene owns placement. Only accept fragments after validate().
// Clip again so decorative motion cannot reach the title or caption.
#[allow(dead_code)]
pub fn chapter<'a>(c: &'a Canvas<'_>, seconds: f64) -> Option<(&'a str, String)> {
    script::chapter(&panels(c.clip)?, source_ns(seconds), c.cover)
}
