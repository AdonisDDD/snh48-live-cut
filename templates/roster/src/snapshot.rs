use super::domain::directory::{self, Action, Batch, Column, Issue, Profile, Raw};
use anyhow::{Context, Result, bail, ensure};
use rusqlite::{Connection, TransactionBehavior};
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};

fn observe(row: &Value) -> Raw<'_> {
    let id = match &row["id"] {
        Value::Null => Column::Null,
        v => match v.as_i64().or_else(|| v.as_str()?.parse().ok()) {
            Some(n) => Column::Value(n),
            None => Column::Invalid,
        },
    };
    let team = match &row["team"] {
        Value::Null => Column::Null,
        Value::String(s) => Column::Value(s.as_str()),
        _ => Column::Invalid,
    };
    let generation = match &row["generation"] {
        Value::Null => Column::Null,
        Value::String(s) => Column::Value(s.as_str()),
        _ => Column::Invalid,
    };
    let active = &row["isInGroup"];
    Raw {
        id,
        name: row["ownerName"].as_str().unwrap_or_default(),
        group: row["groupName"].as_str().unwrap_or_default(),
        team,
        generation,
        active: directory::membership(active.as_bool(), active.as_i64()),
    }
}

fn document(row: &Profile<'_>) -> Value {
    let mut doc = json!({"id": row.id, "ownerName": row.name, "groupName": row.group,
        "team": row.team, "isInGroup": row.active});
    if let Some(generation) = row.generation {
        doc["generation"] = json!(generation);
    }
    doc
}

pub fn parse(input: Value) -> Result<(i64, Vec<Value>)> {
    let data = input.get("data").unwrap_or(&input);
    let date = if input.get("data").is_some() {
        directory::timestamp(input["updatedAt"].as_i64()).context("项目快照缺少有效 updatedAt")?
    } else {
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as i64
    };
    let mut raw: Vec<&Value> = vec![];
    if let Some(array) = data.as_array() {
        raw.extend(array);
    } else {
        for key in directory::groups() {
            if let Some(v) = data.get(key) {
                raw.extend(v.as_array().context("名册分组不是数组")?);
            }
        }
    }
    let fields = directory::project(&raw, |row| observe(row));
    let profiles = match directory::profiles(&fields) {
        Ok(rows) => rows,
        Err((n, issue)) => match issue {
            Issue::Id => bail!("第 {n} 条成员 ID 无效"),
            Issue::Duplicate => bail!("第 {n} 条成员 ID 重复，请核实来源"),
            Issue::Active => bail!("第 {n} 条在团状态无效"),
            Issue::Team => bail!("第 {n} 条队伍格式错误"),
            Issue::Generation => bail!("第 {n} 条期数格式错误，请用文本标注期数"),
            Issue::Name => bail!("第 {n} 条缺少 ownerName"),
            Issue::Group => bail!("第 {n} 条缺少 groupName"),
            Issue::NoId => bail!("名册中没有可用成员 ID"),
        },
    };
    Ok((date, directory::project(&profiles, document)))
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
    let populated: bool = tx.query_row(directory::POPULATED, [], |r| r.get(0))?;
    match directory::action(initial, populated, removed) {
        Action::Keep => return Ok(()),
        Action::Reject => bail!("初装不能确认移除成员"),
        Action::Create => {}
        Action::Refresh => {
            // 持有写锁时重新读取最新版本和全部已登记的编号。
            let header = tx.query_row(directory::HEADER, [], |r| Ok((r.get(0)?, r.get(1)?)));
            let Some((previous, count)) =
                directory::version(date, header).context("现有成员库缺少快照信息，未覆盖")?
            else {
                bail!("快照时间早于本地记录，保留现有成员库");
            };
            let actual: usize = tx.query_row(directory::COUNT, [], |r| r.get(0))?;
            ensure!(count > 0 && count == actual, "原名册条数异常，未覆盖");
            let next = directory::project(rows, |row| row["id"].as_i64());
            let mut stmt = tx.prepare(directory::IDS)?;
            let old = stmt
                .query_map([], |r| r.get::<_, i64>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            if let Err(n) = directory::refresh(previous, date, count, actual, &old, &next, removed)
            {
                bail!("新快照缺少 {n} 个既有 ID，核实名册差异，保留原库");
            }
        }
    }
    directory::publish(
        tx,
        Batch {
            refresh: populated,
            date,
            rows,
        },
        |tx, sql| {
            tx.execute(sql, [])?;
            Ok(())
        },
        |tx, sql, rows| {
            directory::insert(tx.prepare(sql)?, rows, |mut stmt, (ordinal, row)| {
                stmt.execute((ordinal, row.to_string()))?;
                Ok(stmt)
            })
        },
        |tx, sql, args| {
            tx.execute(sql, args)?;
            Ok(())
        },
        |tx| Ok(tx.commit()?),
    )
}
