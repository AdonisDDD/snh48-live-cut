use anyhow::{Context, Result, bail, ensure};
use rusqlite::{Connection, TransactionBehavior, params};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    time::{SystemTime, UNIX_EPOCH},
};
pub fn parse(input: Value) -> Result<(i64, Vec<Value>)> {
    let data = input.get("data").unwrap_or(&input);
    let date = if input.get("data").is_some() {
        input["updatedAt"]
            .as_i64()
            .filter(|v| *v > 0)
            .context("项目快照缺少有效 updatedAt")?
    } else {
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as i64
    };
    let mut raw = vec![];
    if let Some(array) = data.as_array() {
        raw.extend(array);
    } else {
        for key in ["roomId", "members", "retired"] {
            if let Some(v) = data.get(key) {
                raw.extend(v.as_array().context("名册分组不是数组")?);
            }
        }
    }
    let mut ids = HashSet::new();
    let mut rows = Vec::with_capacity(raw.len());
    for (index, row) in raw.into_iter().enumerate() {
        let n = index + 1;
        let field = |k: &str| {
            row[k]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .with_context(|| format!("第 {n} 条缺少 {k}"))
        };
        let id = match &row["id"] {
            Value::Null => None,
            v => {
                let id = v
                    .as_i64()
                    .or_else(|| v.as_str()?.parse().ok())
                    .filter(|id| *id > 0)
                    .with_context(|| format!("第 {n} 条成员 ID 无效"))?;
                ensure!(ids.insert(id), "第 {n} 条成员 ID 重复，请核实来源");
                Some(id)
            }
        };
        let active = match row["isInGroup"].as_bool() {
            Some(b) => b,
            None => match row["isInGroup"].as_i64() {
                Some(v @ 0..=1) => v == 1,
                _ => bail!("第 {n} 条在团状态无效"),
            },
        };
        ensure!(
            row["team"].is_null() || row["team"].is_string(),
            "第 {n} 条队伍格式错误"
        );
        rows.push(json!({"id": id, "ownerName": field("ownerName")?,
            "groupName": field("groupName")?, "team":row["team"], "isInGroup":active}));
    }
    ensure!(!ids.is_empty(), "名册中没有可用成员 ID");
    Ok((date, rows))
}

pub fn store(
    db: &mut Connection,
    date: i64,
    rows: &[Value],
    initial: bool,
    removed: &[i64],
) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute_batch(include_str!("members.sql"))?;
    let populated: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM members)", [], |r| r.get(0))?;
    if initial && populated {
        return Ok(());
    }
    if populated {
        // 取得写锁后再核对最新的版本和成员，避免过期或残缺响应抹掉已有绑定。
        let (previous, count): (i64, usize) = tx
            .query_row(
                "SELECT updated_ms, row_count FROM member_snapshot WHERE singleton=1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .context("现有成员库缺少快照信息，未覆盖")?;
        ensure!(date >= previous, "快照时间早于本地记录，保留现有成员库");
        let actual: usize = tx.query_row("SELECT count(*) FROM members", [], |r| r.get(0))?;
        ensure!(count > 0 && count == actual, "原名册条数异常，未覆盖");
        let next_ids: HashSet<_> = rows.iter().filter_map(|row| row["id"].as_i64()).collect();
        let mut stmt = tx.prepare("SELECT id FROM members WHERE id IS NOT NULL")?;
        let mut missing = Vec::new();
        for id in stmt.query_map([], |r| r.get::<_, i64>(0))? {
            let id = id?;
            if !next_ids.contains(&id) {
                missing.push(id)
            }
        }
        missing.sort_unstable();
        let mut approved = removed.to_vec();
        approved.sort_unstable();
        ensure!(
            super::domain::roster_update(previous, date, count, actual, missing == approved),
            "新快照缺少 {} 个既有 ID，核实名册差异，保留原库",
            missing.len()
        );
        drop(stmt);
        tx.execute("DELETE FROM members", [])?;
    } else {
        ensure!(removed.is_empty(), "初装不能确认移除成员");
    }
    {
        let mut stmt = tx.prepare("INSERT INTO members(source_row, profile) VALUES (?,?)")?;
        for (i, row) in rows.iter().enumerate() {
            stmt.execute(params![i + 1, row.to_string()])?;
        }
    }
    tx.execute(
        "INSERT INTO member_snapshot(singleton,updated_ms,row_count) VALUES(1,?,?)
         ON CONFLICT(singleton) DO UPDATE SET updated_ms=excluded.updated_ms,row_count=excluded.row_count",
        params![date, rows.len()],
    )?;
    tx.commit()?;
    Ok(())
}
