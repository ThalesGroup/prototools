# git seriate-fdp: the man page's extras

## Exit status

- `0`: success, "nothing to add" included, and a closed standard output.
- `1`: a failure: not a repository, a store of the former layout,
  something refused; for `advise`, a problem left undecided; for
  `advise --check`, a stale fixups file.
- `2`: a usage error; for `advise`, any error.

## Environment

- `GIT_COMMITTER_NAME`, `GIT_COMMITTER_EMAIL`: the committer of what a
  command writes, else `user.name` and `user.email`. A dry run needs
  none.
- `GIT_SERIATE_FDP_COMPLETE`: a shell's name (`bash`, `zsh`, `fish`):
  print that shell's completion script and exit.
- `GIT_SERIATE_FDP_GEN_MAN`: a directory: write the man pages there, one
  per command, and exit.

## Examples

### Extract the descriptors of three builds into a store

```sh
git seriate-fdp extract --id v1 --build-time 1768003200 builds/v1/app
git seriate-fdp extract --id v2 --build-time 1770681600 builds/v2/app
git seriate-fdp extract --id v3 --build-time 1773100800 builds/v3/app
```

### Order them, after a look

```sh
git seriate-fdp settle --dry-run --into main
git seriate-fdp settle --into main
```

### The directories protoc takes, for the newest of each file

```sh
git seriate-fdp roots --into main --out-dir roots/
```

### Which snapshots keep source-only options

```sh
git seriate-fdp retention --states
```

## See also

git-seriate(1), protoscan(1), protoback(1)
