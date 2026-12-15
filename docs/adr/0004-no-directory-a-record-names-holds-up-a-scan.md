# No directory a session record names can hold up a scan

A session record names any path of the host, and a scan asks the file system and git about each. Some never answer: macOS holds the `open` of a folder it guards until somebody answers its prompt, and a daily run has nobody there. One git in `~/Downloads` held a scan until its hour was over, and no friction was filed.

- **Bounded**: a directory git does not answer in within 5 seconds is taken as in no repository, and is a finding that names it; the scan goes on. That git is killed and reaped, the wait for its end bounded too: one held in the kernel may not end. A host too loaded for a healthy git to answer in 5 seconds (one at a load of 800 did not) sets `FRICTIONFIT_BOUND` to more seconds; the tests set it long, so only a directory that never answers reaches it.
- **Guarded folders are left alone**: git is not started in a folder of the home macOS guards (`GUARDED` in `crates/frictionfit-service/src/places.rs`), so a daily run raises no prompt. A clone there makes no frictions, with no finding, unless it is a checkout factorium lists: that one is looked up.
- **The file system's own calls are bounded too**: `stat` and `realpath` read no folder's contents, and passed in `~/Downloads` where git's `open` was held; but a share whose server is gone, or a device unplugged, holds them as well. They run on a thread, left behind when held, and the first directory on the way down that did not answer is the finding: nothing below it is asked about again.

The lines read past a held directory are not read again by themselves: once it answers, `frictionfit doctor --since <date>` scans back.

## Considered Options

- **Granting factorium access to the folder**: a hand at the screen, for one folder and one program.
- **A longer limit of the daily run**: it waits longer for an answer that does not come.
- **Leaving a record with a held directory unread until it answers**: its other frictions would wait with it, perhaps for ever.
