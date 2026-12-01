# Community chat

The project chat is a Zulip organization at https://jacket.zulipchat.com. Anyone can sign up at `/register/`.

## Channels

- `announcements`: release posts. Only admins post.
- `help`, `compiler`, `stdlib`, `tools`, `playground`, `show-and-tell`, `off-topic`: open to everyone.
- `test`: where the release bot posts previews.

Only admins create channels, bots and custom emoji.

## Code blocks

The default code-block language is `jai`. Zulip's code playgrounds for `jai` and `jacket` add a button that opens `https://jacket.matteopolak.com/playground?code={code}`. The [playground](../browser/playground.md) reads the raw `?code=` query and opens it as `main.jai`.

## Release announcements

Each stable release is posted once to `announcements`, under the topic "Releases". The post holds the release notes, with repository links rewritten to the tagged tree, and a collapsed "Downloads" list of every asset with its size.

To preview the post for a past release without publishing anything, run the workflow by hand: Actions, "announce release on Zulip", with a tag. It posts to `test` by default.

To print the message locally:

```sh
GITHUB_REPOSITORY=matteopolak/jacket tools/ci/announce_release.py --tag v0.33.0 --dry-run
```

After editing a release's notes, run the same workflow with `channel` set to `announcements` and `update` ticked. It finds the bot's earlier post for that tag in the topic and rewrites it.

## Changing it

- **When the post is made.** The `announce` job in `.github/workflows/release.yml` runs right after `publish` creates the GitHub release. It calls `.github/workflows/zulip-release.yml`, which runs `tools/ci/announce_release.py`. The script reads the release with `gh api`. A `release` trigger can't replace the job, because a release created with the workflow token starts no other workflows. A resumed or re-run publish only edits the release (`created=false`), so it posts nothing.
- **Bot.** The repository secrets `ZULIP_BOT_EMAIL` and `ZULIP_BOT_KEY` belong to the Zulip bot "Releases" (a generic bot). To rotate the key, change it in Zulip (Settings, Bots) and run `gh secret set ZULIP_BOT_KEY`.
- **Posting rights.** The bot is a member of the "who can post" group of `announcements`, next to the administrators. Without that it cannot post there.
