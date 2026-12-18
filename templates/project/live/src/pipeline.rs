//! 文件是处理单位。时间轴和字幕只经标准输入传给现有渲染器。
use super::*;
use profile::Member;
use rusqlite::{Connection, params};

fn python(root: &Path, lib: &str) -> Result<Command> {
    let exe = env::var_os("IDOLCUT_PYTHON")
        .map(std::path::PathBuf::from)
        .or_else(|| Some(root.join(".tmp/venv/bin/python3")).filter(|p| p.is_file()))
        .unwrap_or_else(|| "python3".into());
    let mut cmd = Command::new(exe);
    fs::create_dir_all(root.join(".tmp"))?;
    cmd.current_dir(root)
        .env("TMPDIR", root.join(".tmp"))
        .env("PYTHONPATH", root.join(".tmp").join(lib))
        .env("PYTHONDONTWRITEBYTECODE", "1");
    Ok(cmd)
}

fn source(root: &Path, db: &Connection, m: &Member, id: i64, resume: bool) -> Result<Value> {
    let key = id.to_string();
    let state: String = db
        .query_row(
            "SELECT edit_status FROM recordings WHERE live_id=? AND member_id=?",
            params![key, m.id],
            |r| r.get(0),
        )
        .context("当前成员无此文件")?;
    ensure!(
        matches!(state.as_str(), "pending" | "failed" | "review")
            || (resume && state == "editing" && cut::active(db, m.id, id)?),
        "文件已处理或正在处理，停止重复任务"
    );
    ensure!(
        recordings::refresh(db, root, m.id, id)? == "downloaded",
        "原片不可用"
    );
    let (path, kind, date): (String, String, String) = db.query_row(
        "SELECT source_path,kind,started_at FROM recordings WHERE live_id=? AND member_id=?",
        params![key, m.id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    Ok(
        json!({"path":path,"radio":kind=="电台","date":date,"name":m.name,"group":m.group,"state":state}),
    )
}

pub fn analyze(root: &Path, db: &Connection, m: &Member, id: i64) -> Result<()> {
    let v = source(root, db, m, id, false)?;
    ensure!(v["state"] != "review", "已有分析，等待确认");
    let out = root.join(format!(".tmp/{}-{id}.jsonl", m.id));
    if !out.is_file() {
        let tmp = out.with_extension(format!("{}.jsonl", Uuid::new_v4()));
        let result = python(root, "lib")?
            .arg("analyze.py")
            .arg(v["path"].as_str().unwrap())
            .arg("--worker-output")
            .arg(&tmp)
            .status()?;
        if !result.success() {
            let _ = fs::remove_file(tmp);
            bail!("转录失败")
        }
        fs::rename(tmp, &out)?;
    }
    println!("转录文件 {}", out.display());
    Ok(())
}

pub fn render(root: &Path, db: &Connection, m: &Member, file: &str, single: bool) -> Result<()> {
    let mut plan: Value = serde_json::from_slice(&fs::read(file)?)?;
    let id: i64 = plan["live_id"]
        .as_str()
        .context("live_id 需为字符串")?
        .parse()?;
    let total = plan["clips"]
        .as_array()
        .filter(|v| !v.is_empty())
        .context("未提供切片")?
        .len();
    let ordinal = if single {
        ensure!(
            plan["member_id"].as_str() == Some(&m.id.to_string()),
            "逐条方案需用字符串 member_id 指定当前成员"
        );
        let mut titles = HashSet::new();
        for clip in plan["clips"].as_array().unwrap() {
            let title = clip["title"].as_str().context("缺少标题")?.trim();
            ensure!(
                !title.is_empty() && titles.insert(title),
                "同场标题为空或重复"
            );
        }
        let no = cut::next(db, m.id, id, total)?;
        let clip = plan["clips"][no - 1].take();
        plan["clips"] = json!([clip]);
        no
    } else {
        0
    };
    let mut src = source(root, db, m, id, single)?;
    src["color"] = profile::palette(root, m)?.context("请先确认该成员的应援色")?;
    src["member_id"] = json!(m.id.to_string());
    let radio = src["radio"] == true;
    src["design"] = profile::design(root, m.id, radio)?;
    let kind = if radio { "radio" } else { "live" };
    src["creative"] = json!(designs::active(&designs::open(root)?, m.id, kind)?);
    let clips = plan["clips"]
        .as_array()
        .filter(|a| !a.is_empty())
        .context("未提供切片")?;
    let mut names = HashSet::new();
    for clip in clips {
        let title = component(clip["title"].as_str().context("缺少标题")?.trim())?;
        ensure!(
            !matches!(title, "." | "..") && names.insert(title),
            "标题无效或重复"
        );
        let parts = clip["parts"]
            .as_array()
            .filter(|a| !a.is_empty())
            .context("缺少片段")?;
        if let Some(lines) = clip.get("lines") {
            for line in lines.as_array().context("lines 应为数组")? {
                let start = line[0].as_f64().context("字幕起点应为秒数")?;
                let end = line[1].as_f64().context("字幕终点应为秒数")?;
                ensure!(
                    start >= 0.0 && end > start && line[2].is_string(),
                    "字幕时间或文本无效"
                );
            }
        }
        for pair in parts {
            let a = pair[0].as_f64().context("起点应为秒数")?;
            let b = pair[1].as_f64().context("终点应为秒数")?;
            ensure!(
                a >= 0.0 && b - a >= 0.05 && pair.as_array().is_some_and(|p| p.len() == 2),
                "片段范围错误"
            );
        }
    }
    let progress = if single {
        Some(cut::reserve(db, m.id, id, total, ordinal)?)
    } else {
        work::change(db, root, m, id, "start", None)?;
        None
    };
    let dir = progress
        .as_ref()
        .map(cut::Progress::target)
        .unwrap_or_else(|| format!("Export/{}/{id}-{}", m.id, Uuid::new_v4()));
    plan["source"] = src;
    plan["target"] = json!(dir);
    plan["ordinal"] = json!(ordinal);
    let result = (|| -> Result<()> {
        let mut child = python(root, "render-lib")?
            .args(["render.py", "--worker"])
            .stdin(Stdio::piped())
            .spawn()?;
        let sent = serde_json::to_writer(child.stdin.take().unwrap(), &plan);
        let status = child.wait()?;
        sent?;
        ensure!(status.success(), "导出失败");
        Ok(())
    })();
    if let Some(p) = progress {
        cut::rendered(db, m.id, id, &p, result.is_ok())?;
        if result.is_ok() {
            cut::get(db, m.id, id)?.context("进度异常")?.show();
        }
    } else if result.is_err() {
        work::change(db, root, m, id, "fail", None)?;
    } else {
        work::change(db, root, m, id, "done", Some(&dir))?;
        println!("{dir}");
    }
    if profile::current(root)?.id == m.id {
        profile::publish(root, m, db)?;
    }
    result
}
