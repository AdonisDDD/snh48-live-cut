//! Per-story vector drawings are part of the clip signature, never the member template.
use super::{Canvas, Context, Result, Value, ensure};
use crate::domain::{story as script, vector};
use crate::plan::{denied_title, project};
use resvg::usvg;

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
    let mut pix = resvg::tiny_skia::Pixmap::new(600, 300).context("无法创建题图画布")?;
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
pub fn reaction<'a>(c: &'a Canvas<'_>, seconds: f64, opaque: &[&str]) -> Option<(&'a str, f64)> {
    let now = source_ns(seconds).max(0) as u64;
    let list = script::source(c.clip["art"].get("reactions"), c.clip.get("reactions"))?;
    let (key, weight) = script::reaction(&project(list, |s| s), now, opaque, c.cover)?;
    Some((key, fraction(weight)))
}

// The enclosing scene owns placement. Only accept fragments after validate().
// Clip again so decorative motion cannot reach the title or caption.
#[allow(dead_code)]
pub fn chapter<'a>(c: &'a Canvas<'_>, seconds: f64) -> Option<(&'a str, String)> {
    script::chapter(&panels(c.clip)?, source_ns(seconds), c.cover)
}
