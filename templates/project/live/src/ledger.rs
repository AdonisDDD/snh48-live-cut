use super::*;
pub use crate::integrity::digest;
use rusqlite::{Connection, OptionalExtension, Params, params};
use std::{
    os::unix::fs::MetadataExt,
    path::{Component, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[cfg(test)]
pub fn sample_post(root: &Path) -> Result<(Connection, Value)> {
    let db = recordings::open(root)?;
    let clip = json!({"clip_id":"a","title":"原稿","parts":[[1,3]],"lines":[[1,2,"原声"]]});
    db.execute("INSERT INTO batch_jobs(batch,member_id,live_id,plan,revision,created) VALUES('B',7,'42','plan.json',2,1)",[])?;
    db.execute(
        "INSERT INTO candidates VALUES('a','B',7,'42',1,?,'posted')",
        [plan::signature(&clip)?],
    )?;
    db.execute_batch("INSERT INTO render_versions VALUES('v','a','folder');
        INSERT INTO review_seals VALUES('v','7','{}',1);
        INSERT INTO posts(version,uid,member_id,live_id,clip_id,bvid,aid,title,submitted,zone_ok,statement_ok,season_ok,state,public_ok)
        VALUES('v','7',7,'42','a',printf('BV%010d',0),'21','原稿',1,1,1,1,'public',1);")?;
    Ok((
        db,
        json!({"member_id":"7","live_id":"42","revision":2,"clips":[clip]}),
    ))
}

impl domain::Publication {
    // Joined receipts can be missing. NULL never counts as a successful check.
    pub fn read(row: &rusqlite::Row<'_>, posted: bool) -> rusqlite::Result<Self> {
        let flag = |name: &str| row.get::<_, Option<i64>>(name).map(|v| v == Some(1));
        let state: Option<String> = row.get("moderation")?;
        Ok(Self {
            posted,
            pending: state.as_deref() == Some("pending"),
            public: state.as_deref() == Some("public"),
            visible: flag("public_ok")?,
            zone: flag("zone_ok")?,
            declaration: flag("statement_ok")?,
            collection: flag("season_ok")?,
            error: row.get("failed")?,
        })
    }
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

pub fn safe(root: &Path, rel: impl AsRef<Path>) -> Result<PathBuf> {
    let mut path = root.to_path_buf();
    let rel = rel.as_ref();
    ensure!(!rel.as_os_str().is_empty(), "空路径");
    ensure!(
        domain::wire::relative(rel.as_os_str().as_encoded_bytes()),
        "项目路径无效"
    );
    for part in rel.components() {
        ensure!(matches!(part, Component::Normal(_)), "项目路径无效");
        path.push(part);
        match path.symlink_metadata() {
            Ok(m) => ensure!(!m.is_symlink(), "项目路径含链接"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(path)
}
pub fn tool(root: &Path, name: &str) -> Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let path = safe(root, name)?;
    let m = path
        .symlink_metadata()
        .with_context(|| format!("缺少工具 {name}"))?;
    ensure!(
        m.is_file() && m.nlink() == 1 && m.len() > 0 && m.permissions().mode() & 0o111 != 0,
        "工具必须是独立可执行文件 {name}"
    );
    Ok(path)
}
pub fn identity(path: &Path) -> Result<String> {
    Ok(fingerprint(path)?.full)
}
pub fn fingerprint(path: &Path) -> Result<domain::files::Fingerprint> {
    let m = path.symlink_metadata()?;
    domain::files::identity(file_io::metadata(&m)).context("仅接受独立普通文件且需要有效文件时间")
}
pub fn exists(db: &Connection, sql: &str, args: impl Params) -> Result<bool> {
    Ok(db.prepare_cached(sql)?.exists(args)?)
}
// For public CLI rows and the serializable audit record, preserve SQL NULL and column names.
pub fn rows(db: &Connection, sql: &str, args: impl Params) -> Result<Vec<Value>> {
    use rusqlite::types::ValueRef;
    let mut stmt = db.prepare(sql)?;
    let mut records = stmt.query(args)?;
    let mut result = vec![];
    while let Some(row) = records.next()? {
        let mut object = serde_json::Map::new();
        for (i, key) in row.as_ref().column_names().iter().enumerate() {
            let field = match row.get_ref(i)? {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(n) => json!(n),
                ValueRef::Real(f) => json!(f),
                ValueRef::Text(t) => json!(std::str::from_utf8(t)?),
                ValueRef::Blob(_) => bail!("不支持二进制字段"),
            };
            object.insert(key.to_string(), field);
        }
        result.push(Value::Object(object));
    }
    Ok(result)
}
#[derive(Clone, Copy)]
pub struct Job<'a> {
    pub db: &'a Connection,
    pub root: &'a Path,
    pub member: i64,
    pub live: &'a str,
}
pub struct Batch {
    pub id: String,
    pub plan: Option<String>,
    pub revision: i64,
}
impl<'a> Job<'a> {
    pub fn current(self) -> Result<Option<Batch>> {
        Ok(self.db.query_row("SELECT batch,plan,revision FROM batch_jobs WHERE member_id=? AND live_id=? AND closed=0",params![self.member,self.live],|r|Ok(Batch{id:r.get(0)?,plan:r.get(1)?,revision:r.get(2)?})).optional()?)
    }
    pub fn batch(self) -> Result<Batch> {
        self.current()?.context("找不到当前批次")
    }
    pub fn track(self, batch: &str, path: &str, role: &str, version: &str) -> Result<()> {
        let meta = identity(&safe(self.root, path)?)?;
        let key = params![batch, self.member, self.live, path, version, role, meta];
        self.db.execute("INSERT OR IGNORE INTO generated_files(batch,member_id,live_id,path,version,role,identity) VALUES(?,?,?,?,?,?,?)",key)?;
        ensure!(
            exists(
                self.db,
                "SELECT 1 FROM generated_files WHERE batch=? AND member_id=? AND live_id=? AND path=? AND version=? AND role=? AND identity=? AND cleaned=0",
                key
            )?,
            "已登记文件发生变化，拒绝重新认领"
        );
        if matches!(role, "source" | "transcript") {
            self.db.execute(
                "INSERT OR IGNORE INTO dependencies VALUES(?,?,?,?)",
                params![batch, self.member, self.live, path],
            )?;
        }
        Ok(())
    }
}
pub fn begin(db: &Connection, root: &Path, member: i64, lives: &[&str]) -> Result<String> {
    ensure!(!lives.is_empty(), "请提供直播 ID");
    let requested = lives.iter().copied().collect::<HashSet<_>>();
    ensure!(requested.len() == lives.len(), "直播 ID 重复");
    let prior: Option<String> = db
        .query_row(
            "SELECT batch FROM batch_jobs WHERE member_id=? AND live_id=? AND closed=0",
            params![member, lives[0]],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(batch) = prior {
        let mut stmt = db
            .prepare("SELECT live_id FROM batch_jobs WHERE member_id=? AND batch=? AND closed=0")?;
        let current = stmt
            .query_map(params![member, batch], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        ensure!(
            current.len() == lives.len() && current.iter().all(|s| requested.contains(s.as_str())),
            "已有其他批次，先查队列"
        );
        reply::put(json!({"outcome":"reused"}));
        return Ok(batch);
    }
    let batch = Uuid::new_v4().simple().to_string();
    for &live in lives {
        ensure!(
            live.parse::<i64>()
                .is_ok_and(|i| i > 0 && i.to_string() == live),
            "无效的直播 ID"
        );
        ensure!(
            exists(
                db,
                "SELECT 1 FROM recordings WHERE member_id=? AND live_id=? AND edit_status IN ('pending','review','failed')",
                params![member, live]
            )?,
            "请先核对清单、成员和进度"
        );
        db.execute(
            "INSERT INTO batch_jobs(batch,member_id,live_id,created) VALUES(?,?,?,?)",
            params![batch, member, live, now()],
        )
        .context("直播 ID 重复或已有批次，请恢复原进度")?;
        db.execute("INSERT OR IGNORE INTO dependencies SELECT ?,member_id,live_id,source_path FROM recordings WHERE member_id=? AND live_id=? AND source_path IS NOT NULL AND status='downloaded'",params![batch,member,live])?;
    }
    fs::create_dir_all(safe(root, format!(".tmp/cuts/{batch}"))?)?;
    Ok(batch)
}
#[allow(dead_code)]
pub enum Product<'a> {
    Source(&'a str),
    Output { dir: &'a str, version: &'a str },
}
pub fn produced(
    db: &Connection,
    root: &Path,
    member: i64,
    id: i64,
    product: Product,
) -> Result<()> {
    let outer = db
        .is_autocommit()
        .then(|| db.unchecked_transaction())
        .transpose()?;
    let tx = db;
    let live = &id.to_string();
    let job = Job {
        db: tx,
        root,
        member,
        live,
    };
    let Some(batch) = job.current()? else {
        let Product::Source(file) = product else {
            bail!("成片缺少所属批次")
        };
        let rel = format!("Source/{}", component(file)?);
        let sha:String=tx.query_one("SELECT digest FROM recordings JOIN source_revisions USING(member_id,live_id)
            WHERE member_id=? AND live_id=? AND status='downloaded' AND filename=? AND source_path=? AND origin='download'
            AND NOT EXISTS(SELECT 1 FROM manual_sources WHERE live_id=? OR filename=?)",
            params![member,live,file,rel,live,file],|r|r.get(0))?;
        watch::own(job, &sha, "source", &rel, &safe(root, &rel)?, &sha)?;
        if let Some(tx) = outer {
            tx.commit()?;
        }
        return Ok(());
    };
    let batch = &batch.id;
    match product {
        Product::Source(file) => {
            let path = format!("Source/{file}");
            ensure!(
                Path::new(&path).parent() == Some(Path::new("Source"))
                    && exists(
                        tx,
                        "SELECT 1 FROM recordings WHERE member_id=? AND live_id=? AND status='downloaded' AND source_path=? AND filename=? AND NOT EXISTS(SELECT 1 FROM manual_sources WHERE live_id=? OR filename=?) AND NOT EXISTS(SELECT 1 FROM dependencies WHERE batch=? AND member_id=? AND live_id=? AND path=?)",
                        params![
                            member, live, path, file, live, file, batch, member, live, path
                        ]
                    )?,
                "不能认领手工原件或已存在的原片"
            );
            job.track(batch, &path, "source", "")?;
        }
        Product::Output { dir, version } => {
            ensure!(
                exists(
                    tx,
                    "SELECT 1 FROM render_versions JOIN candidates USING(clip_id) WHERE version=? AND batch=? AND member_id=? AND live_id=? AND folder=?",
                    params![version, batch, member, live, dir]
                )?,
                "输出目录与版本不符"
            );
            let path = safe(root, dir)?;
            let proof: Option<(i64, String, String, String)> = tx
                .query_row(
                    "SELECT member_id,live_id,folder,evidence FROM output_receipts WHERE version=?",
                    [version],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()?;
            let Some((owner, source, target, expected)) = proof else {
                bail!("没有本次渲染完成凭据，保留现场，禁止认领")
            };
            ensure!(
                domain::recover_output(
                    true,
                    owner == member && source == *live && target == dir,
                    package_evidence(&path)? == expected,
                    exists(
                        tx,
                        "SELECT 1 FROM cut_progress WHERE version=? AND phase='rendering'",
                        [version]
                    )?
                ),
                "生成物来源、身份或版本不符，保留现场"
            );
            let folder = posting::folder(&path)?;
            for name in ["视频.mp4", "封面.jpg"] {
                let path = folder.join(name);
                job.track(
                    batch,
                    path.strip_prefix(root)?.to_str().context("成片路径无效")?,
                    "output",
                    version,
                )?;
            }
        }
    }
    if let Some(tx) = outer {
        tx.commit()?;
    }
    Ok(())
}

// Resolve every parent relative to an open directory. No symlink traversal.
pub fn parent(root: &Path, path: &Path) -> Result<std::os::fd::OwnedFd> {
    use rustix::fs::{Mode, OFlags, open, openat};
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut fd = open(root, flags, Mode::empty())?;
    for part in path
        .strip_prefix(root)?
        .parent()
        .context("缺少父路径")?
        .components()
    {
        let Component::Normal(s) = part else {
            bail!("越界路径")
        };
        fd = openat(fd, s, flags, Mode::empty())?;
    }
    Ok(fd)
}
pub fn publish_directory(root: &Path, from: &Path, to: &Path) -> Result<()> {
    use rustix::fs::{RenameFlags, renameat_with};
    let src = parent(root, from)?;
    let dst = parent(root, to)?;
    renameat_with(
        &src,
        from.file_name().context("暂存路径异常")?,
        &dst,
        to.file_name().context("目标异常")?,
        RenameFlags::NOREPLACE,
    )?;
    Ok(())
}
pub fn files(folder: &Path) -> Result<Value> {
    let mut evidence = vec![];
    for name in ["视频.mp4", "封面.jpg"] {
        let p = safe(folder, name)?;
        let stamp = identity(&p)?;
        ensure!(p.metadata()?.len() > 0, "生成物为空");
        let sha = digest(&p)?;
        ensure!(stamp == identity(&p)?, "生成物在检查中变化");
        evidence.push(json!([name, stamp, sha]));
    }
    Ok(Value::Array(evidence))
}
pub fn package_evidence(dir: &Path) -> Result<String> {
    let folder = posting::folder(dir)?;
    Ok(json!([folder.strip_prefix(dir)?, files(&folder)?]).to_string())
}
pub fn verify_package(
    job: Job<'_>,
    version: &str,
    dir: &str,
    folder: &Path,
    inputs: &str,
    same_clip: bool,
) -> Result<Value> {
    let Job {
        db, member, live, ..
    } = job;
    let (uid, id, path, receipt, stamp): (i64, String, String, String, String) = db
        .query_row(
            "SELECT member_id,live_id,folder,evidence,digest FROM output_receipts
         JOIN render_cast USING(version) WHERE version=?",
            [version],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .context("缺少完整制作凭据，请 revise 后重新制作")?;
    let evidence = files(folder)?;
    let current = json!([folder.file_name().and_then(|n| n.to_str()), evidence]).to_string();
    if stamp != inputs {
        reply::put(json!({"error":"cast_changed","next":"revise_and_review"}));
    }
    ensure!(
        domain::output_current(
            true,
            uid == member && id == live && dir == path,
            current == receipt,
            stamp == inputs,
            same_clip
        ),
        "制作依据、目录、视频或封面已变化，保留现场，请重新制作并复核"
    );
    hashes(&evidence)
}
pub fn hashes(evidence: &Value) -> Result<Value> {
    let mut hashes = json!({});
    for item in evidence.as_array().context("缺少文件凭据")? {
        hashes[item[0].as_str().context("缺少文件名")?] = item[2].clone();
    }
    ensure!(
        hashes["视频.mp4"].is_string() && hashes["封面.jpg"].is_string(),
        "缺少成片或封面摘要"
    );
    Ok(hashes)
}
// Captured in the private staging directory after codec validation and BEFORE rename.
pub fn complete_render(
    db: &Connection,
    member: i64,
    id: i64,
    p: &cut::Progress,
    staging: &Path,
    stamp: &str,
    pending_scope: Option<&str>,
) -> Result<()> {
    let evidence = package_evidence(staging)?;
    let tx = db.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO render_cast VALUES(?,?)",
        params![p.version(), stamp],
    )?;
    ensure!(db.execute("INSERT INTO output_receipts SELECT version,member_id,live_id,?4,?5 FROM cut_progress WHERE member_id=?1 AND live_id=?2 AND phase='rendering' AND version=?3",
      params![member,id.to_string(),p.version(),p.target(),evidence])?==1,"渲染版本已变化");
    if let Some(scope) = pending_scope {
        // The marker belongs to this exact direct render, never to a serial
        // render of the same candidate, nor to a skipped keyword match.
        let mut next: Value = serde_json::from_str(scope)?;
        next["awaiting_review"] = json!(p.version());
        ensure!(tx.execute("UPDATE direct_scopes SET scope=?1 WHERE member_id=?2 AND live_id=?3 AND scope=?4
            AND batch IN (SELECT batch FROM batch_jobs WHERE member_id=?2 AND live_id=?3 AND closed=0)",
            params![next.to_string(),member,id.to_string(),scope])?==1,"直发授权范围已变，不能记录待复审版本");
    }
    tx.commit()?;
    Ok(())
}
