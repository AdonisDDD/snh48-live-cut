# snh48-live-cut

[简体中文](README.md) · **English** · [Disclaimer](#disclaimer) · [Special thanks](#special-thanks)

Turn idol livestreams and audio-only shows into short clips with Codex. Give it a member’s name and a date range. Codex reviews the full recording, finds highlights, edits the footage and designs a cover. You review one clip at a time and approve each version before it goes live.

> [!IMPORTANT]
> **This Skill does not provide livestream or radio recordings, playback links, or a built-in client for authenticating with a streaming service, listing replays or downloading them.**
>
> The bundled [Rust entry point](templates/project/live/src/replay.rs) reports that replay access is unconfigured. During full setup, Codex first checks your working project for existing tools. If needed and authorized, it follows the [integration guide](references/replay.md) to build and test Rust commands in your project. Codex only lists or downloads real replays within the scope of your search, download or editing request.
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
> Ask for all missing inputs in one message. Provide a clickable link to `首次配置.command` in the working directory and a [sample reply](#first-time-setup). Save the settings, rerun the checks and report what is ready or pending. Reuse existing settings. Never request tokens, cookies or QR codes in chat. Setup alone does not authorize listing real sessions, downloading recordings or posting videos.

## First-time setup

1. **Enter credentials on your own device.** Open the `首次配置.command` file Codex links to, or run `./首次配置.command` in the workspace. The terminal hides your livestream token as you type. Enter `y` to start Bilibili sign-in, choose QR login and confirm in the mobile app. Existing nonempty credential files are preserved. Press Enter to defer a step. Keep credentials and QR codes out of chat.
2. **Send your preferences in one reply.** List one or more members by roster name and fan color. For publishing, specify original work or repost, the source for any repost, and the appropriate AI disclosure. You can decide later if unsure.

> Both local steps are complete. 示例甲 #336699 and 示例乙 blue. Original work, contains AI-generated content.

Codex looks up the member ID, group and team, and asks for clarification if names collide. To add another member later, give their name and color. If a name is missing, Codex can refresh the [roster](references/member-bootstrap.md) once with permission and try again. Roster access is independent of replay access. Installing Yaya is usually unnecessary. If no local roster is available and Cloudflare blocks the public roster, you can open Yaya, wait for the member list and reply “Loaded”, or supply a trusted full roster snapshot.

## Try it

| Your request | What Codex does |
| --- | --- |
| Clip 示例甲’s livestreams and radio shows from the past seven days. | Includes today in Beijing time, checks existing work, downloads only missing recordings and prepares the first clip. |
| Just list 示例甲’s replays for December 11. | Lists sessions without downloading media or requiring Bilibili sign-in. |
| Make one clip from my recording. Do not publish it. | Checks the recording’s identity, delivers the clip and cover, and keeps the original. |
| Resume my last batch. | Uses member and livestream IDs to recover progress, starting with any pending review or verification. |

- **No results.** A successful, complete search with no video or audio replays and no local work to resume ends the task. Codex reports missing integration, expired credentials, failed searches and previously processed sessions separately.
- **Review.** Say “Approve”, “Revise”, “Skip” or “Pause”. In the full workflow, approval authorizes posting the current version only. Codex verifies the post, the Entertainment category and the collection before editing the next clip. Approval in an edit-only task never triggers publication.
- **No collection yet.** By default the first approved clip goes out on its own. After verification, Codex asks you once to create a collection named with the member’s name followed by `直播切片`. Reply “Created” and Codex will check for missing posts from this batch and add them. If collection membership is mandatory, Codex asks how to proceed before publishing.
- **Cleanup.** Once the batch is complete and verified, Codex removes the recordings it downloaded, temporary files and exports for this batch. Your originals, databases, saved member designs and shared tools stay in place. Ask to keep exports in advance if needed.

## Requirements and data

- **Environment.** Use a POSIX shell, Python 3, Rust with 2024 edition and let-chain support, Cargo and a C compiler. Online setup uses curl. Editing requires FFmpeg, ffprobe, Chinese fonts, a transcription model and Python media dependencies. See the [setup guide](references/project.md) and [workspace manual](templates/project/README.en.md). The agent guides and terminal prompts are in Chinese.
- **Bilibili submission code is included.** The first build may fetch general Rust dependencies. Sign-in and collection management use a separate biliup CLI. The installer recognizes Apple Silicon macOS and x86_64 or ARM64 Linux. Offline testing was performed on macOS. Installation, sign-in and previews do not authorize publication.
- **Local data.** Keep personal files in the working project and your local account directory. The Skill ships without a member roster, personal settings, credentials, databases, recordings or models. Setup preserves existing `.gitignore` rules and adds missing ones. If Git already tracks sensitive files, review them before entering credentials. Setup leaves the index and commit history intact.

## License

The original code, documentation and templates in snh48-live-cut are available under the [MIT License](LICENSE). `Copyright (c) 2026 AdonisDDD`. The bundled biliup code retains its [original copyright notice and MIT license](scripts/uploader/biliup-LICENSE). Keep the applicable copyright and permission notices when redistributing the code.

## Disclaimer

IdolCut is an independent project. Mentioning a platform, group or member does not imply an official partnership, authorization or endorsement.

- **Media rights and privacy.** The project grants no rights to recordings, music or images. Check that you have permission for each intended use, including access, editing and publication. Follow platform rules, respect the privacy of everyone involved and do not bypass access restrictions.
- **Content and publication.** Transcripts can contain errors, and a clip can misrepresent the original context. Before approving a post, compare it with the recording and check the subtitles, title, cover, source credits and AI disclosure. You decide whether to publish and are responsible for what you post.
- **Accounts and files.** Keep tokens, cookies and login QR codes out of chats and repositories. After verifying the batch, the full workflow removes the recordings it downloaded and the files it generated for that batch. Back up important material in advance or ask Codex to keep the exports.
- **Availability and results.** The tool is provided as is. Third-party services, interfaces and moderation policies can change. Replay access, successful submission and approval are not guaranteed. If a submission result is unclear, check the creator dashboard before retrying to avoid duplicate posts.

## Special thanks

Thank you to the authors, maintainers and contributors of **[biliup](https://github.com/biliup/biliup)**. IdolCut’s custom uploader uses its cover upload, chunked video transfer and web submission code. Its CLI also handles sign-in and collections. See the [source and modifications](scripts/uploader/ORIGIN.md) and [original MIT license](scripts/uploader/biliup-LICENSE). That license covers the bundled biliup code.

Thanks also to [yaya_msg](https://github.com/yk1z/yaya_msg) for the inspiration.
