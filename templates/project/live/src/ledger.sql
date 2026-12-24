-- 业务主键始终为成员和场次。媒体摘要仅用于同一待审版本的完整性检查。
CREATE TABLE IF NOT EXISTS settings_migration(legacy INTEGER PRIMARY KEY CHECK(legacy=1));
-- owner 0 is global. Positive owners are stable member IDs.
CREATE TABLE IF NOT EXISTS keyword_rules(
 owner INTEGER NOT NULL CHECK(owner>=0),term TEXT NOT NULL CHECK(length(term)>0),
 rule TEXT NOT NULL CHECK(json_valid(rule) AND json_type(rule)='object'),
 PRIMARY KEY(owner,term));
CREATE TABLE IF NOT EXISTS keyword_reviews(
 member_id INTEGER NOT NULL,live_id TEXT NOT NULL,basis TEXT NOT NULL,
 verdict TEXT NOT NULL CHECK(verdict IN ('related','unrelated','uncertain')),
 topics TEXT NOT NULL CHECK(json_valid(topics) AND json_type(topics)='array'),
 reason TEXT NOT NULL CHECK(length(trim(reason))>0),
 PRIMARY KEY(member_id,live_id,basis));
CREATE TABLE IF NOT EXISTS topic_evidence(
 member_id INTEGER NOT NULL,live_id TEXT NOT NULL,basis TEXT NOT NULL,evidence TEXT NOT NULL,
 PRIMARY KEY(member_id,live_id,basis));
CREATE TABLE IF NOT EXISTS keyword_sources(
 member_id INTEGER NOT NULL,live_id TEXT NOT NULL,source_digest TEXT NOT NULL,cache_key TEXT NOT NULL,
 PRIMARY KEY(member_id,live_id));
CREATE TABLE IF NOT EXISTS member_settings(
 member_id INTEGER PRIMARY KEY CHECK(member_id>0),
 mode TEXT NOT NULL DEFAULT 'serial' CHECK(mode IN ('serial','direct')),
 preferences TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(preferences) AND json_type(preferences)='object'));
CREATE TABLE IF NOT EXISTS member_accounts(
 member_id INTEGER PRIMARY KEY, uid TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS batch_jobs(
 batch TEXT NOT NULL, member_id INTEGER NOT NULL, live_id TEXT NOT NULL,
 plan TEXT, revision INTEGER NOT NULL DEFAULT 0, keep INTEGER NOT NULL DEFAULT 0,
 closed INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL,
 PRIMARY KEY(batch,member_id,live_id));
CREATE UNIQUE INDEX IF NOT EXISTS active_job ON batch_jobs(member_id,live_id) WHERE closed=0;
CREATE TABLE IF NOT EXISTS direct_scopes(
 batch TEXT NOT NULL, member_id INTEGER NOT NULL, live_id TEXT NOT NULL,
 scope TEXT NOT NULL, PRIMARY KEY(batch,member_id,live_id),
 FOREIGN KEY(batch,member_id,live_id) REFERENCES batch_jobs(batch,member_id,live_id));
CREATE TABLE IF NOT EXISTS candidates(
 clip_id TEXT PRIMARY KEY, batch TEXT NOT NULL, member_id INTEGER NOT NULL, live_id TEXT NOT NULL,
 position INTEGER, signature TEXT NOT NULL, state TEXT NOT NULL DEFAULT 'waiting'
 CHECK(state IN ('waiting','posted','skipped','removed')),
 UNIQUE(batch,member_id,live_id,position));
CREATE TABLE IF NOT EXISTS render_versions(
 version TEXT PRIMARY KEY, clip_id TEXT NOT NULL REFERENCES candidates(clip_id), folder TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS review_seals(
 version TEXT PRIMARY KEY REFERENCES render_versions(version), uid TEXT NOT NULL,
 snapshot TEXT NOT NULL, sealed INTEGER NOT NULL);
-- Execution references survive plan cleanup. Do not infer historical observations.
CREATE TABLE IF NOT EXISTS watch_uses(
 clip_id TEXT PRIMARY KEY REFERENCES candidates(clip_id), source_key TEXT NOT NULL,
 version INTEGER NOT NULL, event_id INTEGER NOT NULL, cut_key TEXT NOT NULL,
 book_hash TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS review_titles(
 task TEXT PRIMARY KEY REFERENCES review_origins(task), title TEXT NOT NULL,video_digest TEXT NOT NULL,cover_digest TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS keyword_skips(
 version TEXT PRIMARY KEY REFERENCES render_versions(version), reason TEXT NOT NULL CHECK(json_valid(reason)));
CREATE TABLE IF NOT EXISTS posts(
 version TEXT PRIMARY KEY REFERENCES review_seals(version), uid TEXT NOT NULL,
 member_id INTEGER NOT NULL, live_id TEXT NOT NULL, clip_id TEXT NOT NULL UNIQUE,
 bvid TEXT NOT NULL UNIQUE, aid TEXT, title TEXT NOT NULL, submitted INTEGER NOT NULL,
 zone_ok INTEGER, statement_ok INTEGER, season_ok INTEGER, target TEXT,
 state TEXT NOT NULL DEFAULT 'unknown', description TEXT, reason TEXT,
 last_check INTEGER, error TEXT, public_ok INTEGER NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS posts_owner ON posts(uid, member_id, live_id);
-- 原稿和返修稿各自保留版本、账号、复核记录和回执。
CREATE TABLE IF NOT EXISTS rejection_decisions(
 version TEXT PRIMARY KEY REFERENCES posts(version),
 action TEXT NOT NULL CHECK(action IN ('revise','abandon')),
 replacement TEXT UNIQUE REFERENCES candidates(clip_id));
CREATE TABLE IF NOT EXISTS local_tasks(
 folder TEXT PRIMARY KEY,member_id INTEGER NOT NULL,live_id TEXT NOT NULL,revision TEXT NOT NULL,state TEXT NOT NULL,
 UNIQUE(member_id,live_id,revision));
CREATE TABLE IF NOT EXISTS review_files(
 path TEXT PRIMARY KEY,task TEXT NOT NULL,identity TEXT NOT NULL);
-- A registered file alone cannot establish which clip or title rules produced it.
CREATE TABLE IF NOT EXISTS review_clips(
 task TEXT PRIMARY KEY, member_id INTEGER NOT NULL, live_id TEXT NOT NULL, clip_id TEXT NOT NULL,
 rules TEXT NOT NULL, video_digest TEXT NOT NULL, cover_digest TEXT NOT NULL);
-- Older files without an origin remain available locally, never for an edit.
CREATE TABLE IF NOT EXISTS review_origins(
 task TEXT PRIMARY KEY, batch TEXT NOT NULL, revision INTEGER NOT NULL, position INTEGER NOT NULL,
 clip_id TEXT NOT NULL, signature TEXT NOT NULL, version TEXT, study INTEGER NOT NULL,
 video_digest TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS review_directions(
 task TEXT PRIMARY KEY REFERENCES review_origins(task), rules TEXT NOT NULL,
 board TEXT NOT NULL CHECK(json_valid(board)), notes TEXT CHECK(notes IS NULL OR json_valid(notes)));
-- The initial seal and accepted JSON remain immutable. A later, authorized
-- season addition starts as an intent until the public episode is visible.
CREATE TABLE IF NOT EXISTS edit_bindings(
 bvid TEXT NOT NULL, cid TEXT NOT NULL, target TEXT NOT NULL, episode_id TEXT,
 PRIMARY KEY(bvid,cid));
CREATE TABLE IF NOT EXISTS edit_checks(
 bvid TEXT NOT NULL, receipt TEXT NOT NULL, verified INTEGER NOT NULL CHECK(verified IN (0,1)),
 PRIMARY KEY(bvid,receipt));
-- Only receipts rechecked with creator tags, visibility and episode identity.
CREATE TABLE IF NOT EXISTS edition_proofs(
 bvid TEXT NOT NULL, receipt TEXT NOT NULL, PRIMARY KEY(bvid,receipt),
 FOREIGN KEY(bvid,receipt) REFERENCES edit_checks(bvid,receipt));
CREATE TABLE IF NOT EXISTS local_exports(
 member_id INTEGER NOT NULL, live_id TEXT NOT NULL, folder TEXT NOT NULL,
 created TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP, PRIMARY KEY(member_id,live_id,folder));
CREATE TABLE IF NOT EXISTS generated_files(
 path TEXT NOT NULL, batch TEXT NOT NULL, member_id INTEGER NOT NULL, live_id TEXT NOT NULL,
 version TEXT NOT NULL DEFAULT '', role TEXT NOT NULL, identity TEXT NOT NULL, cleaned INTEGER NOT NULL DEFAULT 0,
 PRIMARY KEY(batch,member_id,live_id,path));
CREATE TABLE IF NOT EXISTS dependencies(
 batch TEXT NOT NULL, member_id INTEGER NOT NULL, live_id TEXT NOT NULL, path TEXT NOT NULL,
 PRIMARY KEY(batch,member_id,live_id,path));
CREATE TABLE IF NOT EXISTS account_queries(uid TEXT PRIMARY KEY, checked INTEGER NOT NULL);

CREATE TABLE IF NOT EXISTS render_cast(
 version TEXT PRIMARY KEY REFERENCES render_versions(version), digest TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS output_receipts(
 version TEXT PRIMARY KEY REFERENCES render_versions(version), member_id INTEGER NOT NULL,
 live_id TEXT NOT NULL, folder TEXT NOT NULL, evidence TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS binding_epochs(member_id INTEGER PRIMARY KEY, epoch INTEGER NOT NULL);
CREATE TRIGGER IF NOT EXISTS account_changed AFTER UPDATE OF uid ON member_accounts
WHEN OLD.uid<>NEW.uid BEGIN
 INSERT INTO binding_epochs VALUES(NEW.member_id,1) ON CONFLICT(member_id) DO UPDATE SET epoch=epoch+1;
END;
CREATE TRIGGER IF NOT EXISTS account_removed AFTER DELETE ON member_accounts BEGIN
 INSERT INTO binding_epochs VALUES(OLD.member_id,1) ON CONFLICT(member_id) DO UPDATE SET epoch=epoch+1;
END;
CREATE TABLE IF NOT EXISTS submission_attempts(
 attempt TEXT PRIMARY KEY,version TEXT NOT NULL REFERENCES review_seals(version),
 uid TEXT NOT NULL,started INTEGER NOT NULL, result TEXT NOT NULL CHECK(result IN ('unknown','recorded','no_post')),
 evidence TEXT, resolved INTEGER);
CREATE TABLE IF NOT EXISTS deletion_intents(
 batch TEXT NOT NULL,path TEXT NOT NULL,identity TEXT NOT NULL,staged TEXT NOT NULL UNIQUE,
 digest TEXT NOT NULL,PRIMARY KEY(batch,path));
CREATE TABLE IF NOT EXISTS redo_history(
 member_id INTEGER NOT NULL,live_id TEXT NOT NULL,prior TEXT NOT NULL,edited_at TEXT,
 reason TEXT NOT NULL,requested INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS uploader_permits(
 attempt TEXT PRIMARY KEY REFERENCES submission_attempts(attempt), request_hash TEXT NOT NULL, consumed INTEGER NOT NULL DEFAULT 0);
CREATE UNIQUE INDEX IF NOT EXISTS active_submission ON submission_attempts(version) WHERE result<>'no_post';
CREATE TABLE IF NOT EXISTS submission_delivery(
 attempt TEXT PRIMARY KEY REFERENCES submission_attempts(attempt),
 stage INTEGER NOT NULL CHECK(stage BETWEEN 0 AND 5), reason TEXT,
 bvid TEXT UNIQUE, aid TEXT, CHECK((stage=5)=(bvid IS NOT NULL)),CHECK(aid IS NULL OR bvid IS NOT NULL));
CREATE TABLE IF NOT EXISTS season_routes(
 member_id INTEGER NOT NULL,uid TEXT NOT NULL,epoch INTEGER NOT NULL,
 season_id TEXT NOT NULL,section_id TEXT NOT NULL,season_title TEXT NOT NULL,section_title TEXT NOT NULL,
 confirmed INTEGER NOT NULL CHECK(confirmed IN (0,1)),checked INTEGER NOT NULL,
 PRIMARY KEY(member_id,uid,epoch,season_id,section_id));
CREATE TABLE IF NOT EXISTS season_tasks(
 bvid TEXT PRIMARY KEY REFERENCES posts(bvid),target TEXT NOT NULL,
 status TEXT NOT NULL CHECK(status IN ('pending','adding','uncertain','verified')), reason TEXT);
-- Never backfill from historical posts. One timer per newly sealed receipt.
CREATE TABLE IF NOT EXISTS season_wakes(
 version TEXT PRIMARY KEY REFERENCES posts(version), bvid TEXT NOT NULL UNIQUE REFERENCES posts(bvid),
 next_at INTEGER NOT NULL CHECK(next_at>0));
CREATE TABLE IF NOT EXISTS season_waivers(
 version TEXT PRIMARY KEY REFERENCES posts(version), bvid TEXT NOT NULL REFERENCES posts(bvid),
 target TEXT NOT NULL, prior_status TEXT NOT NULL, prior_reason TEXT, decided INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS season_waiver_checks(
 version TEXT PRIMARY KEY REFERENCES posts(version),bvid TEXT UNIQUE NOT NULL REFERENCES posts(bvid),
 target TEXT NOT NULL,uid TEXT NOT NULL,epoch INTEGER NOT NULL CHECK(epoch>=0),
 checked INTEGER NOT NULL CHECK(checked>0),missing INTEGER NOT NULL CHECK(missing=1));
CREATE TABLE IF NOT EXISTS query_coverage(uid TEXT NOT NULL,bvid TEXT NOT NULL,checked INTEGER NOT NULL,PRIMARY KEY(uid,bvid));
CREATE TABLE IF NOT EXISTS season_reminders(uid TEXT NOT NULL,member_id INTEGER NOT NULL,batch TEXT NOT NULL,bvid TEXT NOT NULL,PRIMARY KEY(uid,member_id,batch));

CREATE TABLE IF NOT EXISTS source_revisions(
 member_id INTEGER NOT NULL,live_id TEXT NOT NULL,digest TEXT NOT NULL,stamp TEXT NOT NULL,
 origin TEXT NOT NULL CHECK(origin IN ('manual','download','existing')),revision INTEGER NOT NULL,
 PRIMARY KEY(member_id,live_id));
CREATE TABLE IF NOT EXISTS transcripts(
 member_id INTEGER NOT NULL,live_id TEXT NOT NULL,cache_key TEXT NOT NULL,path TEXT NOT NULL,
 digest TEXT NOT NULL,segments INTEGER NOT NULL,complete INTEGER NOT NULL,
 PRIMARY KEY(member_id,live_id,cache_key));
