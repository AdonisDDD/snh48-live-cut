//! Derive highlights from speech. Only real aligned onsets may refine a step.
use super::*;
use crate::domain::alignment::align;
pub(super) type Speech = Vec<(i64, char)>;
pub(super) type Terms = std::collections::HashSet<[char; 3]>;

// Recurring three-character names can be absent from the offline dictionary.
// Require varied context on both sides, so repeated sentences don't bind every word.
pub(super) fn recurring(lines: &Value) -> Terms {
    let mut contexts = std::collections::HashMap::new();
    for line in lines.as_array().into_iter().flatten() {
        let chars: Vec<_> = line[2].as_str().unwrap_or_default().chars().collect();
        for (i, word) in chars.windows(3).enumerate() {
            if !word.iter().all(|c| ('一'..='龥').contains(c)) {
                continue;
            }
            let term = [word[0], word[1], word[2]];
            let (left, right) = contexts.entry(term).or_insert_with(|| {
                (
                    std::collections::HashSet::new(),
                    std::collections::HashSet::new(),
                )
            });
            left.insert(i.checked_sub(1).map(|k| chars[k]));
            right.insert(chars.get(i + 3).copied());
        }
    }
    contexts
        .into_iter()
        .filter_map(|(word, (l, r))| (l.len() >= 3 && r.len() >= 3).then_some(word))
        .collect()
}

pub(super) fn speech(root: &Path, meta: &Value) -> Result<Speech> {
    let mut tokens = Vec::new();
    if meta["timing"].is_null() {
        return Ok(tokens);
    }
    let path = crate::ledger::safe(root, meta["timing"][0].as_str().context("转录路径缺失")?)?;
    crate::ledger::identity(&path)?;
    let data = fs::read_to_string(path)?;
    ensure!(
        crate::integrity::hash(data.as_bytes()) == meta["timing"][1],
        "字幕转录已变化，请重新核对"
    );
    for row in data.lines() {
        let v: Value = serde_json::from_str(row)?;
        // Never borrow timing from an adjacent segment or silently zip a
        // truncated list. A malformed row leaves the cue interpolator in charge.
        if let Some(row) = anchors(&v) {
            tokens.extend(row);
        }
    }
    tokens.sort_by_key(|x| x.0);
    Ok(tokens)
}

fn anchors(row: &Value) -> Option<Speech> {
    crate::domain::json::anchors(&crate::plan::project(row, |s| {
        let (mut chars, basic) = crate::domain::json::token_chars(s);
        if !basic {
            chars.retain(|c| c.is_alphanumeric());
        }
        chars
    }))
}

pub(super) struct Line {
    pub text: String,
    // Spoken onset, then the half-open UTF-8 range after wrapping.
    pub steps: Vec<(i64, usize, usize)>,
}

impl Line {
    pub fn new(
        text: &str,
        start: i64,
        end: i64,
        speech: &Speech,
        width: usize,
        terms: &Terms,
        emphasis: Option<i64>,
    ) -> Self {
        let chars: Vec<_> = text.chars().collect();
        let lo = speech.partition_point(|x| x.0 < start);
        let hi = speech.partition_point(|x| x.0 < end);
        let (times, onset) = align(&chars, &speech[lo..hi], start, end, emphasis);
        let segmenter = icu_segmenter::WordSegmenter::new_dictionary(Default::default());
        let edges: Vec<_> = segmenter.segment_str(text).collect();
        let mut boundaries: Vec<_> = text
            .char_indices()
            .map(|(i, _)| edges.binary_search(&i).is_ok())
            .collect();
        boundaries.push(true);
        for (i, word) in chars.windows(3).enumerate() {
            if terms.contains(word) {
                boundaries[i..=i + 3].copy_from_slice(&[true, false, false, true]);
            }
        }
        let mut breaks = vec![0];
        let mut a = 0;
        while a < chars.len() {
            let max = (a + 6).min(chars.len());
            let mut b = max;
            let mut best = i64::MIN;
            for k in a + 1..=max {
                let last = chars[k - 1];
                let punct = "，。？！、…：,!?\n".contains(last);
                let gap = (times[k] - times[k - 1]) / 1_000_000;
                let rest = chars.len() - k;
                let mut score = gap.min(280) - 140 * (k - a).abs_diff(4) as i64;
                if k == chars.len() {
                    score += 100
                }
                if rest == 1 || k == a + 1 {
                    score -= 450
                }
                if rest > 0 && "，。？！、…：,!?".contains(chars[k]) {
                    score -= 900
                }
                if !boundaries[k] {
                    score -= 1200
                }
                if rest > 0 && boundaries[k - 1] && "在把跟就的和让发".contains(last) {
                    score -= 390
                }
                if rest > 0 && "在就别让把跟去没怎".contains(chars[k]) {
                    score += 185
                }
                if punct && (k - a <= 5 || last == '\n') {
                    b = k;
                    break;
                }
                if score > best {
                    best = score;
                    b = k
                }
            }
            if b < chars.len() && chars[b] == '\n' {
                b += 1
            }
            breaks.push(b);
            a = b;
        }
        let mut out = String::new();
        let mut steps = Vec::new();
        // Balance rows without splitting a timed phrase or moving text between frames.
        let mut wraps = vec![false; chars.len() + 1];
        let mut from = 0;
        for (i, &to) in breaks.iter().enumerate().skip(1) {
            if to == chars.len() || chars[to - 1] == '\n' {
                let mut start = breaks[from];
                while to - start > width {
                    let goal = start + (to - start).div_ceil((to - start).div_ceil(width));
                    let Some(k) = breaks[from + 1..i]
                        .iter()
                        .copied()
                        .filter(|&v| v > start && v - start <= width)
                        .min_by_key(|&v| v.abs_diff(goal))
                    else {
                        break;
                    };
                    wraps[k] = true;
                    start = k;
                }
                from = i;
            }
        }
        // An exact original token onset can refine a highlight after line
        // wrapping. An interpolated time may animate the cue, never split a word.
        if let Some(k) = onset
            && let Err(i) = breaks.binary_search(&k)
        {
            breaks.insert(i, k);
        }
        for pair in breaks.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if wraps[a] {
                out.push('\n')
            }
            let pos = out.len();
            out.extend(chars[a..b].iter());
            let value = &out[pos..];
            let word = value.trim_matches(|c: char| !c.is_alphanumeric());
            if !word.is_empty() {
                let x = pos + value.find(word).unwrap();
                steps.push((times[a], x, x + word.len()));
            }
        }
        Self { text: out, steps }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exact_emphasis_refines_the_current_fill_without_reflow() {
        let text = "觉得像的扣一";
        let words = text
            .chars()
            .enumerate()
            .map(|(i, c)| (i as i64 * 100_000_000, c))
            .collect();
        let render = |speech, beat| Line::new(text, 0, 600_000_000, speech, 8, &Terms::new(), beat);
        let plain = render(&words, None);
        let marked = render(&words, Some(400_000_000));
        assert_eq!(plain.text, marked.text);
        let &(start, lo, hi) = marked.steps.last().unwrap();
        assert_eq!((start, &marked.text[lo..hi]), (400_000_000, "扣一"));
        assert_eq!(render(&words, Some(399_999_999)).steps, plain.steps);
        assert_eq!(
            render(&vec![], Some(300_000_000)).steps,
            render(&vec![], None).steps
        );
    }
    #[test]
    fn speech_drives_the_same_sentence_across_frames() {
        let text = "我们明天一起去看看音乐会";
        let words = text
            .chars()
            .enumerate()
            .map(|(i, c)| (i as i64 * 100_000_000, c))
            .collect();
        let l = Line::new(text, 0, 2_000_000_000, &words, 13, &Terms::new(), None);
        assert!(l.steps.len() >= 3);
        for (at, start, _) in l.steps {
            assert_eq!(at, l.text[..start].chars().count() as i64 * 100_000_000);
        }
    }
    #[test]
    fn duplicate_phrases_and_multiline() {
        let repeated = Line::new(
            "现在开始，\n现在开始",
            0,
            3_000_000_000,
            &vec![],
            12,
            &Terms::new(),
            None,
        );
        assert_eq!(
            repeated
                .steps
                .iter()
                .map(|&(_, a, b)| &repeated.text[a..b])
                .collect::<Vec<_>>(),
            ["现在开始", "现在开始"]
        );
        assert!(repeated.steps[0].0 == 0 && repeated.steps[1].0 > 0);
        let l = Line::new(
            "快点，快点，\n我们明天一起去看看音乐会",
            0,
            4_000_000_000,
            &vec![],
            8,
            &Terms::new(),
            None,
        );
        assert_eq!(
            l.text.replace('\n', ""),
            "快点，快点，我们明天一起去看看音乐会"
        );
        assert!(l.steps.len() >= 4 && l.steps[0].0 == 0);
        assert!(
            l.steps
                .windows(2)
                .all(|p| p[0].0 < p[1].0 && p[0].2 <= p[1].1)
        );
        for (_, start, end) in l.steps {
            assert!(!l.text[start..end].contains('\n'))
        }
    }
    #[test]
    fn recurring_term_stays_in_one_step() {
        let lines = serde_json::json!([
            [0, 1, "看小星星吧"],
            [1, 2, "小星星在哪"],
            [2, 3, "我画了小星星图案"]
        ]);
        let l = Line::new(
            "我画了小星星图案",
            0,
            2_000_000_000,
            &vec![],
            7,
            &recurring(&lines),
            None,
        );
        assert!(
            l.steps
                .iter()
                .any(|&(_, start, end)| l.text[start..end].contains("小星星"))
        );
    }
}
