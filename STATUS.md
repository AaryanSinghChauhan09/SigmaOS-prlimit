# STATUS — SigmaOS-SigmaOS-prlimit

## Maturity

Beta — implemented, tested, oracle-verified.

## What works

- All 16 `RLIMIT_*` resources via the `prlimit64(2)` syscall:
  AS, CORE, CPU, DATA, FSIZE, LOCKS, MEMLOCK, MSGQUEUE, NICE,
  NOFILE, NPROC, RSS, RTPRIO, RTTIME, SIGPENDING, STACK.
- Full limit-spec grammar (`soft:hard`, `soft:`, `:hard`, single
  value, `unlimited`, `-1`→infinity) with strtoull parse semantics
  and the reference's soft>hard validation.
- `-p`/`--pid` query+set of another process (pid 0 = self);
  COMMAND exec mode applies limits then `execvp`s.
- `-o` column selection (case-insensitive, exact-name match),
  `--noheadings`, `--raw` (`\x20` escaping), `--verbose`
  (`New <RES> limit for pid <pid>: <soft:hard>`).
- util-linux-faithful diagnostics: getopt errors get
  `Try 'prlimit --help'`; value errors do not; `--pid` duplicate
  detection; `--pid`+COMMAND mutual exclusion.
- Buffered-stdout exec quirk replicated: table/verbose output is
  discarded when exec succeeds, shown when it fails.

## Verification

- 13 lib + 16 CLI tests green; clippy `-D warnings` + fmt clean.
- **57-invocation differential vs util-linux 2.41.3 prlimit**:
  stdout/stderr/exit-code byte-identical (numbers normalized),
  covering tables, column selection, raw/noheadings, set/query
  modes, exec mode, error paths and `-V`/`--help`.

## Known limits

- No support for setting limits that require privileges the caller
  lacks — kernel errno surfaces exactly like the reference.
- Column widths replicate libscols defaults; terminal-width-aware
  shrinking is not implemented (the reference only shrinks for
  interactive terminals).
