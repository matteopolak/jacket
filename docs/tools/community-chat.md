# Community chat

The project talks on Zulip, at https://jacket.zulipchat.com, and anyone can sign up at `/register/`.

## Channels

`announcements` carries the release posts and only admins can post there. `help`, `compiler`, `stdlib`, `tools`, `playground`, `show-and-tell` and `off-topic` are open to everyone, and `test` is where the release bot posts previews. Creating channels, bots and custom emoji is left to admins.

## Code blocks

A code block with no language is taken to be `jai`. The code playgrounds set up for `jai` and `jacket` blocks add a button that opens `https://jacket.matteopolak.com/playground?code={code}`, and the playground opens what it finds in `?code=` as `main.jai`.

## Release announcements

Every stable release is posted to `announcements` once, under the topic "Releases": the release notes, with their links into the repository rewritten to the tagged tree, and a collapsed "Downloads" list of every asset and its size.

To see what the post for a past release would look like without announcing anything, run the "announce release on Zulip" workflow by hand from the Actions tab with a tag, and it posts to `test`. The same message can be printed locally:

```sh
GITHUB_REPOSITORY=matteopolak/jacket tools/ci/announce_release.py --tag v0.33.0 --dry-run
```

If you edit a release's notes after it was announced, run the workflow again with `channel` set to `announcements` and `update` ticked, and it rewrites the bot's earlier post for that tag instead of adding another.
