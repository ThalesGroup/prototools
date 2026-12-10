# git seriate: the man page's extras

## Exit status

- `0`: success, "nothing to add" included, and a closed standard output.
- `1`: a failure: not a repository, a store of the former layout,
  something refused; for `settle --verify-canon`, an item a history
  commit claims canonical that isn't.
- `2`: a usage error.

## Environment

- `GIT_COMMITTER_NAME`, `GIT_COMMITTER_EMAIL`: the committer of what a
  command writes, else `user.name` and `user.email`. A dry run needs
  none.
- `GIT_SERIATE_COMPLETE`: a shell's name (`bash`, `zsh`, `fish`): print
  that shell's completion script and exit.
- `GIT_SERIATE_GEN_MAN`: a directory: write the man pages there, one per
  command, and exit.

## Examples

### Add three snapshots, then order them

```sh
git seriate add --id v1 --build-time 1768003200 snapshots/v1
git seriate add --id v2 --build-time 1770681600 snapshots/v2
git seriate add --id v3 --build-time 1773100800 snapshots/v3
git seriate settle --dry-run --into main
git seriate settle --into main
```

### Score the order a history holds

```sh
git seriate score --into main
```

### Delete the snapshots a history holds, after a look

```sh
git seriate prune --dry-run --all
git seriate prune --all
```

## See also

git-seriate-fdp(1), git(1)
