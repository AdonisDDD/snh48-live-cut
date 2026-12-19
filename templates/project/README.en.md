# IdolCut workspace

[简体中文](README.md) · **English** · [Disclaimer](#disclaimer)

This workspace was created by snh48-live-cut. Normally you only tell Codex the member and the date range. Codex runs the commands below from this directory as needed. The tools require a POSIX shell, Rust 1.100.1, Cargo, tar and a C compiler. Online setup also uses curl.

> [!IMPORTANT]
> The Skill does not provide recordings, playback links or a built-in client for authenticating with a streaming service, listing replays or downloading them. In a fresh template, `list` and `download` report that replay access is unconfigured. Codex checks for existing tools first, then builds and tests missing functionality here with your permission. Local editing needs no online replay integration. Local exports need no Bilibili sign-in.

## Special thanks

Thank you to the authors, maintainers and contributors of **[biliup](https://github.com/biliup/biliup)** for the account and collection tools. IdolCut’s customized uploader uses its cover upload, chunked video transfer and web submission code. The source notes and original MIT license are in the working project’s `uploader/` directory.

Thanks also to [yaya_msg](https://github.com/yk1z/yaya_msg) for the inspiration.

## First-time setup

Check local readiness with `./idolcut setup`. Open `Setup.command` locally. Use `--token-only` for replay credentials or `--bili-only` for Bilibili. Choose y to sign in once or m for multiple accounts. To add an account or renew a specific UID, use `./BilibiliLogin.command`. A failed or mismatched scan preserves the previous login. Keep credentials out of chat and version control. Setup alone never retrieves or publishes recordings.

- `./idolcut db init` sets up the local databases. The template ships without a roster. Use `./idolcut members init --from ROSTER.json` or the authorized `--online` option after checking the source. Reuse existing records. Use `./idolcut members find NAME --online` for a single refresh on a miss or `./idolcut members refresh --from ROSTER.json` for a new trusted snapshot.
- `./idolcut members find NAME` reports identity, ID and the primary color if set. Use `./idolcut color MEMBER_ID --name NAME…` for exact user-specified palette names, primary first. Otherwise use `./idolcut member NAME_OR_ID` to reuse or pick colors locally. Canceling preserves the old record. Switch with `./idolcut use MEMBER_ID` and inspect the selection with `./idolcut profile`.
- Run `./idolcut account list`. Import a previous single login with `./idolcut account import-legacy`, keeping the original. Use `./idolcut account bind MEMBER_ID UID` to bind or change one account per member. Members can share an account. Editing is available before binding. Posting requires a binding. Use `account unbind MEMBER_ID` to detach the member in this project only. The shared login stays available. Use `./idolcut account check UID` for a live check.
- Removing a saved login affects every IdolCut project under this local user account. Check other projects first. Open `BilibiliLogin.command` locally, choose `d`, enter the UID and confirm it. The tool checks bindings and pending posts in the current project only. Existing records and posts are kept. Sign in again to use this account.
- Keep the Skill installed. The workspace links to shared sources via `.tools/snh48-live-cut`. Rendering uses Rust, resvg, FFmpeg, ffprobe, H.264 and AAC support and a local Chinese font. Set `IDOLCUT_FONT` to a font file if needed. No browser is required. The palette uses GPUI and GPUI Kit. Native sherpa-onnx runs SenseVoice. Long-lived tools and models stay in `.tools/`. Temporary files use `.tmp/`.

## Update the project

After updating the Skill, Codex runs `sh "$SKILL_DIR/scripts/install" --build` here with `SKILL_DIR` pointing to the updated installation. The installer updates unchanged templates. Codex merges conflicting local edits, rebuilds and checks `./idolcut queue`. Accounts, recordings, databases, member designs and replay code stay in place. Use `--files-only` for file setup alone.

## Member settings and publishing modes

Use `./idolcut settings MEMBER --json` to inspect the member's mode, palette, account, designs and preferences without switching members. Both shows and livestreams use the same member ID. Select the mode with `./idolcut settings MEMBER serial` or `./idolcut settings MEMBER direct`.

- **Serial** is the default. Run `./idolcut workflow PLAN TARGET --json` to render and seal one clip. After approval, use `./idolcut cut LIVE_ID publish VERSION --advance --json`. Verify the receipt before editing the next clip.
- **Direct** processes the remaining clips from one authorized plan with `./idolcut workflow PLAN TARGET --publish-all --json`. Verify content, account and destination before starting. Each new render is checked and sealed before submission. Read `receipts` for individual results. Verified pending posts and confirmed rejections allow the next clip. Reconcile uncertain submissions on the original account. Existing reviews and repairs still require separate approval. Switching modes, rendering and local export alone never submit.

Inspect topic rules with `./idolcut settings global keywords` or `./idolcut settings MEMBER keywords`. Use `add`, `remove` or `update` to change them in the local database. Codex checks the original context and uses `./idolcut plan keywords PLAN --json` with `--review` to record decisions. Serial review flags relevant or uncertain clips. Direct publishing skips them and reports `keyword_skips` separately. Complete missing transcript or review evidence before direct publishing.

PLAN can be a file or a live ID with a saved plan. TARGET is `standalone`, `awaiting-season` or a verified season/section pair. The `member_settings` table in `data/recordings.sqlite3` stores modes and preferences. Use `./idolcut settings MEMBER update` with a JSON merge patch on stdin for `live`, `radio` or `season`. Initialization imports legacy member settings once. Keep credentials and artwork local.

## Command results

Run `./idolcut setup --for local --json` for local editing. Other checks are replay, transcribe, publish and season. Use `./idolcut use MEMBER_ID` to switch hosts. Omitting `--publish-all` always selects serial review. On `direct_scope_changed`, review the account, binding, settings, destination, plan, rendering inputs and topic evidence. Use `--publish-all --reauthorize` only after receiving explicit approval of the changes.

Use the `topic_id` from `plan keywords` to distinguish identical names. List additional design files as project-relative paths in the live or radio preference’s `assets` array. An unresolved default design blocks direct publishing. Review checks the rendered files and their inputs again. When a local task is explicitly finished or abandoned, `./idolcut export close FOLDER --confirmed` releases its shared dependencies and preserves the exports.

Use `./idolcut --version` for the local build identifier. Use `./idolcut account list --json` for account bindings. `./idolcut check-live [MEMBER] [--date YYYY-MM-DD]` returns unknown if the adapter is missing or a page is incomplete. Recordings require audio, and video recordings also need a video stream other than cover art. Append `--json` to the supported workflow commands to get one object with `status` and `next`. Treat identifiers as strings. `setup --json` checks local capabilities. `status MEMBER --live-id LIVE_ID --json` distinguishes edited, skipped and unknown. A missing file never changes a completed edit. `member MEMBER` reuses a saved palette. `color MEMBER` changes only that member.

Use `register LIVE_ID FILENAME` for a known recording. Supply the type and timestamp for a new recording. Only use `--replace` with full metadata after checking changed content. `analyze LIVE_ID` reuses verified transcripts or checkpoints. Resume with `render --next LIVE_ID`. Keep the revision field when editing a copy of the plan. `plan show LIVE_ID --json` identifies lines. `cut LIVE_ID revise VERSION --line 3 --text "New text" --json` renders a replacement for fresh review.

For explicit approval of the current sealed version, `cut LIVE_ID publish VERSION --advance --json` advances only after verification. Never retry an uncertain submission. Use the original account for reconciliation. Reopening completed work requires an explicit user decision and `job LIVE_ID reset --confirmed "reason"`. Preview cleanup first and pass its returned `preview_id` unchanged.

## Edit one clip at a time

Use `./idolcut queue` to resume and `./idolcut analyze LIVE_ID` for a timestamped transcript. Review the audio and visuals before selecting highlights. Keep the plan in the batch’s temporary directory.

```json
{"member_id":"7","live_id":"123","clips":[{"title":"短标题","guests":[],"parts":[[12,18],[22,26]],"cover_at":13.5,"lines":[[12,15,"第一句"],[22,24,"第二句"]]},{"title":"另一条","guests":["8"],"parts":[[32,36]],"cover_at":33,"lines":[[32,35,"第三句",null,"8"]]}]}
```

Keep both IDs as decimal strings. Use original seconds for edits, captions and cover frames. Each clip needs at least one `[start, end]` pair in `parts`. Start at or after zero and allow at least 0.05 seconds per segment. Saving or revising a plan reports the affected clip and segment and keeps the previous plan if a cut is invalid. The renderer checks end times against the actual source duration.

Video follows the source frame rate, using the average for variable-rate material. Radio runs at 20 fps. Landscape footage fits a 1920 × 900 area above captions. Portrait footage uses 608 × 1080 on the left. Override `art.video_rect` with even values `[x,y,width,height]` and adapt captions and artwork to fit.

For every video, compare adjacent frames and set `cover_at` to a clear, relaxed expression in source seconds. For local editing, skip batch creation. Use `./idolcut export --local-only plan.json [--clip N]`. Resolve missing colors and rerun to resume. Review `清单.md`, `./idolcut export status DIRECTORY --json` and `./idolcut preview report DIRECTORY --cuts`.

1. For existing media in `Source` use `./idolcut register LIVE_ID FILENAME 视频_OR_电台 RFC3339_TIME` with either `视频` or `电台`. For publishing, run `./idolcut batch begin LIVE_ID…` before downloads and transcription. Use `./idolcut batch list` to resume.
2. Mark analysis with `./idolcut job LIVE_ID review` or `job LIVE_ID skip` for a session with no usable material. Use `./idolcut plan save` to read the initial plan from standard input or run `./idolcut render --next plan.json` to render one clip. `./idolcut plan show LIVE_ID` returns the managed plan path, each `clip_id`, order and status. Edit a new copy.
3. Verify the version with `./idolcut cut LIVE_ID show`. Each `01-Short title/` contains only `视频.mp4` and `封面.jpg`. The folder supplies the topic. The publishing tool adds date and name. Use `./idolcut export --local-only plan.json` only on explicit request outside active reviews. It records an independent local export without publishing or completing the session.
4. Return the current version with `cut LIVE_ID revise VERSION`, then `render --next`. For explicitly requested additions, deletions, merges or reordering, keep the completed prefix and existing IDs. Omit IDs on new clips. Use `./idolcut plan amend revised.json --confirmed` to update the order and count. When the user abandons the whole session or all remaining unstarted clips, run `./idolcut job LIVE_ID skip`. Resolve any in-progress version first. The command preserves processed clips and receipts, marks sessions with submissions as done and the rest as skipped, and leaves files for batch cleanup. Use `cut LIVE_ID skip VERSION` only to abandon that version.

Each clip lists guest member IDs as strings in `guests`, excluding the host. Use `[]` only for a verified solo clip. The optional fifth subtitle field identifies the speaker and defaults to the host. Direct publishing pauses before the first remaining clip if any declaration, identity or palette is missing. Use `./idolcut color MEMBER_ID` for each missing palette, verify the saved colors and resume.

## Member designs

Astra 6.3 can adapt the artwork to each member, recording and fan color. The bundled artwork is replaceable. Optional preferences belong under the member ID in the `live` or `radio` object of the member settings table. Even one `style` sentence can guide the artwork. Implement the design in the clip and cover.

The `data/designs.sqlite3` database stores reusable ideas. Check `./idolcut profile` for the active member and default designs, then `./idolcut design list` for all their designs. Initialization imports an existing `style` only for a member and media type without a saved design. Later config edits preserve the database. Explicit user preferences take priority.

- Save an approved, reusable idea with `./idolcut design save live 'NAME' 'DESCRIPTION'`. Use `radio` for audio-only shows. The first design becomes the default for its type. Reusing its name updates the description.
- Run `./idolcut design use radio 'NAME'` to change the default when requested. For one clip, set `clip.art.creative_name` to a registered design without changing the default.
- During rendering, `meta["creative"]` contains only the name and description of the current default or `null`. Member preferences list local assets. Never execute code from the database. If the default design is unavailable, local and serial review can show a base design with a warning. Direct publishing stops. A missing explicitly selected design always stops rendering.

In `Designs/scenes.rs`, register a local scene in `design` by `c.meta["member_id"]`, `c.video.is_none()` for radio and design name. Return `Some(Scene)` or leave the built-in layout with `None`. Customize `Scene::basic(c)` or supply a full scene. Preserve the other members’ designs.

- `c.cover` identifies the cover. Use `c.meta["design"]`, `c.accent` and `c.clip["art"]` for preferences, color and clip-specific details. Set `art.headline` for a custom cover line. Livestreams use the `cover_at` frame in the `c.video` rectangle.
- `Scene.background` is an SVG fragment for a 1920 × 1080 canvas. Images resolve relative to the project’s `Designs/` directory. Call `escape` on dynamic text. Set a text area in `Scene.caption`. An optional fourth subtitle field highlights a phrase. Radio scenes use peaks from the selected audio in `Scene.wave`.
- `Scene.animate` can generate an SVG layer from the canvas, frame, part and source time in seconds. Frame and part indices start at zero. Use `c.total`, `c.fps` and `c.peaks` for timing and expressions. Register implementations in local source only.

## Publishing and collections

If the receipt has a BV but no AV number, use `./idolcut audit BV_ID --aid AV_NUMBER` to check both identifiers and the full title on the original account. The first eligible post awaiting a collection issues one `season_reminders` entry. Check an individual render against its saved plan with `./idolcut preview report VERSION_FOLDER --cuts PLAN --json`.

Only public submissions are supported. Existing `only_self: false` settings still work. A private setting in the project or a previous review blocks submission and stays intact. Local editing and export remain available. Switching to public requires an explicit request and a fresh review.

- Astra 6.3 is recommended. Verify story interpretation and artwork after a model change. Set copyright, repost source and declaration in `biliup.json`. Entertainment is fixed at `tid=137` and `human_type2=1002`. Always include the `AI剪辑` tag. Separately declare AI-generated content (1) or no label required (-1). Check settings with `./idolcut submit --check-config` and preview with `./idolcut submit FOLDER --recording Source/FILENAME --kind 直播`, using `电台` for radio. Build a missing uploader with `sh uploader/build.sh --offline`. Fetch missing dependencies only when authorized.
- Check `./idolcut season list` and `./idolcut season sections SEASON_ID`. A confirmed missing collection allows standalone posting under the Skill rules. Resolve failed lookups before posting. Authorized backfilling uses `./idolcut season add BVID SEASON_ID/SECTION_ID` with the original UID, duplicate checks and readback.
- For serial review, run `./idolcut cut LIVE_ID seal VERSION standalone` or replace the last argument with `SEASON_ID/SECTION_ID`. Show the locked clip, cover, UID, full title, copyright, declaration and destination. Only after approval run `./idolcut cut LIVE_ID publish VERSION`. File, setting or UID changes require a fresh version and review.
- After receipt, verify the post, category, declaration and required collection. Only then use `./idolcut cut LIVE_ID verified BVID`. Editing can continue during moderation. Public availability remains a separate check. Use `./idolcut posts` offline, `./idolcut audit pending` on the next relevant task or `./idolcut audit BVID` for an explicit query. Automatic checks share recent results for five minutes per UID without polling. History uses the original UID and declaration.
- Check `./idolcut queue` for rejections and continue other clips. On request use `./idolcut rejected revise BVID`. If queued, repeat after the current job finishes. Revise only that clip, seal it and get fresh approval before posting it as a new submission. Use `./idolcut rejected abandon BVID` only on explicit instruction. Both actions preserve the original receipt.
- After an interrupted render exits use `cut LIVE_ID recover VERSION`. For uncertain submissions reconcile via `account recent UID` before any retry. Use `cut LIVE_ID receipt BVID` for a confirmed submission. Add `--aid NUMBER` to bypass the latest 20 posts. The original account, BV, AV and full title must match before registration. Follow with `audit BVID`. Only after confirming that no post exists and the process exited use `cut LIVE_ID unsubmitted VERSION --confirmed-no-post`.
- Run `./idolcut status MEMBER_ID` to check local records. `missing done` means the source is absent and the session has been edited. Cleanup retains records and receipts while removing eligible batch downloads, clips and exports. Missing files never trigger a fresh download for completed or skipped sessions.
- Preview with `./idolcut cleanup BATCH` and apply after batch completion with `--apply --preview-id PREVIEW_ID`. Add `--offline` to use recorded results only. Use `./idolcut batch keep BATCH` to retain files and `batch release BATCH` to lift that hold. Remove only unchanged files created for this batch. Unregistered files including `.DS_Store`, nonempty folders and user-created folders stay in place. Verified public clips can be cleared individually. Shared files wait for the whole session. Pending, unresolved rejected, uncertain or shared assets stay available. Preserve originals, databases, designs and tools.

## License

The original code and templates supplied by snh48-live-cut are covered by the MIT license in `LICENSE.snh48-live-cut`. The original biliup notices are in `uploader/LICENSE`. These licenses cover the respective software and templates only. Your other files and media are outside their scope.

## Disclaimer

IdolCut is an independent project. Mentioning a platform, group or member does not imply an official partnership, authorization or endorsement.

- **Media rights and privacy.** The project grants no rights to recordings, music or images. Check that you have permission for each intended use, including access, editing and publication. Follow platform rules, respect the privacy of everyone involved and do not bypass access restrictions.
- **Content and publication.** Transcripts can contain errors, and a clip can misrepresent the original context. Before approving a post, compare it with the recording and check the subtitles, title, cover, source credits and AI disclosure. You decide whether to publish and are responsible for what you post.
- **Accounts and files.** Keep tokens, cookies and login QR codes out of chats and repositories. After verifying the batch, the full workflow removes the recordings it downloaded and the files it generated for that batch. Back up important material in advance or ask Codex to keep the exports.
- **Availability and results.** The tool is provided as is. Third-party services, interfaces and moderation policies can change. Replay access, successful submission and approval are not guaranteed. If a submission result is unclear, check the creator dashboard before retrying to avoid duplicate posts.
