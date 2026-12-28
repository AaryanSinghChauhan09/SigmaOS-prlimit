// SPDX-License-Identifier: GPL-3.0-or-later
//! prlimit — show or change the resource limits of a process.
//!
//! Faithful port of util-linux `prlimit(1)` semantics over the
//! Linux `prlimit64(2)` syscall:
//!
//! - 16 resources (AS, CORE, CPU, DATA, FSIZE, LOCKS, MEMLOCK,
//!   MSGQUEUE, NICE, NOFILE, NPROC, RSS, RTPRIO, RTTIME, SIGPENDING,
//!   STACK) selectable by short flag or `--<name>`
//! - limit spec `soft:hard`, `soft:`, `:hard`, single value (both),
//!   `unlimited`, negative wraps to infinity like strtoull
//! - `-p`/`--pid` targets another process (mutually exclusive with a
//!   command); no `-p` → self, then exec the command
//! - libscols-style aligned table with `-o` column selection,
//!   `--noheadings`, `--raw` (`\x20` escaping) and `--verbose`

#![warn(missing_docs)]

use std::ffi::CString;
use std::io;

const RLIM_INFINITY: u64 = u64::MAX;

/// Resource descriptor: display name, help text, unit, rlimit id.
pub struct Resource {
    /// Short display name (`NOFILE`).
    pub name: &'static str,
    /// Description text.
    pub help: &'static str,
    /// Unit label (`bytes`, `files`, …) or empty.
    pub unit: &'static str,
    /// `RLIMIT_*` number.
    pub rlimit: i32,
}

/// The 16 resources in reference order.
pub const RESOURCES: &[Resource] = &[
    Resource {
        name: "AS",
        help: "address space limit",
        unit: "bytes",
        rlimit: 9,
    },
    Resource {
        name: "CORE",
        help: "max core file size",
        unit: "bytes",
        rlimit: 4,
    },
    Resource {
        name: "CPU",
        help: "CPU time",
        unit: "seconds",
        rlimit: 0,
    },
    Resource {
        name: "DATA",
        help: "max data size",
        unit: "bytes",
        rlimit: 2,
    },
    Resource {
        name: "FSIZE",
        help: "max file size",
        unit: "bytes",
        rlimit: 1,
    },
    Resource {
        name: "LOCKS",
        help: "max number of file locks held",
        unit: "locks",
        rlimit: 10,
    },
    Resource {
        name: "MEMLOCK",
        help: "max locked-in-memory address space",
        unit: "bytes",
        rlimit: 8,
    },
    Resource {
        name: "MSGQUEUE",
        help: "max bytes in POSIX mqueues",
        unit: "bytes",
        rlimit: 12,
    },
    Resource {
        name: "NICE",
        help: "max nice prio allowed to raise",
        unit: "",
        rlimit: 13,
    },
    Resource {
        name: "NOFILE",
        help: "max number of open files",
        unit: "files",
        rlimit: 7,
    },
    Resource {
        name: "NPROC",
        help: "max number of processes",
        unit: "processes",
        rlimit: 6,
    },
    Resource {
        name: "RSS",
        help: "max resident set size",
        unit: "bytes",
        rlimit: 5,
    },
    Resource {
        name: "RTPRIO",
        help: "max real-time priority",
        unit: "",
        rlimit: 14,
    },
    Resource {
        name: "RTTIME",
        help: "timeout for real-time tasks",
        unit: "microsecs",
        rlimit: 15,
    },
    Resource {
        name: "SIGPENDING",
        help: "max number of pending signals",
        unit: "signals",
        rlimit: 11,
    },
    Resource {
        name: "STACK",
        help: "max stack size",
        unit: "bytes",
        rlimit: 3,
    },
];

/// Short-option letter → resource index.
pub fn short_to_resource(c: char) -> Option<usize> {
    Some(match c {
        'c' => 1,  // CORE
        'd' => 3,  // DATA
        'e' => 8,  // NICE
        'f' => 4,  // FSIZE
        'i' => 14, // SIGPENDING
        'l' => 6,  // MEMLOCK
        'm' => 11, // RSS
        'n' => 9,  // NOFILE
        'q' => 7,  // MSGQUEUE
        'r' => 12, // RTPRIO
        's' => 15, // STACK
        't' => 2,  // CPU
        'u' => 10, // NPROC
        'v' => 0,  // AS
        'x' => 5,  // LOCKS
        'y' => 13, // RTTIME
        _ => return None,
    })
}

/// Long-option name → resource index (case-insensitive).
pub fn long_to_resource(name: &str) -> Option<usize> {
    RESOURCES
        .iter()
        .position(|r| r.name.eq_ignore_ascii_case(name))
}

/// Output columns.
pub mod col {
    /// Resource name column.
    pub const RES: usize = 0;
    /// Description column.
    pub const HELP: usize = 1;
    /// Soft limit column.
    pub const SOFT: usize = 2;
    /// Hard limit column.
    pub const HARD: usize = 3;
    /// Units column.
    pub const UNITS: usize = 4;
}

/// Column metadata in reference order: (header, right-aligned).
pub const COLUMNS: &[(&str, bool)] = &[
    ("RESOURCE", false),
    ("DESCRIPTION", false),
    ("SOFT", true),
    ("HARD", true),
    ("UNITS", false),
];

/// Column name → id, case-insensitive exact match.
pub fn column_id(name: &str) -> Option<usize> {
    COLUMNS
        .iter()
        .position(|(n, _)| n.eq_ignore_ascii_case(name))
}

/// Kernel `struct rlimit` (two `rlim_t` values).
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Rlimit {
    /// `rlim_cur` — soft limit.
    pub cur: u64,
    /// `rlim_max` — hard limit.
    pub max: u64,
}

const SYS_PRLIMIT64: libc::c_long = 302;

/// `prlimit64(2)`: get or set one resource's limits for `pid`
/// (`pid == 0` → self). `new`/`old` may independently be `None`.
/// Returns the raw errno on failure.
pub fn prlimit(
    pid: i32,
    resource: i32,
    new: Option<(u64, u64)>,
    mut old: Option<&mut Rlimit>,
) -> Result<(), i32> {
    let new_rl = new.map(|(c, m)| Rlimit { cur: c, max: m });
    let mut old_rl = Rlimit::default();
    // SAFETY: pointers are either null or point to valid rlimit structs.
    let rc = unsafe {
        libc::syscall(
            SYS_PRLIMIT64,
            pid,
            resource,
            new_rl
                .as_ref()
                .map_or(std::ptr::null(), |r| r as *const Rlimit),
            old.as_mut()
                .map_or(std::ptr::null_mut(), |_| &mut old_rl as *mut Rlimit),
        )
    };
    if rc != 0 {
        return Err(io::Error::last_os_error().raw_os_error().unwrap_or(0));
    }
    if let Some(o) = old {
        *o = old_rl;
    }
    Ok(())
}

/// Fetch the current limits for `pid`/`resource`.
pub fn get_limit(pid: i32, resource: i32) -> Result<(u64, u64), i32> {
    let mut r = Rlimit::default();
    prlimit(pid, resource, None, Some(&mut r))?;
    Ok((r.cur, r.max))
}

/// Apply new limits for `pid`/`resource`.
pub fn set_limit(pid: i32, resource: i32, cur: u64, max: u64) -> Result<(), i32> {
    prlimit(pid, resource, Some((cur, max)), None)
}

/// Parsed limit spec: values plus which sides were explicitly given.
#[derive(Clone, Copy, Default)]
pub struct LimitSpec {
    /// Soft value (`RLIM_INFINITY` when not literally specified).
    pub soft: u64,
    /// Hard value.
    pub hard: u64,
    /// Bit 1 = soft given, bit 2 = hard given (PRLIMIT_SOFT/HARD).
    pub found: u32,
}

/// Soft side was explicitly specified.
pub const PRLIMIT_SOFT: u32 = 1 << 1;
/// Hard side was explicitly specified.
pub const PRLIMIT_HARD: u32 = 1 << 2;

/// `get_range` equivalent: parse `soft:hard` / `soft:` / `:hard` /
/// `value` / `unlimited`. Returns `None` on parse failure.
pub fn parse_limit(spec: &str) -> Option<LimitSpec> {
    // parse_prlim strips one leading '=' (for `-n=...` attached args).
    let str0 = spec.strip_prefix('=').unwrap_or(spec);
    if str0.is_empty() {
        return None;
    }
    let mut s = LimitSpec {
        soft: RLIM_INFINITY,
        hard: RLIM_INFINITY,
        found: 0,
    };

    if str0 == "unlimited" {
        s.found = PRLIMIT_SOFT | PRLIMIT_HARD;
        return Some(s);
    }

    if let Some(rest) = str0.strip_prefix(':') {
        // <:hard>
        if rest != "unlimited" {
            s.hard = parse_strtoull(rest)?;
        }
        s.found |= PRLIMIT_HARD;
        return Some(s);
    }

    // <unlimited...> or <value>/<soft:>
    let rest = if let Some(r) = str0.strip_prefix("unlimited") {
        // soft/hard stay RLIM_INFINITY
        r
    } else {
        let (v, end) = strtoull_prefix(str0)?;
        s.soft = v;
        s.hard = v;
        &str0[end..]
    };
    if rest.is_empty() {
        s.found |= PRLIMIT_SOFT | PRLIMIT_HARD;
    } else if rest == ":" {
        s.found |= PRLIMIT_SOFT;
    } else {
        let hard_str = rest.strip_prefix(':')?;
        s.hard = if hard_str == "unlimited" {
            RLIM_INFINITY
        } else if hard_str.is_empty() {
            return None;
        } else {
            parse_strtoull(hard_str)?
        };
        s.found |= PRLIMIT_SOFT | PRLIMIT_HARD;
    }
    Some(s)
}

/// strtoull base-10 semantics: leading whitespace/sign ok, trailing
/// junk or empty → None. `-` wraps like strtoull (huge → infinity).
fn strtoull_prefix(s: &str) -> Option<(u64, usize)> {
    let t = s.trim_start();
    let offset = s.len() - t.len();
    let (neg, digits) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let digit_len = digits.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digit_len == 0 {
        return None;
    }
    let num_str = &digits[..digit_len];
    // strtoull accumulates modulo 2^64; overflow sets errno → error.
    // Values up to u64::MAX fine; beyond → ERANGE → parse failure.
    let v: u128 = num_str.parse().ok()?;
    if v > u64::MAX as u128 {
        return None;
    }
    let v = v as u64;
    let v = if neg { v.wrapping_neg() } else { v };
    Some((v, offset + (t.len() - digits.len()) + digit_len))
}

fn parse_strtoull(s: &str) -> Option<u64> {
    let (v, end) = strtoull_prefix(s)?;
    // The whole remainder must be consumed.
    let t = s.trim_start();
    let consumed_from_t = end - (s.len() - t.len());
    if consumed_from_t != t.len() {
        return None;
    }
    Some(v)
}

/// One table row: resource + optional modify spec.
pub struct Row {
    /// Resource index into [`RESOURCES`].
    pub res: usize,
    /// `Some(spec)` → set; `None` → query.
    pub spec: Option<LimitSpec>,
}

/// Display width helper (bytes == chars for our ASCII content).
fn cell_width(s: &str) -> usize {
    s.len()
}

/// Escape a cell for `--raw` output.
fn raw_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        if b == b' ' {
            out.push_str("\\x20");
        } else if !(0x20..=0x7e).contains(&b) {
            out.push_str(&format!("\\x{b:02x}"));
        } else {
            out.push(b as char);
        }
    }
    out
}

/// Cell text for a row/column.
fn cell_text(row: &Row, limits: Option<&(u64, u64)>, col: usize) -> String {
    let r = &RESOURCES[row.res];
    match col {
        col::RES => r.name.to_string(),
        col::HELP => r.help.to_string(),
        col::SOFT => match limits {
            Some((cur, _)) if *cur == RLIM_INFINITY => "unlimited".to_string(),
            Some((cur, _)) => cur.to_string(),
            None => String::new(),
        },
        col::HARD => match limits {
            Some((_, max)) if *max == RLIM_INFINITY => "unlimited".to_string(),
            Some((_, max)) => max.to_string(),
            None => String::new(),
        },
        col::UNITS => r.unit.to_string(),
        _ => String::new(),
    }
}

/// Render the limits table (libscols-faithful).
///
/// `rows` are query rows paired with fetched `(soft, hard)` values.
/// Column widths include the header; every column is padded to its
/// width except the last, which is emitted without trailing pad
/// (right-aligned last columns still get leading pad).
pub fn render_table(
    columns: &[usize],
    rows: &[(usize, (u64, u64))],
    noheadings: bool,
    raw: bool,
) -> String {
    let ncols = columns.len();
    if ncols == 0 {
        return String::new();
    }
    let mut out = String::new();

    if raw {
        if !noheadings {
            let heads: Vec<String> = columns.iter().map(|&c| raw_escape(COLUMNS[c].0)).collect();
            out.push_str(&heads.join(" "));
            out.push('\n');
        }
        for (res, lim) in rows {
            let cells: Vec<String> = columns
                .iter()
                .map(|&c| {
                    raw_escape(&cell_text(
                        &Row {
                            res: *res,
                            spec: None,
                        },
                        Some(lim),
                        c,
                    ))
                })
                .collect();
            out.push_str(&cells.join(" "));
            out.push('\n');
        }
        return out;
    }

    // Compute widths: header + every cell.
    let mut widths = vec![0usize; ncols];
    for (i, &c) in columns.iter().enumerate() {
        widths[i] = cell_width(COLUMNS[c].0);
    }
    for (res, lim) in rows {
        for (i, &c) in columns.iter().enumerate() {
            let w = cell_width(&cell_text(
                &Row {
                    res: *res,
                    spec: None,
                },
                Some(lim),
                c,
            ));
            if w > widths[i] {
                widths[i] = w;
            }
        }
    }

    let render_row = |cells: &[String], out: &mut String| {
        for (i, cell) in cells.iter().enumerate() {
            if i > 0 {
                out.push(' ');
            }
            let right = COLUMNS[columns[i]].1;
            let w = widths[i];
            let is_last = i + 1 == cells.len();
            if right {
                // Right-aligned: always pad to width.
                for _ in cell.len()..w {
                    out.push(' ');
                }
                out.push_str(cell);
            } else if is_last {
                // Last column: no trailing pad.
                out.push_str(cell);
            } else {
                out.push_str(cell);
                for _ in cell.len()..w {
                    out.push(' ');
                }
            }
        }
        out.push('\n');
    };

    if !noheadings {
        let heads: Vec<String> = columns.iter().map(|&c| COLUMNS[c].0.to_string()).collect();
        render_row(&heads, &mut out);
    }
    for (res, lim) in rows {
        let cells: Vec<String> = columns
            .iter()
            .map(|&c| {
                cell_text(
                    &Row {
                        res: *res,
                        spec: None,
                    },
                    Some(lim),
                    c,
                )
            })
            .collect();
        render_row(&cells, &mut out);
    }
    out
}

/// `New <NAME> limit for pid <pid>: <cur>:<max>` verbose line.
pub fn verbose_line(name: &str, pid: i32, cur: u64, max: u64) -> String {
    let shown_pid = if pid == 0 {
        unsafe { libc::getpid() }
    } else {
        pid
    };
    let fmt = |v: u64| {
        if v == RLIM_INFINITY {
            "unlimited".to_string()
        } else {
            v.to_string()
        }
    };
    format!(
        "New {name} limit for pid {shown_pid}: <{}:{}>\n",
        fmt(cur),
        fmt(max)
    )
}

/// `failed to execute` + 127, matching `errexec`.
pub fn exec_command(args: &[String]) -> i32 {
    let prog = match CString::new(args[0].as_str()) {
        Ok(c) => c,
        Err(_) => {
            eprintln!("prlimit: failed to execute {}: Invalid argument", args[0]);
            return 127;
        }
    };
    let mut cargs: Vec<CString> = Vec::with_capacity(args.len());
    for a in args {
        match CString::new(a.as_str()) {
            Ok(c) => cargs.push(c),
            Err(_) => {
                eprintln!("prlimit: failed to execute {}: Invalid argument", args[0]);
                return 127;
            }
        }
    }
    let mut argv: Vec<*const libc::c_char> = cargs.iter().map(|c| c.as_ptr()).collect();
    argv.push(std::ptr::null());
    unsafe {
        libc::execvp(prog.as_ptr(), argv.as_ptr());
    }
    let e = io::Error::last_os_error().raw_os_error().unwrap_or(0);
    eprintln!("prlimit: failed to execute {}: {}", args[0], errno_str(e));
    127
}

/// Bare strerror without Rust's "(os error N)" suffix.
pub fn errno_str(e: i32) -> String {
    let s = io::Error::from_raw_os_error(e).to_string();
    s.find(" (os error ")
        .map(|p| s[..p].to_string())
        .unwrap_or(s)
}

/// `strtos32_or_err` equivalent for `-p`.
pub fn parse_pid(s: &str) -> Result<i32, i32> {
    let t = s.trim_start();
    let (neg, digits) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(22);
    }
    let v: i128 = digits.parse().map_err(|_| 34)?;
    let v = if neg { -v } else { v };
    if v < i32::MIN as i128 || v > i32::MAX as i128 {
        return Err(34);
    }
    Ok(v as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_tables_complete() {
        assert_eq!(RESOURCES.len(), 16);
        assert_eq!(RESOURCES[9].name, "NOFILE");
        assert_eq!(short_to_resource('n'), Some(9));
        assert_eq!(short_to_resource('v'), Some(0));
        assert_eq!(long_to_resource("nofile"), Some(9));
        assert_eq!(long_to_resource("SIGPENDING"), Some(14));
        assert_eq!(long_to_resource("bogus"), None);
    }

    #[test]
    fn columns() {
        assert_eq!(column_id("RESOURCE"), Some(col::RES));
        assert_eq!(column_id("description"), Some(col::HELP));
        assert_eq!(column_id("SOFT"), Some(col::SOFT));
        assert_eq!(column_id("RES"), None);
        assert_eq!(COLUMNS.len(), 5);
    }

    #[test]
    fn parse_single_value() {
        let s = parse_limit("1024").unwrap();
        assert_eq!(s.soft, 1024);
        assert_eq!(s.hard, 1024);
        assert_eq!(s.found, PRLIMIT_SOFT | PRLIMIT_HARD);
    }

    #[test]
    fn parse_soft_hard() {
        let s = parse_limit("1024:2048").unwrap();
        assert_eq!((s.soft, s.hard), (1024, 2048));
        assert_eq!(s.found, PRLIMIT_SOFT | PRLIMIT_HARD);
    }

    #[test]
    fn parse_soft_only() {
        let s = parse_limit("512:").unwrap();
        assert_eq!(s.soft, 512);
        assert_eq!(s.found, PRLIMIT_SOFT);
    }

    #[test]
    fn parse_hard_only() {
        let s = parse_limit(":4096").unwrap();
        assert_eq!(s.hard, 4096);
        assert_eq!(s.found, PRLIMIT_HARD);
    }

    #[test]
    fn parse_unlimited() {
        let s = parse_limit("unlimited").unwrap();
        assert_eq!(s.soft, RLIM_INFINITY);
        assert_eq!(s.hard, RLIM_INFINITY);
        assert_eq!(s.found, PRLIMIT_SOFT | PRLIMIT_HARD);
        let s = parse_limit("5:unlimited").unwrap();
        assert_eq!(s.soft, 5);
        assert_eq!(s.hard, RLIM_INFINITY);
    }

    #[test]
    fn parse_equals_strip() {
        // `-n=1024` hands "=1024" to the parser; one '=' is stripped.
        let s = parse_limit("=1024").unwrap();
        assert_eq!(s.soft, 1024);
    }

    #[test]
    fn parse_negative_wraps() {
        // strtoull("-1") wraps to ULLONG_MAX == RLIM_INFINITY.
        let s = parse_limit("-1").unwrap();
        assert_eq!(s.soft, RLIM_INFINITY);
    }

    #[test]
    fn parse_failures() {
        assert!(parse_limit("abc").is_none());
        assert!(parse_limit("1:2:3").is_none());
        assert!(parse_limit("5 ").is_none());
        assert!(parse_limit("").is_none());
        assert!(parse_limit("1G").is_none());
        assert!(parse_limit("soft:").is_none());
        assert!(parse_limit(":unlimited:5").is_none());
    }

    #[test]
    fn table_layout() {
        let rows = vec![(0usize, (RLIM_INFINITY, RLIM_INFINITY)), (9, (1024, 2048))];
        let cols = [col::RES, col::HELP, col::SOFT, col::HARD, col::UNITS];
        let t = render_table(&cols, &rows, false, false);
        let lines: Vec<&str> = t.lines().collect();
        assert_eq!(lines.len(), 3);
        // RESOURCE col width = max(8, "SIGPENDING" not present → 2?) —
        // with only AS/NOFILE rows width = 8 ("RESOURCE") vs 6 (NOFILE).
        assert!(lines[0].starts_with("RESOURCE"));
        assert!(lines[1].contains("address space limit"));
        assert!(lines[2].contains("1024"));
    }

    #[test]
    fn raw_escapes_spaces() {
        let rows = vec![(0usize, (RLIM_INFINITY, RLIM_INFINITY))];
        let cols = [col::RES, col::HELP];
        let t = render_table(&cols, &rows, false, true);
        assert!(t.contains("address\\x20space\\x20limit"));
    }

    #[test]
    fn self_limit_roundtrip() {
        let pid = unsafe { libc::getpid() };
        let (cur, max) = get_limit(pid, RESOURCES[9].rlimit).expect("get NOFILE");
        assert!(cur <= max || (cur == RLIM_INFINITY && max == RLIM_INFINITY));
    }
}
