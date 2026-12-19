//! Participants belong to the edit. Names and colors come only from local databases.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

fn id(v: &Value) -> Option<i64> {
    let s = v.as_str()?;
    let n = s.parse::<i64>().ok()?;
    (n > 0 && n.to_string() == s).then_some(n)
}

// A missing declaration is unknown. An empty array explicitly confirms solo.
fn participants(clip: &Value, host: i64) -> Result<Vec<i64>> {
    let declaration = clip["guests"].as_array();
    let mut ids = declaration
        .into_iter()
        .flatten()
        .map(|guest| id(guest).context("连麦成员须填写已核实的成员 ID 字符串"))
        .collect::<Result<Vec<_>>>()?;
    ids.sort_unstable();
    ensure!(
        domain::declared_cast(host, declaration.is_some(), &ids),
        "请核对并填写 guests，不能重复或包含主播，确认无人连麦才填空数组"
    );
    for line in clip["lines"].as_array().into_iter().flatten() {
        if let Some(speaker) = line.get(4) {
            let n = id(speaker).context("请核实字幕发言人的成员 ID")?;
            ensure!(
                domain::speaker_known(n, host, ids.contains(&n)),
                "字幕发言人未列入本条连麦成员"
            );
        }
    }
    Ok(ids)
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
            speakers[m.id.to_string()] =
                json!({"name":m.name,"color":value["main"],"palette":value["ordered"]});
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
        *issue = json!({"status":"needs_input","error":if known{"palette_required"}else{"guests_unconfirmed"},
            "next":if known{"choose_color"}else{"identify_guests"},"missing_colors":missing,"guest_issues":invalid});
        bail!("请先核实连麦成员并补齐全部应援色，禁止代色或跳过");
    }
    Ok(Cast {
        host: primary.context("主播应援色未设置")?,
        speakers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn declarations_are_explicit_and_local_to_each_clip() -> Result<()> {
        assert!(participants(&json!({}), 7).is_err());
        assert!(participants(&json!({"guests":[]}), 7)?.is_empty());
        for guests in [
            json!(null),
            json!(["7"]),
            json!([8]),
            json!(["08"]),
            json!(["8", "8"]),
            json!(["未知"]),
        ] {
            assert!(participants(&json!({"guests":guests}), 7).is_err());
        }
        let mut clip = json!({"guests":["8","9"],"lines":[[0,1,"好",null,"9"]]});
        assert_eq!(participants(&clip, 7)?.len(), 2);
        clip["guests"] = json!(["8"]);
        assert!(participants(&clip, 7).is_err());
        Ok(())
    }
}
