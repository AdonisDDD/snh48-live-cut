//! Participants belong to the edit. Names and colors come only from local databases.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

// A missing declaration is unknown. An empty array explicitly confirms solo.
fn participants(clip: &Value, host: i64) -> Result<Vec<i64>> {
    let (guests, lines) = domain::cast::keys();
    let ids = clip[guests]
        .as_array()
        .into_iter()
        .flatten()
        .map(observe::atom)
        .collect::<Vec<_>>();
    let rows = clip[lines]
        .as_array()
        .into_iter()
        .flatten()
        .map(|line| {
            line.as_array()
                .into_iter()
                .flatten()
                .map(observe::atom)
                .collect()
        })
        .collect::<Vec<_>>();
    domain::cast::clip(host,observe::atom(&clip[guests]),&ids,&rows)
        .context("请核对并填写 guests，成员 ID 须为正整数字符串，不能重复或包含主播。字幕发言人须在本条声明，确认无人连麦才填空数组")
}

pub struct Cast {
    pub host: Value,
    pub speakers: Value,
}

pub fn load(root: &Path, host: &profile::Member, clips: &[Value], first: usize) -> Result<Cast> {
    let mut issue = Value::Null;
    let result = inspect(root, host, clips, first, &mut issue);
    if !issue.is_null() {
        reply::put(issue);
    }
    result
}
pub fn inspect(
    root: &Path,
    host: &profile::Member,
    clips: &[Value],
    first: usize,
    issue: &mut Value,
) -> Result<Cast> {
    let mut participants_by_id = BTreeMap::<i64, Vec<usize>>::new();
    let mut invalid = vec![];
    for (i, clip) in clips.iter().enumerate() {
        let ordinal = first + i;
        match participants(clip, host.id) {
            Ok(ids) => {
                for n in ids {
                    participants_by_id.entry(n).or_default().push(ordinal);
                }
            }
            Err(err) => invalid.push(json!({"ordinal":ordinal,"reason":err.to_string()})),
        }
    }
    let mut missing = vec![];
    let mut speakers = json!({});
    let colors = profile::colors(root)?;
    let mut read = |m: &profile::Member, ordinals: &[usize]| -> Result<Option<Value>> {
        let info = profile::palette_in(&colors, m)?;
        if let Some(value) = info.value {
            speakers[m.id.to_string()] = json!({"name":m.name,"color":value["main"],"mark":value["mark"],"palette":value["ordered"]});
            Ok(Some(value))
        } else {
            missing.push(json!({"member_id":m.id.to_string(),"name":m.name,"ordinals":ordinals,
                "reason":info.notice.unwrap_or("未设置应援色"),"command":format!("./idolcut color {}",m.id)}));
            Ok(None)
        }
    };
    let primary = read(host, &[])?;
    if !participants_by_id.is_empty() {
        let roster = members::local(root)?;
        for (&n, ordinals) in &participants_by_id {
            match profile::resolve_in(&roster,&n.to_string()) {
                Ok(m)=>{ read(&m,ordinals)?; }
                Err(_)=>invalid.push(json!({"member_id":n.to_string(),"ordinals":ordinals,"reason":"连麦成员 ID 无法在本地名册中核实"})),
            }
        }
    }
    let known = invalid.is_empty();
    let expected = participants_by_id
        .keys()
        .copied()
        .chain([host.id])
        .collect::<BTreeSet<_>>();
    let mut colored = speakers
        .as_object()
        .unwrap()
        .keys()
        .map(|s| s.parse::<i64>())
        .collect::<std::result::Result<Vec<_>, _>>()?;
    colored.sort_unstable();
    if !domain::same_cast(
        known,
        primary.is_some(),
        &expected.into_iter().collect::<Vec<_>>(),
        &colored,
    ) {
        for issue in &invalid {
            println!("【连麦身份待核实】{issue}");
        }
        for item in &missing {
            println!(
                "【应援色待补齐】{}（{}）请运行 {}",
                item["name"],
                item["member_id"],
                item["command"].as_str().unwrap_or_default()
            );
        }
        let (error, next) = domain::cast::missing(known);
        *issue = json!({"status":"needs_input","error":error,
            "next":next,"missing_colors":missing,"guest_issues":invalid});
        bail!("请先核实连麦成员并补齐全部应援色，禁止代色或跳过");
    }
    Ok(Cast {
        host: primary.context("主播应援色未设置")?,
        speakers,
    })
}
