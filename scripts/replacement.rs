//! The original post and review seal stay immutable. A later edit is evidenced
//! by a separate plan, upload receipt and platform response. Compare CIDs, never
//! timestamps or directory order, when the same BV has been edited repeatedly.
use crate::{domain, integrity};
use domain::EditResponse;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Error, Result},
    os::unix::fs::MetadataExt,
    path::Path,
};

pub fn moderation(a: &Value) -> domain::boundary::Moderation {
    domain::edition::status(a[domain::edition::state_key()].as_str().unwrap_or_default())
}

pub fn cover(v: &Value) -> &str {
    v.as_str()
        .unwrap_or("")
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .rsplit('/')
        .next()
        .unwrap_or("")
}

fn read(path: &Path) -> Result<Vec<u8>> {
    let m = path.symlink_metadata()?;
    if !m.is_file() || m.nlink() != 1 || m.len() > 4 * 1024 * 1024 {
        return Err(Error::other("换片回执文件异常"));
    }
    fs::read(path)
}

fn digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

#[derive(Debug)]
pub struct Receipt {
    pub data: Value,
    pub stamp: String,
    pub verified: bool,
}
impl std::ops::Deref for Receipt {
    type Target = Value;
    fn deref(&self) -> &Value {
        &self.data
    }
}

// Only a full public reconciliation may inspect a tip without a response.
// Its observation is kept in SQLite, never written as a fake platform code.
pub fn latest(
    db: &rusqlite::Connection,
    dir: &Path,
    bv: &str,
    uid: &str,
    aid: u64,
    reconcile: bool,
) -> Result<Option<Receipt>> {
    if !dir.symlink_metadata()?.is_dir() {
        return Err(Error::other("换片记录目录异常"));
    }
    let prefix = format!("replace-{bv}-");
    let mut edits = BTreeMap::new();
    let mut edges = Vec::new();
    let mut receipts = Vec::new();
    let mut incoming = BTreeSet::new();
    let mut known = BTreeMap::new();
    if db.table_exists(None, "edit_checks").map_err(Error::other)? {
        let mut stmt = db
            .prepare("SELECT receipt,verified FROM edit_checks WHERE bvid=?")
            .map_err(Error::other)?;
        for row in stmt
            .query_map([bv], |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?)))
            .map_err(Error::other)?
        {
            let (stamp, verified) = row.map_err(Error::other)?;
            known.insert(stamp, verified);
        }
    }
    for entry in fs::read_dir(dir)? {
        let file = entry?.path();
        let Some(name) = file
            .file_name()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_prefix(&prefix))
        else {
            continue;
        };
        if let Some(stem) = name.strip_suffix(".status")
            && stem.contains('-')
            && !file.with_extension("json").try_exists()?
        {
            return Err(Error::other("换片状态缺少对应方案，禁止重试"));
        }
        let Some(name) = name.strip_suffix(".json") else {
            continue;
        };
        // Unversioned historical snapshots cannot authorize a title change.
        let Some((from, hash)) = name.split_once('-') else {
            continue;
        };
        let invalid = || Error::other("换片记录不一致，须核对原稿和回执");
        let old = from.parse::<u64>().map_err(|_| invalid())?;
        if old == 0 || !digest(hash) {
            return Err(invalid());
        }
        let raw = read(&file)?;
        let stamp = integrity::hash(&raw);
        // Pre-upgrade verification is evidence for historical edges only.
        let accepted = known.remove(&stamp).unwrap_or(false);
        let edition = accepted
            && db
                .table_exists(None, "edition_proofs")
                .map_err(Error::other)?
            && db
                .prepare("SELECT 1 FROM edition_proofs WHERE bvid=? AND receipt=?")
                .and_then(|mut q| q.exists(rusqlite::params![bv, stamp]))
                .map_err(Error::other)?;
        let code = match read(&file.with_extension("status")) {
            Ok(status) => std::str::from_utf8(&status)
                .ok()
                .and_then(|s| s.trim().parse::<i64>().ok()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        match domain::edit_response(code, accepted, reconcile) {
            EditResponse::Conflict => return Err(invalid()),
            EditResponse::Ignore => continue,
            EditResponse::Block => {
                return Err(Error::other(
                    "换片结果不明，请用 audit BV号 核实新 CID，禁止重试",
                ));
            }
            EditResponse::Inspect | EditResponse::Use => (),
        };
        let receipt: Value = serde_json::from_slice(&raw).map_err(|_| invalid())?;
        let mut plan = receipt.clone();
        let fields = plan.as_object_mut().ok_or_else(invalid)?;
        for k in ["uploaded", "new_cid", "new_cover"] {
            fields.remove(k);
        }
        let new = receipt["new_cid"].as_u64().ok_or_else(invalid)?;
        if new == 0
            || old == new
            || receipt["cid"] != old
            || receipt["uploaded"]["cid"] != new
            || receipt["uid"] != uid
            || receipt["bv"] != bv
            || aid == 0
            || receipt["aid"] != aid
            || receipt["edit"]["aid"] != aid
            || receipt["parts"] != 1
            || !receipt["edit"]["title"]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty())
            || cover(&receipt["new_cover"]).is_empty()
            || !digest(receipt["video_hash"].as_str().unwrap_or(""))
            || integrity::hash(&serde_json::to_vec(&plan)?) != hash
            || (receipt["video_only"] == true
                && (receipt["title"] != receipt["edit"]["title"]
                    || receipt["cover"] != receipt["new_cover"]
                    || cover(&receipt["edit"]["cover"]) != receipt["cover"]))
            || !incoming.insert(new)
            || edits.insert(old, edges.len()).is_some()
        {
            return Err(invalid());
        }
        edges.push(domain::journal::Evidence {
            from: old,
            to: new,
            code,
            accepted,
            edition,
        });
        receipts.push((receipt, stamp));
    }
    if !known.is_empty() {
        return Err(Error::other("已登记的换片回执缺失或内容改变"));
    }
    if edits.is_empty() {
        return Ok(None);
    }
    let conflict = || Error::other("换片记录断开或存在分支，须核对原稿");
    let mut order = Vec::with_capacity(edges.len());
    let mut rank = vec![0; edges.len()];
    let mut id = *edits
        .keys()
        .find(|k| !incoming.contains(*k))
        .ok_or_else(conflict)?;
    while let Some(index) = edits.remove(&id) {
        rank[index] = order.len();
        order.push(index);
        id = edges[index].to;
    }
    let (index, verified) =
        domain::journal::tip(&edges, &order, &rank, reconcile).ok_or_else(conflict)?;
    let (data, stamp) = receipts.swap_remove(index);
    Ok(Some(Receipt {
        data,
        stamp,
        verified,
    }))
}
