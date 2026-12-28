// SPDX-License-Identifier: GPL-3.0-or-later
//! prlimit — show or change the resource limits of a process.
//! Port of util-linux `prlimit(1)`.

#![forbid(unsafe_code)]

use sigmaos_prlimit::{
    column_id, errno_str, exec_command, get_limit, long_to_resource, parse_limit, parse_pid,
    render_table, set_limit, short_to_resource, verbose_line, Row, PRLIMIT_HARD, PRLIMIT_SOFT,
    RESOURCES,
};
use std::io::Write;
use std::process::ExitCode;

const USAGE: &str = "\
Usage:
 prlimit [options] [--<resource>=<limit>] [-p PID]
 prlimit [options] [--<resource>=<limit>] COMMAND

Show or change the resource limits of a process.

Options:
 -p, --pid <pid>        process id
 -o, --output <list>    define which output columns to use
     --noheadings       don't print headings
     --raw              use the raw output format
     --verbose          verbose output
 -h, --help             display this help
 -V, --version          display version

Resources:
 -c, --core             maximum size of core files created
 -d, --data             maximum size of a process's data segment
 -e, --nice             maximum nice priority allowed to raise
 -f, --fsize            maximum size of files written by the process
 -i, --sigpending       maximum number of pending signals
 -l, --memlock          maximum size a process may lock into memory
 -m, --rss              maximum resident set size
 -n, --nofile           maximum number of open files
 -q, --msgqueue         maximum bytes in POSIX message queues
 -r, --rtprio           maximum real-time scheduling priority
 -s, --stack            maximum stack size
 -t, --cpu              maximum amount of CPU time in seconds
 -u, --nproc            maximum number of user processes
 -v, --as               size of virtual memory
 -x, --locks            maximum number of file locks
 -y, --rttime           CPU time in microseconds a process scheduled
                        under real-time scheduling

Arguments:
 <limit> is defined as a range soft:hard, soft:, :hard or a value to
         define both limits (e.g. -e=0:10 -r=:10).

Available output columns:
 DESCRIPTION  resource description
    RESOURCE  resource name
        SOFT  soft limit
        HARD  hard limit (ceiling)
       UNITS  units

For more details see prlimit(1).
";

/// Fatal error without Try-help (`err`/`errx` style).
fn errx(msg: String) -> ExitCode {
    eprintln!("prlimit: {msg}");
    ExitCode::from(1)
}

/// Fatal error with strerror suffix.
fn err_errno(msg: String, e: i32) -> ExitCode {
    eprintln!("prlimit: {msg}: {}", errno_str(e));
    ExitCode::from(1)
}

#[derive(Default)]
struct Opts {
    pid: i32,
    /// (resource index, optional attached limit text)
    lims: Vec<(usize, Option<String>)>,
    columns: Vec<usize>,
    noheadings: bool,
    raw: bool,
    verbose: bool,
}

/// Parse `-o` column list (comma-separated, case-insensitive).
fn parse_columns(spec: &str) -> Result<Vec<usize>, String> {
    let mut cols = Vec::new();
    for item in spec.split(',') {
        match column_id(item) {
            Some(id) => cols.push(id),
            None => return Err(format!("unknown column: {item}")),
        }
    }
    Ok(cols)
}

/// getopt_long "+c::d::e::f::i::l::m::n::q::r::s::t::u::v::x::y::p:o:vVh".
/// Resource options take *optional attached* arguments only.
fn parse(args: &[String]) -> Result<Opts, (String, bool)> {
    let mut o = Opts::default();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if !a.starts_with('-') || a == "-" {
            break;
        }
        if a == "--" {
            break;
        }
        if let Some(long) = a.strip_prefix("--") {
            let (name, attached) = match long.split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (long, None),
            };
            // Long resource options: optional_argument → '=' only.
            if let Some(rid) = long_to_resource(name) {
                o.lims.push((rid, attached));
                i += 1;
                continue;
            }
            match name {
                "pid" => {
                    let v = match attached {
                        Some(v) => v,
                        None => {
                            i += 1;
                            if i >= args.len() {
                                return Err((
                                    "option '--pid' requires an argument".to_string(),
                                    true,
                                ));
                            }
                            args[i].clone()
                        }
                    };
                    if o.pid != 0 {
                        return Err(("option --pid may be specified only once".to_string(), false));
                    }
                    match parse_pid(&v) {
                        Ok(p) => o.pid = p,
                        Err(e) => {
                            return Err((
                                if e == 34 {
                                    format!("invalid PID argument: '{v}': {}", errno_str(e))
                                } else {
                                    format!("invalid PID argument: '{v}'")
                                },
                                false,
                            ));
                        }
                    }
                }
                "output" => {
                    let v = match attached {
                        Some(v) => v,
                        None => {
                            i += 1;
                            if i >= args.len() {
                                return Err((
                                    "option '--output' requires an argument".to_string(),
                                    true,
                                ));
                            }
                            args[i].clone()
                        }
                    };
                    match parse_columns(&v) {
                        Ok(c) => o.columns = c,
                        Err(e) => return Err((e, false)),
                    }
                }
                "noheadings" => {
                    if attached.is_some() {
                        return Err((
                            "option '--noheadings' doesn't allow an argument".to_string(),
                            true,
                        ));
                    }
                    o.noheadings = true;
                }
                "raw" => {
                    if attached.is_some() {
                        return Err(("option '--raw' doesn't allow an argument".to_string(), true));
                    }
                    o.raw = true;
                }
                "verbose" => {
                    if attached.is_some() {
                        return Err((
                            "option '--verbose' doesn't allow an argument".to_string(),
                            true,
                        ));
                    }
                    o.verbose = true;
                }
                "help" => {
                    if attached.is_some() {
                        return Err((
                            "option '--help' doesn't allow an argument".to_string(),
                            true,
                        ));
                    }
                    print!("{USAGE}");
                    let _ = std::io::stdout().flush();
                    std::process::exit(0);
                }
                "version" => {
                    if attached.is_some() {
                        return Err((
                            "option '--version' doesn't allow an argument".to_string(),
                            true,
                        ));
                    }
                    println!("prlimit from util-linux 2.41.3");
                    std::process::exit(0);
                }
                _ => {
                    return Err((format!("unrecognized option '--{name}'"), true));
                }
            }
        } else {
            // Short cluster; resource letters take optional attached
            // args (rest of cluster), p/o take required args.
            let chars: Vec<char> = a[1..].chars().collect();
            let mut j = 0;
            while j < chars.len() {
                let ch = chars[j];
                if let Some(rid) = short_to_resource(ch) {
                    let rest: String = chars[j + 1..].iter().collect();
                    o.lims
                        .push((rid, if rest.is_empty() { None } else { Some(rest) }));
                    j = chars.len();
                } else {
                    match ch {
                        'p' | 'o' => {
                            let rest: String = chars[j + 1..].iter().collect();
                            let v = if !rest.is_empty() {
                                rest
                            } else {
                                i += 1;
                                if i >= args.len() {
                                    return Err((
                                        format!("option requires an argument -- '{ch}'"),
                                        true,
                                    ));
                                }
                                args[i].clone()
                            };
                            if ch == 'p' {
                                if o.pid != 0 {
                                    return Err((
                                        "option --pid may be specified only once".to_string(),
                                        false,
                                    ));
                                }
                                match parse_pid(&v) {
                                    Ok(p) => o.pid = p,
                                    Err(e) => {
                                        return Err((
                                            if e == 34 {
                                                format!(
                                                    "invalid PID argument: '{v}': {}",
                                                    errno_str(e)
                                                )
                                            } else {
                                                format!("invalid PID argument: '{v}'")
                                            },
                                            false,
                                        ));
                                    }
                                }
                            } else {
                                match parse_columns(&v) {
                                    Ok(c) => o.columns = c,
                                    Err(e) => return Err((e, false)),
                                }
                            }
                            j = chars.len();
                        }
                        'V' => {
                            println!("prlimit from util-linux 2.41.3");
                            std::process::exit(0);
                        }
                        'h' => {
                            print!("{USAGE}");
                            let _ = std::io::stdout().flush();
                            std::process::exit(0);
                        }
                        _ => {
                            return Err((format!("invalid option -- '{ch}'"), true));
                        }
                    }
                }
                j += 1;
            }
        }
        i += 1;
    }
    Ok(o)
}

/// First non-option operand index (options stop at first operand or
/// after `--`).
fn operand_index(args: &[String]) -> usize {
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--" {
            return i + 1;
        }
        if !a.starts_with('-') || a == "-" {
            return i;
        }
        if let Some(stripped) = a.strip_prefix("--") {
            let name = stripped.split('=').next().unwrap_or("");
            // pid/output consume a separate arg when no '=' attached.
            if matches!(name, "pid" | "output") && !stripped.contains('=') {
                i += 2;
            } else {
                i += 1;
            }
        } else {
            let chars: Vec<char> = a[1..].chars().collect();
            let mut j = 0;
            let mut consumed = false;
            while j < chars.len() {
                let ch = chars[j];
                if ch == 'p' || ch == 'o' {
                    if j + 1 == chars.len() {
                        consumed = true;
                    }
                    j = chars.len();
                } else {
                    j += 1;
                }
            }
            i += if consumed { 2 } else { 1 };
        }
    }
    i
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let opts = match parse(&argv) {
        Ok(o) => o,
        Err((e, th)) => {
            eprintln!("prlimit: {e}");
            if th {
                eprintln!("Try 'prlimit --help' for more information.");
            }
            return ExitCode::from(1);
        }
    };

    let optind = operand_index(&argv);
    let operands = &argv[optind.min(argv.len())..];

    if !operands.is_empty() && opts.pid != 0 {
        return errx("options --pid and COMMAND are mutually exclusive".to_string());
    }

    // Default columns.
    let columns = if opts.columns.is_empty() {
        vec![0, 1, 2, 3, 4]
    } else {
        opts.columns.clone()
    };

    // Build the work list: explicit resources or all 16.
    let mut rows: Vec<Row> = Vec::new();
    if opts.lims.is_empty() {
        for rid in 0..RESOURCES.len() {
            rows.push(Row {
                res: rid,
                spec: None,
            });
        }
    } else {
        for (rid, text) in &opts.lims {
            let spec = match text {
                Some(t) => match parse_limit(t) {
                    Some(s) => Some(s),
                    None => {
                        return errx(format!("failed to parse {} limit", RESOURCES[*rid].name));
                    }
                },
                None => None,
            };
            rows.push(Row { res: *rid, spec });
        }
    }

    // Accumulated stdout (verbose lines + table). The reference
    // printf()s into a fully-buffered stdout that execvp never
    // flushes — content only survives on normal exit or exec failure.
    let mut out_buf = String::new();
    let mut query_rows: Vec<(usize, (u64, u64))> = Vec::new();

    for row in &rows {
        match &row.spec {
            Some(spec) => {
                let res = &RESOURCES[row.res];
                let mut cur = spec.soft;
                let mut max = spec.hard;
                if spec.found != (PRLIMIT_SOFT | PRLIMIT_HARD) {
                    // Fill the unspecified side from the current limit.
                    match get_limit(opts.pid, res.rlimit) {
                        Ok((oc, om)) => {
                            if spec.found & PRLIMIT_SOFT == 0 {
                                cur = oc;
                            }
                            if spec.found & PRLIMIT_HARD == 0 {
                                max = om;
                            }
                        }
                        Err(e) => {
                            print!("{out_buf}");
                            let _ = std::io::stdout().flush();
                            return err_errno(format!("failed to get old {} limit", res.name), e);
                        }
                    }
                }
                if cur > max && !(cur == u64::MAX && max == u64::MAX) {
                    print!("{out_buf}");
                    let _ = std::io::stdout().flush();
                    return errx(format!(
                        "the soft limit {} cannot exceed the hard limit",
                        res.name
                    ));
                }
                if opts.verbose {
                    out_buf.push_str(&verbose_line(res.name, opts.pid, cur, max));
                }
                if let Err(e) = set_limit(opts.pid, res.rlimit, cur, max) {
                    print!("{out_buf}");
                    let _ = std::io::stdout().flush();
                    return err_errno(format!("failed to set the {} resource limit", res.name), e);
                }
            }
            None => match get_limit(opts.pid, RESOURCES[row.res].rlimit) {
                Ok(lim) => query_rows.push((row.res, lim)),
                Err(e) => {
                    print!("{out_buf}");
                    let _ = std::io::stdout().flush();
                    return err_errno(
                        format!(
                            "failed to get the {} resource limit",
                            RESOURCES[row.res].name
                        ),
                        e,
                    );
                }
            },
        }
    }

    if !query_rows.is_empty() {
        out_buf.push_str(&render_table(
            &columns,
            &query_rows,
            opts.noheadings,
            opts.raw,
        ));
    }

    if !operands.is_empty() {
        // exec mode: table/verbose output is lost on success.
        let rc = exec_command(operands);
        if rc != 0 {
            print!("{out_buf}");
            let _ = std::io::stdout().flush();
        }
        return ExitCode::from(rc as u8);
    }

    print!("{out_buf}");
    let _ = std::io::stdout().flush();
    ExitCode::from(0)
}
