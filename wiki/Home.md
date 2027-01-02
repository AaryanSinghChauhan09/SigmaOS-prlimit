# SigmaOS-prlimit

Show or change process resource limits: all 16 RLIMIT_* resources, soft:hard specs, -p/--pid, -o column selection, --noheadings/--raw/--verbose, exec mode (util-linux prlimit port)

**Status:** Beta · stability `beta` · rust · GPL-3.0-or-later

## Component Contract

- **Provides:** `prlimit`, `sigmaos-prlimit`, `rlimit`
- **Depends on:** none declared
- **Test evidence:** `29 tests green; differential vs util-linux 2.41.3 prlimit byte-identical stdout/stderr/rc across 57 invocations`
- **Next milestone:** none — flag-complete port

## Overview

`prlimit` shows or changes the resource limits of a process — a
faithful port of util-linux `prlimit(1)` (2.41 semantics).

## Usage

```sh
sigmaos-prlimit                 # full limits table for self
sigmaos-prlimit -p 1234         # query another process
sigmaos-prlimit --nofile=1024:2048 -p 1234   # set NOFILE range
sigmaos-prlimit -n 4096 make    # run a command with a new limit
sigmaos-prlimit -o RESOURCE,SOFT -p $$       # custom columns
```

## Options

| Option | Meaning |
|---|---|
| `-c`/`--core` … `-y`/`--rttime` | 16 resource flags, each taking an optional limit spec |
| `-p`, `--pid` | target process id (mutually exclusive with COMMAND) |
| `-o`, `--output` | comma-separated output columns (DESCRIPTION, RESOURCE, SOFT, HARD, UNITS) |
| `--noheadings`, `--raw`, `--verbose` | output modifiers |
| `-h`, `--help`, `-V`, `--version` | help / version |

## Behaviour notes

- Limit spec: `soft:hard`, `soft:`, `:hard`, single value (both),
  `unlimited` / `-1` = infinity. `strtoull` semantics — leading
  whitespace/sign accepted, trailing junk rejected.
- Setting one side fills the other from the current limit
  (`PRLIMIT_SOFT`/`HARD` mask semantics).
- Resource flags take *optional attached* arguments only:
  `-n1024`, `-n=1024`, `--nofile=1024`; a following argv word is the
  next operand, never the limit.
- libscols-faithful table: fixed column widths, right-aligned numeric
  columns, `--raw` escapes spaces as `\x20`.
- Replicates the reference's buffered-stdout quirk: table and verbose
  output are lost when `execvp` succeeds, visible on exec failure.

## Build & test

```sh
cargo build && cargo test
cargo clippy --all-targets -- -D warnings && cargo fmt --check
```

License: GPL-3.0-or-later.

## See Also

- [Repository](https://github.com/AaryanSinghChauhan09/SigmaOS-prlimit)
- [README](../README.md) · [AGENTS](../AGENTS.md) · [COMPONENT.toml](../COMPONENT.toml)
- [SigmaOS Fleet Registry](https://github.com/AaryanSinghChauhan09/SigmaOS)
- [SigmaOS Documentation](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki)
