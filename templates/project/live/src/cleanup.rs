use super::*;
use ledger::{Job, exists, identity, safe};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    collections::{BTreeSet, HashMap},
    os::unix::fs::MetadataExt,
    path::PathBuf,
};

struct File {
    path: String,
    version: String,
    role: String,
    identity: String,
}
struct Decision {
    next: Option<String>,
    settled: bool,
    posted: bool,
}
fn decisions(job: Job, batch: &str) -> Result<HashMap<String, Decision>> {
    let current: BTreeSet<String> = ledger::rows(job.db,
        "SELECT p.* FROM candidates c JOIN posts p USING(clip_id) WHERE c.batch=? AND c.member_id=? AND c.live_id=?",
        params![batch,job.member,job.live])?.into_iter()
        .filter(|p| audit::edit_state(job.db,job.root,p).1)
        .map(|p| p["version"].as_str().context("缺少稿件版本").map(str::to_owned))
        .collect::<Result<_>>()?;
    let mut stmt = job.db.prepare(
        "SELECT c.clip_id,c.state,d.action,d.replacement,p.zone_ok,p.statement_ok,p.season_ok,
         p.state AS moderation,p.public_ok,p.error IS NOT NULL AS failed,p.version AS post_version
         FROM candidates c LEFT JOIN posts p USING(clip_id)
         LEFT JOIN rejection_decisions d ON d.version=p.version
         WHERE c.batch=? AND c.member_id=? AND c.live_id=?",
    )?;
    let rows = stmt.query_map(params![batch, job.member, job.live], |r| {
        let id: String = r.get("clip_id")?;
        let state: String = r.get("state")?;
        let posted = state == "posted";
        let rejected = r.get::<_, Option<String>>("moderation")?.as_deref() == Some("rejected");
        let action = r.get::<_, Option<String>>("action")?;
        let next: Option<String> = r.get("replacement")?;
        let version: Option<String> = r.get("post_version")?;
        let input = domain::ReleaseInput {
            discarded: matches!(state.as_str(), "skipped" | "removed"),
            has_post: version.is_some(),
            rejected,
            decision: action.is_some(),
            abandoned: action.as_deref() == Some("abandon"),
            replacement: next.is_some(),
            current: version.as_ref().is_none_or(|v| current.contains(v)),
        };
        let (follow, settled) = domain::release_node(domain::Publication::read(r, posted)?, input);
        Ok((
            id,
            Decision {
                next: if follow { next } else { None },
                posted,
                settled,
            },
        ))
    })?;
    let mut items = rows.collect::<rusqlite::Result<Vec<(String, Decision)>>>()?;
    let positions: HashMap<&str, usize> = items
        .iter()
        .enumerate()
        .map(|(i, (id, _))| (id.as_str(), i))
        .collect();
    let graph = items
        .iter()
        .map(|(_, d)| {
            (
                d.settled,
                d.next
                    .as_deref()
                    .map(|id| positions.get(id).copied().unwrap_or(items.len())),
            )
        })
        .collect::<Vec<_>>();
    for (i, (_, d)) in items.iter_mut().enumerate() {
        d.settled = domain::release_chain(&graph, i);
    }
    Ok(items.into_iter().collect())
}
#[test]
fn stale_initial_flags_cannot_release_a_clip_with_missing_edit_evidence() -> Result<()> {
    let d = tempfile::tempdir()?;
    let (db, _) = ledger::sample_post(d.path())?;
    let job = Job {
        db: &db,
        root: d.path(),
        member: 7,
        live: "42",
    };
    assert!(decisions(job, "B")?["a"].settled);
    db.execute(
        "INSERT INTO edit_checks SELECT bvid,'missing',0 FROM posts",
        [],
    )?;
    assert!(!decisions(job, "B")?["a"].settled);
    db.execute("UPDATE edit_checks SET verified=1", [])?;
    assert!(!decisions(job, "B")?["a"].settled);
    Ok(())
}

use domain::Retention;
fn remove(
    job: Job,
    batch: &str,
    f: &File,
    all: &HashMap<String, Decision>,
    policy: &Retention,
    apply: bool,
) -> Result<()> {
    let Job {
        db,
        root,
        member,
        live,
    } = job;
    let path = Path::new(&f.path);
    let name = path
        .file_name()
        .and_then(|v| v.to_str())
        .context("路径异常")?;
    let shared = exists(
        db,
        "SELECT 1 FROM dependencies JOIN batch_jobs USING(batch,member_id,live_id) WHERE path=? AND closed=0 AND (batch<>? OR member_id<>? OR live_id<>?)",
        params![f.path, batch, member, live],
    )?;
    let settled = if f.role == "output" {
        let (id, folder): (String, String) = db.query_row(
            "SELECT clip_id,folder FROM render_versions WHERE version=?",
            [&f.version],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        path.parent().and_then(Path::parent) == Some(Path::new(&folder))
            && all.get(&id).is_some_and(|v| v.settled)
    } else {
        all.values().all(|v| v.settled)
    };
    let owned = match f.role.as_str() {
        "source" => {
            path.parent() == Some(Path::new("Source"))
                && !exists(
                    db,
                    "SELECT 1 FROM manual_sources WHERE live_id=? OR filename=? UNION ALL SELECT 1 FROM recordings WHERE (live_id<>? AND (filename=? OR source_path=?)) OR (live_id=? AND source_path IS NOT NULL AND source_path<>?)",
                    params![live, name, live, name, f.path, live, f.path],
                )?
        }
        "transcript" => {
            f.path == format!(".tmp/{member}-{live}.jsonl")
                || (path.parent() == Some(Path::new(".tmp"))
                    && exists(
                        db,
                        "SELECT 1 FROM transcripts WHERE member_id=? AND live_id=? AND path=?",
                        params![member, live, f.path],
                    )?)
        }
        "plan" => path.parent() == Some(&Path::new(".tmp/cuts").join(batch)),
        "output" => {
            path.starts_with(format!("Export/{member}")) && matches!(name, "视频.mp4" | "封面.jpg")
        }
        _ => false,
    };
    let path = safe(root, path)?;
    let present = path.try_exists()?;
    // A second directory entry makes this user's shared file ineligible. Keep
    // the strict identity check for every file that can actually be removed.
    let linked = present && path.symlink_metadata()?.nlink() > 1;
    let mut local_dependency = false;
    if matches!(f.role.as_str(), "source" | "transcript") {
        local_dependency = watch::protecting(job)?;
        for t in ledger::rows(
            db,
            "SELECT state FROM local_tasks WHERE member_id=? AND live_id=?",
            params![member, live],
        )? {
            let state: Value = serde_json::from_str(t["state"].as_str().context("本地任务异常")?)?;
            for row in state["items"].as_array().context("缺少本地任务条目")? {
                local_dependency |= domain::dependency(
                    state["closed"] == true,
                    row["status"] == "done",
                    row["reviewed"] == true,
                );
            }
        }
    }
    let shared = shared || linked || local_dependency;
    let unchanged = !present || (!linked && identity(&path)? == f.identity);
    let ready = |apply| domain::removable(policy, settled, owned, shared, unchanged, apply);
    reply::append(
        "files",
        json!({"live_id":live,"path":f.path,"role":f.role,"eligible":ready(true),"shared":shared,"unchanged":unchanged,"present":present,"settled":settled}),
    );
    if !ready(apply) {
        println!(
            "{} {}",
            if ready(true) {
                "可清理"
            } else if linked {
                "保留，文件有硬链接"
            } else if !unchanged {
                "保留，文件已替换或修改"
            } else {
                "保留"
            },
            f.path
        );
        return Ok(());
    }
    remove_checked(job, batch, f, &path, present)?;
    let tx = db.unchecked_transaction()?;
    ensure!(!path.try_exists()?, "清理后文件仍存在");
    db.execute("UPDATE generated_files SET cleaned=1 WHERE batch=? AND member_id=? AND live_id=? AND path=?",params![batch,member,live,f.path])?;
    if f.role == "source" {
        db.execute("UPDATE recordings SET status='missing',source_path=NULL WHERE live_id=? AND member_id=? AND source_path=?",params![live,member,f.path])?;
    }
    if f.role == "plan"
        && let Some(dir) = path.parent()
    {
        let _ = fs::remove_dir(dir);
    }
    db.execute(
        "DELETE FROM deletion_intents WHERE batch=? AND path=?",
        params![batch, f.path],
    )?;
    tx.commit()?;
    reply::append("removed", json!(f.path));
    println!("已清理 {}", f.path);
    Ok(())
}
fn prune(job: Job, batch: &str, output: &str) -> Result<bool> {
    let dir = safe(job.root, output)?;
    if !dir.try_exists()? {
        return Ok(true);
    }
    let mut folders = BTreeSet::new();
    let mut query=job.db.prepare("SELECT path FROM generated_files WHERE batch=? AND member_id=? AND live_id=? AND role='output' AND cleaned=1")?;
    for row in query.query_map(params![batch, job.member, job.live], |r| {
        r.get::<_, String>(0)
    })? {
        let path = PathBuf::from(row?);
        if path.ancestors().nth(3) == Some(Path::new(output))
            && Path::new(output).parent() == Some(Path::new(&format!("Export/{}", job.member)))
        {
            folders.extend(path.ancestors().skip(1).take(3).map(Path::to_owned));
        }
    }
    for rel in folders.into_iter().rev() {
        let folder = safe(job.root, rel)?;
        if !folder.try_exists()? {
            continue;
        }
        // Only prune empty directories. Untracked entries, including Finder metadata,
        // never belong to the deletion preview.
        let _ = fs::remove_dir(folder);
    }
    Ok(!dir.try_exists()?)
}
pub fn run(db: &Connection, root: &Path, batch: &str, apply: bool) -> Result<usize> {
    let mut errors = 0;
    let mut stmt=db.prepare("SELECT j.member_id,j.live_id,j.keep,r.edit_status,r.output_dir,EXISTS(SELECT 1 FROM cut_progress WHERE member_id=j.member_id AND live_id=j.live_id) FROM batch_jobs j LEFT JOIN recordings r USING(member_id,live_id) WHERE batch=? AND closed=0")?;
    let jobs = stmt
        .query_map([batch], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, bool>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, bool>(5)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let finished = jobs
        .iter()
        .all(|j| matches!(j.3.as_str(), "done" | "skipped"));
    for (member, live, keep, state, dir, active) in jobs {
        let live = &live;
        let job = Job {
            db,
            root,
            member,
            live,
        };
        let key = params![batch, member, live];
        let all = decisions(job, batch)?;
        let policy = Retention {
            finished: finished && (state != "done" || all.values().any(|c| c.posted)),
            active,
            keep,
        };
        if !policy.finished || policy.active || policy.keep {
            println!("保留场次 {live}，有保留要求或批次进度未结");
            continue;
        }
        let mut stmt=db.prepare("SELECT path,version,role,identity FROM generated_files WHERE batch=? AND member_id=? AND live_id=? AND cleaned=0")?;
        let files = stmt
            .query_map(key, |r| {
                Ok(File {
                    path: r.get(0)?,
                    version: r.get(1)?,
                    role: r.get(2)?,
                    identity: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for f in files {
            if let Err(error) = remove(job, batch, &f, &all, &policy, apply) {
                reply::append("retained", json!(f.path));
                errors += 1;
                println!("保留，待核实 {} {error}", f.path)
            }
        }
        if !apply
            || !all.values().all(|v| v.settled)
            || exists(
                db,
                "SELECT 1 FROM generated_files WHERE batch=? AND member_id=? AND live_id=? AND cleaned=0",
                key,
            )?
        {
            continue;
        }
        if let Some(dir) = dir
            && !prune(job, batch, &dir).unwrap_or(false)
        {
            println!("保留成片目录，仍有其他文件或目录 {dir}");
            continue;
        }
        let tx = db.unchecked_transaction()?;
        db.execute(
            "UPDATE recordings SET output_dir=NULL WHERE member_id=? AND live_id=?",
            params![member, live],
        )?;
        db.execute(
            "UPDATE batch_jobs SET closed=1,plan=NULL WHERE batch=? AND member_id=? AND live_id=?",
            key,
        )?;
        tx.commit()?;
    }
    Ok(errors)
}

// Journal persists before a reversible no-clobber move. If interrupted, the next
// pass verifies the exact inode and digest in quarantine before completing.
fn remove_checked(job: Job, batch: &str, f: &File, path: &Path, present: bool) -> Result<()> {
    use rustix::fs::{AtFlags, RenameFlags, renameat_with, unlinkat};
    let db = job.db;
    let root = job.root;
    let prior: Option<(String, String, String)> = db
        .query_row(
            "SELECT staged,digest,identity FROM deletion_intents WHERE batch=? AND path=?",
            params![batch, f.path],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let (stage, sha) = if let Some((tmp, sha, stamp)) = prior {
        ensure!(stamp == f.identity, "清理记录冲突");
        (tmp, sha)
    } else if present {
        let tmp = format!(".tmp/delete-{}", Uuid::new_v4());
        let sha = ledger::digest(path)?;
        ensure!(identity(path)? == f.identity, "待清理文件已变化");
        db.execute(
            "INSERT INTO deletion_intents VALUES(?,?,?,?,?)",
            params![batch, f.path, f.identity, tmp, sha],
        )?;
        (tmp, sha)
    } else {
        return Ok(());
    };
    ensure!(
        stage.starts_with(".tmp/delete-") && Path::new(&stage).components().count() == 2,
        "隔离路径无效"
    );
    let staging = safe(root, &stage)?;
    let dest = ledger::parent(root, &staging)?;
    let name = staging.file_name().context("隔离路径缺失")?;
    let action = domain::files::recover(
        present,
        staging.try_exists()?,
        present && identity(path)? == f.identity,
    )
    .context("原件或隔离位置已变化")?;
    if matches!(action, domain::files::Action::Done) {
        return Ok(());
    }
    if matches!(action, domain::files::Action::Stage) {
        let parent = ledger::parent(root, path)?;
        ensure!(
            identity(path)? == f.identity && !staging.try_exists()?,
            "原件或隔离位置已变化"
        );
        renameat_with(
            &parent,
            path.file_name().context("文件名无效")?,
            &dest,
            name,
            RenameFlags::NOREPLACE,
        )?;
    }
    if staging.try_exists()? {
        // rename may change ctime. Device, inode, length, mtime and bytes must match.
        let stamp = ledger::fingerprint(&staging)?;
        ensure!(
            domain::files::unlink(
                f.identity.rsplit_once(':').map(|t| t.0),
                &stamp,
                &sha,
                &ledger::digest(&staging)?,
                &identity(&staging)?,
                path.try_exists()?
            ),
            "隔离文件身份异常，原样保留 {stage}"
        );
        unlinkat(&dest, name, AtFlags::empty())?;
    }
    Ok(())
}

pub fn preview_id(db: &Connection, root: &Path, member: i64, batch: &str) -> Result<String> {
    let owner: i64 = db
        .query_row(
            "SELECT member_id FROM batch_jobs WHERE batch=? LIMIT 1",
            [batch],
            |r| r.get(0),
        )
        .context("没有该批次")?;
    let foreign = exists(
        db,
        "SELECT 1 FROM batch_jobs WHERE batch=? AND member_id<>?",
        params![batch, member],
    )?;
    ensure!(
        domain::cleanup_scope(member, owner, foreign),
        "批次不属于当前成员"
    );
    let mut state = vec![json!([member, batch])];
    for p in ledger::rows(
        db,
        "SELECT p.* FROM candidates c JOIN posts p USING(clip_id) WHERE c.batch=? ORDER BY p.bvid",
        [batch],
    )? {
        state.push(json!([
            p["bvid"],
            p["target"],
            audit::edit_state(db, root, &p)
        ]));
    }
    for sql in [
        "SELECT e.* FROM edit_checks e JOIN posts p USING(bvid) JOIN candidates c USING(clip_id) WHERE c.batch=? ORDER BY e.bvid,e.receipt",
        "SELECT e.* FROM edition_proofs e JOIN posts p USING(bvid) JOIN candidates c USING(clip_id) WHERE c.batch=? ORDER BY e.bvid,e.receipt",
        "SELECT e.* FROM edit_bindings e JOIN posts p USING(bvid) JOIN candidates c USING(clip_id) WHERE c.batch=? ORDER BY e.bvid,e.cid",
        "SELECT b.*,r.edit_status,r.output_dir,r.source_path,p.phase FROM batch_jobs b JOIN recordings r USING(member_id,live_id) LEFT JOIN cut_progress p USING(member_id,live_id) WHERE b.batch=? ORDER BY b.live_id",
        "SELECT c.clip_id,c.state,p.version,p.public_ok,p.zone_ok,p.season_ok,p.statement_ok,p.error,p.state AS moderation,d.action,d.replacement FROM candidates c LEFT JOIN posts p USING(clip_id) LEFT JOIN rejection_decisions d ON d.version=p.version WHERE c.batch=? ORDER BY c.clip_id",
        "SELECT d.* FROM dependencies d JOIN batch_jobs j USING(batch,live_id,member_id) WHERE j.closed=0 AND d.path IN (SELECT path FROM generated_files WHERE batch=?) ORDER BY d.batch,d.live_id,d.path",
        "SELECT m.* FROM manual_sources m WHERE m.live_id IN (SELECT live_id FROM batch_jobs WHERE batch=?) ORDER BY m.live_id",
        "SELECT t.* FROM local_tasks t JOIN batch_jobs j USING(member_id,live_id) WHERE j.batch=? ORDER BY t.folder",
        "SELECT w.source_key,w.generation,w.state_hash FROM watch_tasks w JOIN batch_jobs j USING(member_id,live_id) WHERE j.batch=? ORDER BY w.source_key",
        "SELECT w.* FROM season_waivers w JOIN posts p USING(version,bvid) JOIN candidates c USING(clip_id) WHERE c.batch=? ORDER BY w.version",
        "SELECT w.* FROM season_wakes w JOIN posts p USING(version,bvid) JOIN candidates c USING(clip_id) WHERE c.batch=? ORDER BY w.version",
        "SELECT t.* FROM season_tasks t JOIN posts p USING(bvid) JOIN candidates c USING(clip_id) WHERE c.batch=? ORDER BY t.bvid",
        "SELECT * FROM deletion_intents WHERE batch=? ORDER BY path",
        "SELECT t.* FROM transcripts t JOIN batch_jobs j USING(member_id,live_id) WHERE j.batch=? ORDER BY t.path",
        "SELECT live_id,filename,source_path FROM recordings WHERE filename IN (SELECT substr(path,8) FROM generated_files WHERE batch=?1 AND role='source') OR source_path IN (SELECT path FROM generated_files WHERE batch=?1) ORDER BY live_id",
        "SELECT v.version,v.folder,c.clip_id FROM render_versions v JOIN candidates c USING(clip_id) WHERE c.batch=? ORDER BY v.version",
    ] {
        state.push(json!(ledger::rows(db, sql, [batch])?));
    }
    for mut f in ledger::rows(
        db,
        "SELECT * FROM generated_files WHERE batch=? AND cleaned=0 ORDER BY path",
        [batch],
    )? {
        let rel = f["path"].as_str().context("清理路径异常")?;
        f["observed"] = json!(safe(root, rel).and_then(|v| identity(&v)).ok());
        state.push(f);
    }
    Ok(integrity::hash(&serde_json::to_vec(&state)?))
}
