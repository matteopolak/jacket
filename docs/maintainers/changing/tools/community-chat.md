# Changing Community chat

Notes for changing the code behind [Community chat](../../../tools/community-chat.md).

- **When the post is made.** The `announce` job in `.github/workflows/release.yml` runs right after `publish` creates the GitHub release. It calls `.github/workflows/zulip-release.yml`, which runs `tools/ci/announce_release.py`. The script reads the release with `gh api`. A `release` trigger can't replace the job, because a release created with the workflow token starts no other workflows. A resumed or re-run publish only edits the release (`created=false`), so it posts nothing.
- **Bot.** The repository secrets `ZULIP_BOT_EMAIL` and `ZULIP_BOT_KEY` belong to the Zulip bot "Releases" (a generic bot). To rotate the key, change it in Zulip (Settings, Bots) and run `gh secret set ZULIP_BOT_KEY`.
- **Posting rights.** The bot is a member of the "who can post" group of `announcements`, next to the administrators. Without that it cannot post there.
