# SigmaOS-pwd

`SigmaOS-pwd` is a byte-faithful Rust port of the `pwd(1)` command
from GNU coreutils 9.4: it prints the full filename of the current
working directory.

## What it does

`pwd [-L|-P] [OPTION]...`

Supported surface:

- **`-L`/`--logical`** — use `$PWD` from the environment after
  gnulib-style validation: must be absolute, contain no `.`/`..`
  components, and `stat(PWD)` must match `stat(".")` by dev+inode.
- **`-P`/`--physical`** — avoid all symlinks (the default).
- **`POSIXLY_CORRECT`** — flips the default to `-L`, matching GNU.
- **`xgetcwd` + `robust_getcwd`** — `getcwd` fast path, with the
  full walk-up fallback: per-level `..` directory scan matching
  child dev+inode (lstat across device boundaries), name prepend,
  and all GNU diagnostics (`cannot open directory`,
  `failed to chdir to`, `couldn't find directory entry … with
  matching i-node`).
- **CLI** — getopt_long(`"LP"`) emulation with unique-prefix long
  options, `--opt=arg` rejection using the resolved name,
  `unrecognized option` / `ambiguous; possibilities:` diagnostics,
  `ignoring non-option arguments` (non-fatal), GNU 9.4 `--help` /
  `--version` text.

## Verification

Differential-tested byte-identical (modulo argv[0] identity) vs GNU
pwd 9.4: full option matrix, long-option prefixes, `$PWD`
validation edge cases (symlinks, `//`, `/./`, `/..`, nonexistent,
empty), `POSIXLY_CORRECT`, extra operands, and a 5 609-character
`robust_getcwd` path exercising the walk-up fallback.

## Build

```sh
cargo build --release
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```
