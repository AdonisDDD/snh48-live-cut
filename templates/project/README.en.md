# IdolCut workspace

[简体中文](README.md) · **English** · [Disclaimer](#disclaimer)

This workspace was created by snh48-live-cut. Normally you only tell Codex the member and the date range. Codex runs the commands below from this directory as needed. The tools require a POSIX shell, Rust with 2024 edition and let-chain support, Cargo, a C compiler and Python 3. Online setup also uses curl.

> [!IMPORTANT]
> The Skill does not provide recordings, playback links or a built-in client for authenticating with a streaming service, listing replays or downloading them. In a fresh template, `list` and `download` report that replay access is unconfigured. Codex checks for existing tools first, then builds and tests missing functionality here with your permission. Local editing needs no online replay integration. Local exports need no Bilibili sign-in.

## Special thanks

Thank you to the authors, maintainers and contributors of **[biliup](https://github.com/biliup/biliup)** for the account and collection tools. IdolCut’s customized uploader uses its cover upload, chunked video transfer and web submission code. The source notes and original MIT license are in the working project’s `uploader/` directory.

Thanks also to [yaya_msg](https://github.com/yk1z/yaya_msg) for the inspiration.

## First-time setup

> **For the agent** — Check Git ignore rules before writing local data. For existing projects use the Skill’s `init_project.py --protect-git` and flag tracked private files. After installation, run `./idolcut setup`, provide a clickable link to [首次配置.command](首次配置.command) and request all missing inputs together. Save and recheck the answers. Respect deferrals, reuse prior settings and never ask for credentials or QR codes in chat.

1. Run `./首次配置.command` in your own terminal. Enter your livestream token at the hidden prompt. Enter `y` for Bilibili sign-in, choose the QR option and confirm in the mobile app. Press Enter to defer a step. The script preserves existing nonempty files. Use `--token-only` or `--bili-only` for one step.
2. Reply with member names and fan colors, whether the video is original or a repost, the source for a repost, and the applicable AI declaration. Codex resolves the member, saves settings and checks them offline. You can defer undecided settings. There is no need to choose a visual template or create a collection in advance. Review each clip before publication.

## Setup and checks for Codex

- Run `./idolcut --help` for available commands. Use `./idolcut members init` with the source selected in the Skill’s roster guide. Reuse an existing roster or import a local snapshot, the public roster or a user-selected local Yaya cache. After verifying the source and obtaining network permission, `./idolcut members find NAME --online` refreshes the roster once only if the name is missing. To use a trusted full snapshot, run `./idolcut members refresh --from roster.json`. Select the member with `./idolcut member NAME '#RRGGBB'` and check `./idolcut profile`. Store optional settings by member ID in `Config/member.json`.
- For online replays, follow `references/replay.md` in the Skill to implement missing commands in this project. Store the user’s own token locally in `Config/livetoken.config`, accessible only to the owner. For an identified local recording, use a file in `Source/` and run `./idolcut register LIVE_ID FILENAME 视频 START_TIME`. Replace `视频` with `电台` for audio-only shows. Use a verified ID and an RFC 3339 start time with a time zone. Keep the user’s originals.
- For editing, use `.tmp/venv/bin/python3` or set `IDOLCUT_PYTHON` to the absolute path of an interpreter with NumPy, sherpa-onnx and Pillow. Install FFmpeg with libx264 and AAC, plus ffprobe. Set `IDOLCUT_FONT` to a Chinese font if needed. Keep the model at `.tmp/model.int8.onnx` and vocabulary at `.tmp/tokens.txt`.
- Run `./idolcut db init` offline to initialize fan colors, saved designs and recording progress. A valid roster also enables member database initialization. Repeat runs preserve existing records.
- Run `./idolcut setup` to inspect local files, the selected member, fan color and submission defaults. Use `python3 -B submit.py --check-config` for publishing settings only. Check only relevant prerequisites for partial tasks. File checks cannot establish whether a login is still valid.

## Edit one clip at a time

Use `./idolcut queue` to resume and `./idolcut analyze LIVE_ID` for a timestamped transcript. Review the audio and visuals before selecting highlights. Keep the plan in the batch’s temporary directory.

```json
{"member_id":"7","live_id":"123","clips":[{"title":"短标题","parts":[[12,18],[22,26]],"cover_at":13.5,"lines":[[12,15,"第一句"],[22,24,"第二句"]]},{"title":"另一条","parts":[[32,36]],"lines":[[32,35,"第三句"]]}]}
```

Both IDs are decimal strings. Cut points, subtitles and the video cover frame use seconds from the original recording. Keep the performer on the left in video clips. Use the selected audio for radio waveforms.

Run `./idolcut job LIVE_ID review` after analysis, then `./idolcut render --next plan.json` for one clip. Check the version with `./idolcut cut LIVE_ID show`. Preview with `python3 -B submit.py CLIP_DIR --recording Source/FILENAME --kind 直播`, using `电台` for radio. Run `./idolcut cut LIVE_ID publish VERSION` only if publishing is in scope and the user has approved this exact version.

## Member designs

Astra 6.3 can adapt the artwork to each member, recording and fan color. The bundled artwork is replaceable. Optional preferences belong under the member ID in the `live` or `radio` object of `Config/member.json`. Even one `style` sentence can guide the artwork. Implement the design in the clip and cover.

The `data/designs.sqlite3` database stores reusable ideas. Check `./idolcut profile` for the active member and default designs, then `./idolcut design list` for all their designs. Initialization imports an existing `style` only for a member and media type without a saved design. Later config edits preserve the database. Explicit user preferences take priority.

- Save an approved, reusable idea with `./idolcut design save live 'NAME' 'DESCRIPTION'`. Use `radio` for audio-only shows. The first design becomes the default for its type. Reusing its name updates the description.
- Run `./idolcut design use radio 'NAME'` to change the default when requested. For one clip, set `clip.art.creative_name` to a registered design without changing the default.
- During rendering, `meta["creative"]` contains only the name and description of the current default or `null`. Never load scripts or paths from the database. If the default implementation is unavailable, the renderer warns and uses the member’s base design. A missing explicitly selected design stops rendering until it is implemented.

Register local drawing functions in `render.py` under `PAINTERS`, keyed by member ID string, `live` or `radio`, and design name. A two-part key can supply the member’s base renderer for that type. Preserve other members’ renderers. The function `paint(meta, clip, *, frame, total, text, peaks, photo)` returns a 1920 × 1080 Pillow image. An unregistered member can use the built-in layout.

- `meta["design"]` holds preferences for the current member and type. `meta["color"]["main"]` holds the fan color. The clip may contain one-off `art` data. Do not run code from configuration or plans.
- With `frame=None`, draw the cover using `text` as its short title. For livestreams, `photo` is the source frame selected by `cover_at`.
- For video frames, `frame` starts at zero, `total` is the frame count and `text` contains the current subtitle. Reserve the leftmost 608 pixels for portrait footage, which is composited during encoding. For radio, `peaks` contains the selected audio’s waveform. The drawing function controls the scene, subtitles and waveform style.

## Publishing and collections

Use [biliup v1.3.8](https://github.com/biliup/biliup/releases/tag/v1.3.8) for account and collection management. Verify copyright, source and AI disclosure in `biliup.json`. Incomplete sample settings block submission. The web uploader source is in `uploader/`. If needed, run `sh uploader/build.sh --offline`. Omit `--offline` only with permission to fetch missing Rust dependencies. No additional biliup source checkout is required.

For an expired login on macOS, run `./B站登录.command` locally. On other POSIX systems, run the project’s `.tools/biliup --user-cookie "$HOME/.config/IdolCut/cookies.json" login` from a private account directory using the absolute CLI path. Use mode 700 for the directory and 600 for the credential file. Remove the generated QR code afterward.

Run these commands only for authorized publishing or collection tasks.

```sh
.tools/biliup --user-cookie "$HOME/.config/IdolCut/cookies.json" list --max-pages 1
.tools/biliup --user-cookie "$HOME/.config/IdolCut/cookies.json" season list
.tools/biliup --user-cookie "$HOME/.config/IdolCut/cookies.json" season sections COLLECTION_ID
```

Confirm the post, account and target section, and check for duplicates before using `.tools/biliup --user-cookie "$HOME/.config/IdolCut/cookies.json" season add SECTION_ID --vid BVID`. Read back the section to verify. If no collection exists, follow the Skill’s standalone posting and one-time reminder rules. Check the category with `python3 check_zone.py BVID`. Reconcile uncertain submissions before retrying. Record `./idolcut cut LIVE_ID verified BVID` only after verification. Clean up verified batch files only. Preserve databases, original recordings, shared tools and models.

## License

The original code and templates supplied by snh48-live-cut are covered by the MIT license in `LICENSE.snh48-live-cut`. The original biliup notices are in `uploader/biliup-LICENSE`. These licenses cover the respective software and templates only. Your other files and media are outside their scope.

## Disclaimer

IdolCut is an independent project. Mentioning a platform, group or member does not imply an official partnership, authorization or endorsement.

- **Media rights and privacy.** The project grants no rights to recordings, music or images. Check that you have permission for each intended use, including access, editing and publication. Follow platform rules, respect the privacy of everyone involved and do not bypass access restrictions.
- **Content and publication.** Transcripts can contain errors, and a clip can misrepresent the original context. Before approving a post, compare it with the recording and check the subtitles, title, cover, source credits and AI disclosure. You decide whether to publish and are responsible for what you post.
- **Accounts and files.** Keep tokens, cookies and login QR codes out of chats and repositories. After verifying the batch, the full workflow removes the recordings it downloaded and the files it generated for that batch. Back up important material in advance or ask Codex to keep the exports.
- **Availability and results.** The tool is provided as is. Third-party services, interfaces and moderation policies can change. Replay access, successful submission and approval are not guaranteed. If a submission result is unclear, check the creator dashboard before retrying to avoid duplicate posts.
