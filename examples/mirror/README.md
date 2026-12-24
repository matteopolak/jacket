# mirror

Keeps two folders the same, on one machine or across the network. It copies what changed, deletes what was deleted and keeps both versions of a file that changed on both sides.

```sh
jaic examples/mirror/main.jai -exe mirror
./mirror sync photos backup          # make the two folders agree
./mirror sync photos backup -n       # only say what would happen
./mirror watch photos backup         # sync again after every change
./mirror serve backup --address 127.0.0.1:7879 &
./mirror remote photos --address 127.0.0.1:7879
```

The server has no authentication or encryption: listen on `127.0.0.1` or a network you trust.

## Map

- [main.jai](main.jai): The command line (`Extensions/Args`).
- [sync/tree.jai](sync/tree.jai): Reads a folder: size, time, permissions and SHA-256 of each file (`Extensions/Digest`).
- [sync/plan.jai](sync/plan.jai): The three-way comparison that decides what to do.
- [sync/peer.jai](sync/peer.jai): A side of a sync as a struct of procedure pointers, and the folder implementation.
- [sync/net.jai](sync/net.jai): The other implementation, over TCP (`Extensions/Io`), and the server.
- [sync/sync.jai](sync/sync.jai): Carries the plan out and saves the new state (`Extensions/Json`).
- [sync/watch.jai](sync/watch.jai): Watching both folders (`File_Watcher`).
- [tests/](tests): `jacket test` in this folder.

## The plan

The first folder holds `.mirror-state.json`: the files both sides had after the last run. Comparing each side with it tells a new file from a deleted one.

| Since the last run | Action |
| --- | --- |
| Changed on one side | Copy it to the other |
| Deleted on one side | Delete it on the other |
| Deleted on one side, changed on the other | Keep the changed file |
| Changed on both | The newer one wins; the older is kept as `name.conflict.ext` |

A file whose size and modification time match the state isn't read again. Files are replaced in one step, so a sync that stops halfway leaves whole files, and the next run finishes the job. An action that fails is tried again by the next run. A state file that can't be read stops the run.

Over the network each message is a four-byte length, a JSON header and the file's bytes. The server refuses any path that isn't a plain relative one.

## Things to try

- Edit the same file in both folders, then `sync`, and look for the conflict copy.
- Run `sync -n` after deleting a file to see the plan before it happens.
- Delete `.mirror-state.json`: every difference is now a new file or a conflict, and nothing is deleted.
- Add a list of ignored names to [sync/tree.jai](sync/tree.jai) and a test for it.
