# snh48-live-cut

[简体中文](README.md) · **English** · [Disclaimer](#disclaimer) · [Special thanks](#special-thanks)

Turn idol livestreams and audio-only shows into short clips with Codex. Give it a member’s name and a date range. Codex reviews the full recording, finds highlights, edits the footage and designs a cover. Choose [serial review or direct publishing](templates/project/README.en.md#member-settings-and-publishing-modes) per member. Serial review is the default.

> [!IMPORTANT]
> **This Skill does not provide livestream or radio recordings, playback links, or a built-in client for authenticating with a streaming service, listing replays or downloading them.**
>
> The bundled [Rust entry point](templates/project/live/src/replay.rs) reports that replay access is unconfigured. During full setup, Codex first checks your working project for existing tools. If needed and authorized, it follows the [integration guide](references/replay.md) to implement Rust commands and formal proofs in your project. Codex only lists or downloads real replays within the scope of your search, download or editing request.
>
> **Already have a recording?** You can edit it locally without connecting to a streaming service or entering a livestream token. If you only want local exports, you can also skip Bilibili sign-in.

## Install from Git

Open a writable editing workspace in Codex and send the following prompt.

> Install snh48-live-cut from `https://github.com/AdonisDDD/snh48-live-cut` in my personal skills directory. Read SKILL.md after installation and complete first-time setup in this workspace. You may go online to prepare dependencies, the public member roster and replay tools. Ask me for everything you need in one message. Do not list replays, download recordings or publish anything yet.

You can also clone the repository yourself. Reuse an existing installation if you have one.

```sh
mkdir -p "$HOME/.agents/skills"
git clone "https://github.com/AdonisDDD/snh48-live-cut.git" "$HOME/.agents/skills/snh48-live-cut"
```

Cloning or extracting the ZIP only copies files. Open a **separate working directory** in Codex and say “$snh48-live-cut Complete first-time setup. You may go online to prepare dependencies, the public roster and replay tools.” If the current session does not recognize the Skill, ask Codex to read the installed [SKILL.md](SKILL.md) directly. For local editing only, say “Set up local editing only. Skip online replays and publishing.”

> [!NOTE]
> **For the agent installing this Skill**
>
> In the same turn, read [SKILL.md](SKILL.md) and the [setup guide](references/project.md#安装后配置). Do not wait for the first editing request. Check the working project’s Git ignore rules, prepare the authorized tools and databases, and run `./idolcut setup`. Distinguish missing replay integration, incomplete settings and failed checks. Respect requests to install files only or defer setup.
>
> Ask for all missing inputs in one message. Provide a clickable link to `Setup.command` in the working directory and a [sample reply](#first-time-setup). Save the settings, rerun the checks and report what is ready or pending. Reuse existing settings. Never request tokens, cookies or QR codes in chat. Setup alone does not authorize listing real sessions, downloading recordings or posting videos.

## Update an existing project

After updating the Skill, ask Codex to upgrade your project from its original workspace. Codex follows the [upgrade guide](references/project.md#升级已有项目) and runs `sh "$SKILL_DIR/scripts/install" --build`. The installer updates unchanged templates. Codex merges local edits, rebuilds the tools and checks the result. Accounts, recordings, databases, replay code and member designs stay in place. Downloading or extracting the Skill alone leaves the workspace unchanged.

Upgrades retire recognized legacy submission tools and keep non-executable backups. Inspect any unrecognized legacy files before proceeding.

## First-time setup

1. **Enter credentials on your own device.** Open the `Setup.command` file Codex links to, or run `./Setup.command` in the workspace. The terminal hides your livestream token as you type. Enter `y` for one Bilibili account or `m` for several, choose QR login and confirm in the mobile app. Existing nonempty credential files are preserved. Press Enter to defer a step. Keep credentials and QR codes out of chat.
2. **Send your preferences in one reply.** List members by roster name and assign a posting account to each. Specify exact palette names or pick colors locally, primary first. For publishing, specify original work or repost, the source for any repost, and the appropriate AI disclosure. You can decide later if unsure.

> Both local steps are complete. 示例甲 and 示例乙 share the account I just signed into. Original work, contains AI-generated content.

Codex looks up the member ID, group and team. When members share a name, Codex checks both team and generation and uses the ID only after confirming a unique match. To add another member later, give their name and select their colors locally. Each member uses one account. Members may share an account. Editing can start before binding. If a name is missing, Codex can refresh the [roster](references/roster.md) once with permission and try again. Roster access is independent of replay access. Installing Yaya is usually unnecessary. If no local roster is available and Cloudflare blocks the public roster, you can open Yaya, wait for the member list and reply “Loaded”, or supply a trusted full roster snapshot.

## Try it

Use `./idolcut --version` to inspect the installed build. `./idolcut setup --json` lists local gaps. `./idolcut queue --json` locates unfinished steps. The [workspace manual](templates/project/README.en.md#command-results) covers commands and recovery. `check-live` requires the project replay adapter. Without that adapter the answer is unknown.

| Your request | What Codex does |
| --- | --- |
| Clip 示例甲’s livestreams and radio shows from the past seven days. | Includes today in Beijing time, checks existing work, downloads only missing recordings and prepares the first clip. |
| Just list 示例甲’s replays for December 11. | Lists sessions without downloading media or requiring Bilibili sign-in. |
| Make one clip from my recording. Do not publish it. | Checks the recording’s identity, delivers the clip and cover, and keeps the original. |
| Watch for schedule changes for everyone and new songs for one member. | Codex checks context from the start. Serial review flags relevant or uncertain clips. Direct publishing skips them. |
| Set one member to direct publishing and keep another on serial review. | Saves and checks each member’s mode without submitting anything. |
| Edit and post today’s recording for a member set to direct publishing. | Checks all guests and pauses for any missing colors before processing the remaining clips and reporting receipts. |
| Resume my last batch. | Uses member and livestream IDs to recover progress, starting with any pending review or verification. |

- **No results.** A successful, complete search with no video or audio replays and no local work to resume ends the task. Codex reports missing integration, expired credentials, failed searches and previously processed sessions separately.
- **Review.** Say “Approve”, “Revise”, “Skip” or “Pause”. In the full workflow, approval authorizes posting the current version only. Editing can continue during moderation after checking the post, category and declaration. The generated tags are independent of the declaration. Approval in an edit-only task never triggers publication.
- **Recovery.** Confirmed collection names and IDs are stored locally. Each upload, lookup and addition uses its own login copy. Reuse the reviewed version only when the evidence rules out submission and the reviewed inputs are unchanged. Reconcile uncertain submissions on the original account. Keep receipts and resolve collection failures separately.
- **No collection yet.** Once an authorized standalone post is verified, Codex suggests a collection name and asks you once to create it. Reply “Created” and Codex will check for missing posts from this batch and add them. If collection membership is mandatory, Codex asks how to proceed before publishing.
- **Rejected submissions.** Codex reports the reason and continues with other clips. Choose whether to revise or abandon the rejected clip. A revision needs fresh approval before submission as a new post. The original receipt stays on file.
- **Cleanup.** Keep processing records and posting receipts in the database. After a batch finishes, remove eligible downloads, finished clips and exports once public posts are verified. Completed sessions stay marked as edited even when local videos are gone. Keep originals, designs, shared tools and files needed for moderation, rejection review, revisions or other sessions. Checks run on demand without polling. Ask to keep exports in advance if needed.

Each numbered short-title folder contains `视频.mp4` and `封面.jpg`. Files and submission details are locked before review. Changes require a new review. Check story interpretation and visual design when switching models.

The [agent workflow and argument guide](references/workflow.md) details decisions, inputs and results. Rust supplies `tool_args` for native viewing and `authoring` for editing. Fixed parameters live in Rust.

Portrait clips can pair footage with illustrations. Landscape clips preserve the source composition. Only the camera layer crossfades. Radio uses audio evidence and can combine independently timed character features in the finished clip. All formats use fill-only captions with automatic phrase highlighting. Rust eases emphasis back slowly or holds it when time is short. Keep K-pop artist names out of titles and cover headlines. Check context and spelling variants alongside the bundled offline name checks.

## Requirements and data

Run `./idolcut setup --for local --json` for local editing. The other checks are `replay`, `transcribe`, `publish` and `season`. Select the host with `./idolcut use MEMBER_ID`. Omit `--publish-all` for serial review even when the member has a direct publishing preference.

- **Environment.** Use a POSIX shell, Rust 1.100.1, tar, Cargo and a C compiler. Online setup uses curl. The [native Rust renderer](scripts/render/mod.rs) uses resvg, FFmpeg, ffprobe and a local Chinese font. No browser is required. Transcription uses a local SenseVoice model and native sherpa-onnx. Only the color picker needs GPUI and GPUI Kit. See the [setup guide](references/project.md) and the [workspace manual](templates/project/README.en.md).
- **Bilibili submission code is included.** The first build may fetch general Rust dependencies. Sign-in and collection management use a separate biliup CLI. The installer recognizes Apple Silicon macOS and x86_64 or ARM64 Linux. Offline testing was performed on macOS. Installation, sign-in and previews do not authorize publication.
- **Local data.** Keep personal files in the working project and your local account directory. The Skill ships without a member roster, personal settings, credentials, databases, recordings or models. Setup preserves existing `.gitignore` rules and adds missing ones. If Git already tracks sensitive files, review them before entering credentials. Setup leaves the index and commit history intact.

## Local verification

Run the [formal proofs](references/verification.md) from the standalone Skill root. Retain automated test sources for static inventory only. See [native review](references/viewing.md) and [publishing](references/publishing.md#投稿核查) for the operational rules.

```sh
mkdir -p .tmp
TMPDIR="$PWD/.tmp" verus --no-cheating --crate-type lib --out-dir .tmp scripts/domain/mod.rs
```

## License

The original code, documentation and templates in snh48-live-cut are available under the [MIT License](LICENSE). `Copyright (c) 2026 AdonisDDD`. The bundled biliup code retains its [original copyright notice and MIT license](scripts/uploader/LICENSE). Keep the applicable copyright and permission notices when redistributing the code.

## Disclaimer

IdolCut is an independent project. Mentioning a platform, group or member does not imply an official partnership, authorization or endorsement.

- **Media rights and privacy.** The project grants no rights to recordings, music or images. Check that you have permission for each intended use, including access, editing and publication. Follow platform rules, respect the privacy of everyone involved and do not bypass access restrictions.
- **Content and publication.** Transcripts can contain errors, and a clip can misrepresent the original context. Before approving a post, compare it with the recording and check the subtitles, title, cover, source credits and AI disclosure. You decide whether to publish and are responsible for what you post.
- **Accounts and files.** Keep tokens, cookies and login QR codes out of chats and repositories. After verifying the batch, the full workflow removes the recordings it downloaded and the files it generated for that batch. Back up important material in advance or ask Codex to keep the exports.
- **Availability and results.** The tool is provided as is. Third-party services, interfaces and moderation policies can change. Replay access, successful submission and approval are not guaranteed. If a submission result is unclear, check the creator dashboard before retrying to avoid duplicate posts.

## Special thanks

Thank you to the authors, maintainers and contributors of **[biliup](https://github.com/biliup/biliup)**. IdolCut’s custom uploader uses its cover upload, chunked video transfer and web submission code. Its CLI also handles sign-in and collections. See the [source and modifications](scripts/uploader/ORIGIN.md) and [original MIT license](scripts/uploader/LICENSE). That license covers the bundled biliup code.

Thanks also to [yaya_msg](https://github.com/yk1z/yaya_msg) for the inspiration.
