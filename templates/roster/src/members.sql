CREATE TABLE IF NOT EXISTS member_snapshot (
    singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
    updated_ms INTEGER NOT NULL,
    row_count INTEGER NOT NULL
);

-- source_row 只表示当前快照中的顺序。没有稳定成员 ID 的成员仍保留一行。
CREATE TABLE IF NOT EXISTS members (
    source_row INTEGER PRIMARY KEY,
    profile TEXT NOT NULL CHECK(json_valid(profile)),
    id INTEGER AS (json_extract(profile, '$.id')) UNIQUE,
    owner_name TEXT AS (json_extract(profile, '$.ownerName')) NOT NULL CHECK(trim(owner_name) <> ''),
    group_name TEXT AS (json_extract(profile, '$.groupName')) NOT NULL CHECK(trim(group_name) <> ''),
    team TEXT AS (json_extract(profile, '$.team')),
    group_id INTEGER AS (json_extract(profile, '$.groupId')),
    team_id INTEGER AS (json_extract(profile, '$.teamId')),
    is_in_group INTEGER AS (json_extract(profile, '$.isInGroup')) NOT NULL CHECK(is_in_group IN (0,1)),
    pinyin TEXT AS (json_extract(profile, '$.pinyin')),
    nickname TEXT AS (json_extract(profile, '$.nickname')),
    live_room_id INTEGER AS (json_extract(profile, '$.liveRoomId')),
    server_id INTEGER AS (json_extract(profile, '$.serverId')),
    channel_id INTEGER AS (json_extract(profile, '$.channelId'))
);
CREATE INDEX IF NOT EXISTS members_name ON members(owner_name);
CREATE INDEX IF NOT EXISTS members_team ON members(group_name, team, is_in_group);
