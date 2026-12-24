-- Independent timeline. No joins to batch, cut, account, permit or post tables.
-- Keep attribution even if a checkpoint row is lost.
CREATE TABLE IF NOT EXISTS watch_owners(
 source_key TEXT PRIMARY KEY,member_id INTEGER NOT NULL,live_id TEXT NOT NULL,revision INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS watch_anchor(
 source_key TEXT PRIMARY KEY,base INTEGER NOT NULL,generation INTEGER NOT NULL,
 state_hash TEXT NOT NULL,receipt TEXT NOT NULL,head TEXT NOT NULL,seal TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS watch_windows(
 source_key TEXT NOT NULL,stamp TEXT NOT NULL,body TEXT NOT NULL,
 PRIMARY KEY(source_key,stamp));
CREATE TABLE IF NOT EXISTS watch_quarantine(
 source_key TEXT NOT NULL,generation INTEGER NOT NULL,kind TEXT NOT NULL,
 body TEXT NOT NULL,created INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS watch_acoustic(
 source TEXT NOT NULL,format TEXT NOT NULL,body TEXT NOT NULL,stamp TEXT NOT NULL,
 PRIMARY KEY(source,format));
CREATE TABLE IF NOT EXISTS watch_delta(
 source_key TEXT NOT NULL,generation INTEGER NOT NULL,prior TEXT NOT NULL,
 page TEXT NOT NULL,stamp TEXT NOT NULL,cursor TEXT NOT NULL,
 PRIMARY KEY(source_key,generation),UNIQUE(source_key,cursor));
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
CREATE INDEX IF NOT EXISTS watch_task_source ON watch_tasks(source_key);
CREATE TABLE IF NOT EXISTS watch_books(
 member_id INTEGER NOT NULL,live_id TEXT NOT NULL,source_key TEXT NOT NULL,
 version INTEGER NOT NULL CHECK(version>0),evidence TEXT NOT NULL,body TEXT NOT NULL CHECK(json_valid(body)),
 body_hash TEXT NOT NULL,created INTEGER NOT NULL,
 PRIMARY KEY(member_id,live_id,source_key,version));
