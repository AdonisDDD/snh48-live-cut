-- Independent timeline. No joins to batch, cut, account, permit or post tables.
CREATE TABLE IF NOT EXISTS watch_files(
 path TEXT PRIMARY KEY,member_id INTEGER NOT NULL,live_id TEXT NOT NULL,source_key TEXT NOT NULL,
 role TEXT NOT NULL CHECK(role IN ('piece','source','transcript')),stable TEXT NOT NULL,digest TEXT NOT NULL,
 quarantine TEXT UNIQUE NOT NULL);
CREATE TABLE IF NOT EXISTS watch_transcripts(
 member_id INTEGER NOT NULL,live_id TEXT NOT NULL,source_digest TEXT NOT NULL,cache_key TEXT NOT NULL,
 PRIMARY KEY(member_id,live_id,source_digest));
CREATE TABLE IF NOT EXISTS watch_tasks(
 member_id INTEGER NOT NULL,live_id TEXT NOT NULL,source_key TEXT NOT NULL,
 revision INTEGER NOT NULL CHECK(revision>0),generation INTEGER NOT NULL CHECK(generation>=0),
 last_input TEXT NOT NULL,state TEXT NOT NULL CHECK(json_valid(state)),
 state_hash TEXT NOT NULL, PRIMARY KEY(member_id,live_id,source_key));
CREATE TABLE IF NOT EXISTS watch_books(
 member_id INTEGER NOT NULL,live_id TEXT NOT NULL,source_key TEXT NOT NULL,
 version INTEGER NOT NULL CHECK(version>0),evidence TEXT NOT NULL,body TEXT NOT NULL CHECK(json_valid(body)),
 body_hash TEXT NOT NULL,created INTEGER NOT NULL,
 PRIMARY KEY(member_id,live_id,source_key,version));
