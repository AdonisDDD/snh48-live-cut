//! Independent, source-timed marker bands. Word selection never enters
//! the segmentation, wrapping, speaker label or spoken-phrase cursor.
use super::{Context, Result, Value, ensure, escape};
use crate::{
    domain::{self, emphasis},
    plan::{node, project},
};
use resvg::{
    tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Rect, Transform},
    usvg,
};

pub(super) use crate::domain::{Mark, Visible, visible};

pub(super) struct BandStyle<'a> {
    pub shade: &'a str,
    pub ink: &'a str,
}

fn document(clip: &Value) -> emphasis::Item<'_> {
    clip["art"]
        .get("marks")
        .map_or(domain::tree::Node::Absent, |list| {
            project(list, |s| emphasis::Word {
                bytes: s.as_bytes(),
                glyphs: s.chars().map(|c| (c, c.is_alphanumeric())).collect(),
            })
        })
}

pub(super) fn parse(clip: &Value) -> Result<Vec<Vec<Mark>>> {
    use emphasis::Bad;
    emphasis::parse(&node(&clip["lines"]),&node(&clip["parts"]),&document(clip))
        .map_err(|cause|match cause{
            Bad::List=>anyhow::anyhow!("art.marks 须为重点词数组"),
            Bad::Times=>anyhow::anyhow!("字幕或保留片段的原声区间无效"),
            Bad::Index(i)=>anyhow::anyhow!("第 {} 个重点词无效。请核对字幕文字、重复词的 occurrence（从 1 开始）和原片时间。不能重叠、跨句或跨跳切", i+1),
        })
}

// A one-line wording correction can remove or duplicate the selected
// word. Never silently move its band to a different occurrence or speaker.
pub(crate) fn revise_marks(clip: &mut Value, row: usize, old: &str) -> Result<()> {
    let mask = emphasis::revision(&node(&clip["lines"]), row, old.as_bytes(), &document(clip))
        .context("修订字幕缺少正文或原声时间无效")?;
    if mask.is_empty() {
        return Ok(());
    }
    let items = clip
        .get_mut("art")
        .and_then(|a| a.get_mut("marks"))
        .and_then(Value::as_array_mut)
        .context("修订时未找到对应的重点词数组")?;
    if !emphasis::apply(items, &mask) {
        anyhow::bail!("修订时重点词数量发生变化")
    }
    Ok(())
}

// Measure only. A decoration span gives the actual font advances (including
// kerning, fallback fonts, full-width punctuation and speaker indentation).
// This tree never reaches resvg::render. The output text is left untouched.
impl Visible {
    pub(super) fn probe_row(
        self,
        line: &str,
        base: usize,
        label: &str,
        cx: u32,
        y: f32,
        size: u32,
    ) -> Result<String> {
        let (lo, hi) = self.range;
        let Some((a, b)) = domain::mark_in_row(base, line.len(), lo, hi) else {
            return Ok(String::new());
        };
        let word = line.get(a..b).context("重点词跨越字符边界")?;
        Ok(format!(
            r#"<text x="{cx}" y="{y}" font-size="{size}" font-weight="700" stroke="none" text-anchor="middle">{label}{}<tspan text-decoration="underline">{}</tspan>{}</text>"#,
            escape(&line[..a]),
            escape(word),
            escape(&line[b..])
        ))
    }

    pub(super) fn paint(
        self,
        target: &mut Pixmap,
        probe: &str,
        opt: &usvg::Options<'_>,
        transform: Transform,
        bounds: Rect,
        style: BandStyle<'_>,
    ) -> Result<()> {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="1920" height="1080" font-family="{}">{probe}</svg>"#,
            escape(&opt.font_family)
        );
        let measured = usvg::Tree::from_str(&svg, opt)?;
        let rgb = |color: &str| {
            u32::from_str_radix(color.trim_start_matches('#'), 16).map(u32::to_be_bytes)
        };
        let [_, r, g, b] = rgb(style.shade).context("缺少有效的发言人重点词底色")?;
        let dark_ink = rgb(style.ink).is_ok_and(|[_, r, g, b]| domain::dark(r, g, b));
        let mut paint = Paint::default();
        paint.set_color_rgba8(r, g, b, domain::mark_alpha(self.alpha, dark_ink));
        let mut count = 0;
        for node in measured.root().children() {
            let usvg::Node::Text(t) = node else { continue };
            let baseline = t
                .chunks()
                .first()
                .and_then(|c| c.y())
                .context("无法定位重点词基线")?;
            for span in t.layouted() {
                let Some(path) = &span.underline else {
                    continue;
                };
                let box_ = path.bounding_box();
                let em = span.font_size.get();
                let rect = Rect::from_ltrb(
                    box_.left(),
                    baseline - 0.13 * em,
                    box_.right(),
                    baseline + 0.12 * em,
                )
                .and_then(|r| r.transform(transform))
                .and_then(|r| r.intersect(&bounds))
                .context("重点词底色超出字幕区")?;
                // A soft, slightly slanted band behind the lower part of the
                // letters. All control points lie inside the clipped area.
                let (x, y, w, h) = (rect.x(), rect.y(), rect.width(), rect.height());
                let d = (h * 0.18).min(w * 0.16);
                let mut pen = PathBuilder::new();
                pen.move_to(x + d, y + 0.08 * h);
                pen.line_to(x + w - d, y);
                pen.quad_to(x + w, y, x + w, y + d);
                pen.line_to(x + w - 0.5 * d, y + 0.9 * h);
                pen.line_to(x + d, y + h);
                pen.quad_to(x, y + h, x, y + h - d);
                pen.close();
                target.fill_path(
                    &pen.finish().context("无法绘制重点词底色")?,
                    &paint,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
                count += 1;
            }
        }
        ensure!(count > 0, "未能从排版结果定位重点词");
        Ok(())
    }
}
