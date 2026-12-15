//! basenc-family — base32/base64/basenc encode/decode.
//!
//! Faithful port of GNU coreutils 9.4 `src/basenc.c` plus the gnulib
//! `lib/base32.c` and `lib/base64.c` encode/decode-context engines.
//! One engine serves all three programs; `BaseKind` selects the
//! alphabet/codec exactly like the C `BASE_TYPE` compile-time switch.

use std::os::unix::ffi::OsStrExt;

// ------------------------------------------------------------------
// diagnostics / quoting (same engine as SigmaOS-stty)
// ------------------------------------------------------------------

fn progname() -> Vec<u8> {
    std::env::args_os()
        .next()
        .map(|a| a.as_os_str().as_bytes().to_vec())
        .unwrap_or_else(|| b"basenc".to_vec())
}

fn progname_str() -> String {
    String::from_utf8_lossy(&progname()).into_owned()
}

fn err_str(e: i32) -> String {
    unsafe {
        let p = libc::strerror(e);
        if p.is_null() {
            return format!("Unknown error {e}");
        }
        std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()
    }
}

/// error(status, errno, fmt): "{prog}: {msg}" + optional ": {err}".
pub fn error_msg(msg: &str, err: Option<i32>) -> String {
    match err {
        Some(e) if e != 0 => format!("{}: {}: {}", progname_str(), msg, err_str(e)),
        _ => format!("{}: {}", progname_str(), msg),
    }
}

/// quotef: shell_escape (quote only when needed).
pub fn quotef(s: &[u8]) -> String {
    let needs = s.iter().any(|&b| {
        !(b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'_' | b'-' | b'.' | b'/' | b':' | b'@' | b'%' | b'+' | b',' | b'='
            ))
    });
    if !needs && !s.is_empty() {
        return String::from_utf8_lossy(s).into_owned();
    }
    quoteaf(s)
}

// ------------------------------------------------------------------
// quotearg (locale / shell-escape styles) — same engine as siblings
// ------------------------------------------------------------------

fn utf8_locale() -> bool {
    use std::sync::OnceLock;
    static CACHE: OnceLock<bool> = OnceLock::new();
    *CACHE.get_or_init(|| unsafe {
        libc::setlocale(libc::LC_ALL, b"\0".as_ptr() as *const libc::c_char);
        let cs = libc::nl_langinfo(libc::CODESET);
        if cs.is_null() {
            return false;
        }
        let s = std::ffi::CStr::from_ptr(cs).to_string_lossy();
        s.eq_ignore_ascii_case("UTF-8") || s.eq_ignore_ascii_case("UTF8")
    })
}

fn utf8_decode(b: &[u8]) -> Option<(char, usize)> {
    let b0 = *b.first()?;
    if b0 < 0x80 {
        return Some((b0 as char, 1));
    }
    let (cp, len) = if b0 & 0xe0 == 0xc0 {
        (b0 as u32 & 0x1f, 2)
    } else if b0 & 0xf0 == 0xe0 {
        (b0 as u32 & 0x0f, 3)
    } else if b0 & 0xf8 == 0xf0 {
        (b0 as u32 & 0x07, 4)
    } else if b0 & 0xfc == 0xf8 {
        (b0 as u32 & 0x03, 5)
    } else if b0 & 0xfe == 0xfc {
        (b0 as u32 & 0x01, 6)
    } else {
        return None;
    };
    if b.len() < len {
        return None;
    }
    let mut cp = cp;
    for &x in &b[1..len] {
        if x & 0xc0 != 0x80 {
            return None;
        }
        cp = (cp << 6) | (x as u32 & 0x3f);
    }
    let min = match len {
        2 => 0x80,
        3 => 0x800,
        4 => 0x10000,
        5 => 0x200000,
        _ => 0x4000000,
    };
    if cp < min || cp > 0x7fffffff || (0xd800..=0xdfff).contains(&cp) {
        return None;
    }
    char::from_u32(cp).map(|c| (c, len))
}

/// locale_quoting_style via quote(): ‘x’ in UTF-8 locales, 'x' otherwise.
pub fn quote(s: &[u8]) -> String {
    let utf8 = utf8_locale();
    let (l, r) = if utf8 {
        ('\u{2018}', '\u{2019}')
    } else {
        ('\'', '\'')
    };
    let mut out = String::new();
    out.push(l);
    let mut i = 0usize;
    while i < s.len() {
        let b = s[i];
        match b {
            0x07 => out.push_str("\\a"),
            0x08 => out.push_str("\\b"),
            b'\t' => out.push_str("\\t"),
            b'\n' => out.push_str("\\n"),
            0x0b => out.push_str("\\v"),
            0x0c => out.push_str("\\f"),
            b'\r' => out.push_str("\\r"),
            b'\\' => out.push_str("\\\\"),
            0x20..=0x7e => out.push(b as char),
            _ => {
                if utf8 {
                    if let Some((ch, len)) = utf8_decode(&s[i..]) {
                        if len > 1 && !ch.is_control() {
                            out.push(ch);
                            i += len;
                            continue;
                        }
                    }
                }
                out.push_str(&format!("\\{:03o}", b));
            }
        }
        i += 1;
    }
    out.push(r);
    out
}

/// shell_escape_always_quoting_style via quoteaf().
pub fn quoteaf(s: &[u8]) -> String {
    let utf8 = utf8_locale();
    let printable = |b: u8| (0x20..=0x7e).contains(&b);
    let mut needs_ansi = false;
    let mut i = 0usize;
    while i < s.len() {
        let b = s[i];
        if printable(b) && b != b'\'' {
            i += 1;
            continue;
        }
        if utf8 && b >= 0x80 {
            if let Some((ch, len)) = utf8_decode(&s[i..]) {
                if len > 1 && !ch.is_control() {
                    i += len;
                    continue;
                }
            }
        }
        if b == b'\'' {
            i += 1;
            continue;
        }
        needs_ansi = true;
        break;
    }
    if !needs_ansi {
        let has_squote = s.contains(&b'\'');
        let has_dq_special = s
            .iter()
            .any(|&b| matches!(b, b'"' | b'$' | b'`' | b'\\' | b'!'));
        if has_squote && !has_dq_special {
            let mut out = String::from("\"");
            for &b in s {
                match b {
                    b'"' | b'$' | b'`' | b'\\' | b'!' => {
                        out.push('\\');
                        out.push(b as char);
                    }
                    _ => out.push(b as char),
                }
            }
            out.push('"');
            return out;
        }
        let mut out = String::from("'");
        for &b in s {
            if b == b'\'' {
                out.push_str("'\\''");
            } else {
                out.push(b as char);
            }
        }
        out.push('\'');
        return out;
    }
    let ansi_escape = |out: &mut String, b: u8| match b {
        0x07 => out.push_str("\\a"),
        0x08 => out.push_str("\\b"),
        b'\t' => out.push_str("\\t"),
        b'\n' => out.push_str("\\n"),
        0x0b => out.push_str("\\v"),
        0x0c => out.push_str("\\f"),
        b'\r' => out.push_str("\\r"),
        b'\\' => out.push_str("\\\\"),
        b'\'' => out.push_str("\\'"),
        _ => out.push_str(&format!("\\{:03o}", b)),
    };
    let mut out = String::new();
    let mut i = 0usize;
    while i < s.len() {
        let b = s[i];
        let simple = printable(b)
            || b == b'\''
            || (utf8
                && b >= 0x80
                && utf8_decode(&s[i..])
                    .map(|(ch, _)| !ch.is_control())
                    .unwrap_or(false));
        if simple {
            let mut j = i;
            while j < s.len() {
                let b2 = s[j];
                let ok = printable(b2)
                    || b2 == b'\''
                    || (utf8
                        && b2 >= 0x80
                        && utf8_decode(&s[j..])
                            .map(|(ch, len)| !ch.is_control() && len > 1)
                            .unwrap_or(false));
                if !ok {
                    break;
                }
                if b2 >= 0x80 {
                    if let Some((_, l)) = utf8_decode(&s[j..]) {
                        j += l;
                    } else {
                        j += 1;
                    }
                } else {
                    j += 1;
                }
            }
            if i == 0 {
                out.push('\'');
            }
            let start = i;
            i = j;
            out.push('\'');
            out.push_str(&String::from_utf8_lossy(&s[start..i]));
            out.push('\'');
            continue;
        }
        out.push_str("$'");
        ansi_escape(&mut out, b);
        i += 1;
        while i < s.len() {
            let b2 = s[i];
            let is_simple = printable(b2)
                || b2 == b'\''
                || (utf8
                    && b2 >= 0x80
                    && utf8_decode(&s[i..])
                        .map(|(ch, _)| !ch.is_control())
                        .unwrap_or(false));
            if is_simple {
                break;
            }
            ansi_escape(&mut out, b2);
            i += 1;
        }
    }
    out
}

// ------------------------------------------------------------------
// pwd — faithful port of GNU coreutils 9.4 src/pwd.c
// ------------------------------------------------------------------

use std::os::unix::fs::{DirEntryExt, MetadataExt};
use std::path::Path;

#[derive(Clone, Copy)]
struct DevIno {
    dev: u64,
    ino: u64,
}

fn stat_dev_ino(md: &std::fs::Metadata) -> DevIno {
    DevIno {
        dev: md.dev(),
        ino: md.ino(),
    }
}

fn same_inode(a: DevIno, b: DevIno) -> bool {
    a.dev == b.dev && a.ino == b.ino
}

/// errno string without Rust's "(os error N)" suffix.
/// error(status, errno, fmt, args) — prints and exits.
fn error_errno(msg: &str, err: Option<i32>) -> ! {
    eprintln!("{}", error_msg(msg, err));
    std::process::exit(1);
}

fn error_noerrno(msg: &str) -> ! {
    eprintln!("{}", error_msg(msg, None));
    std::process::exit(1);
}

fn nth_parent(n: usize) -> Vec<u8> {
    // "../" * n with trailing '/' trimmed
    let mut s = String::with_capacity(n * 3);
    for _ in 0..n {
        s.push_str("../");
    }
    s.pop();
    s.into_bytes()
}

struct FileName {
    s: Vec<u8>,
}

impl FileName {
    fn new() -> Self {
        FileName { s: Vec::new() }
    }
    /// file_name_prepend: prepend "/" + s.
    fn prepend(&mut self, s: &[u8]) {
        let mut v = Vec::with_capacity(s.len() + 1 + self.s.len());
        v.push(b'/');
        v.extend_from_slice(s);
        v.extend_from_slice(&self.s);
        self.s = v;
    }
}

/// find_dir_entry: scan ".." for the entry matching dot_sb, chdir into
/// it, prepend its name.  Exits nonzero on error (like the C version).
fn find_dir_entry(dot_sb: &mut DevIno, file_name: &mut FileName, parent_height: usize) {
    let np = nth_parent(parent_height);
    let npq = quote(&np);

    let dir = match std::fs::read_dir("..") {
        Ok(d) => d,
        Err(e) => error_errno(&format!("cannot open directory {}", npq), e.raw_os_error()),
    };

    if std::env::set_current_dir("..").is_err() {
        let e = std::io::Error::last_os_error();
        error_errno(&format!("failed to chdir to {}", npq), e.raw_os_error());
    }

    let parent_md = match std::fs::metadata(".") {
        Ok(m) => m,
        Err(e) => error_errno(&format!("failed to stat {}", npq), e.raw_os_error()),
    };
    let parent_sb = stat_dev_ino(&parent_md);
    let use_lstat = parent_sb.dev != dot_sb.dev;

    let mut found = false;
    for entry in dir {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                error_errno(&format!("reading directory {}", npq), e.raw_os_error());
            }
        };
        let name = entry.file_name();
        let ino = entry.ino();
        let mut ent_dev = 0u64;
        let mut ent_ino = ino;
        if use_lstat {
            // lstat(d_name) relative to the new (parent) cwd
            match std::fs::symlink_metadata(Path::new(&name)) {
                Ok(m) => {
                    ent_dev = m.dev();
                    ent_ino = m.ino();
                }
                Err(_) => continue, // skip entries we can't stat
            }
        }
        if ent_ino != dot_sb.ino {
            continue;
        }
        if !use_lstat || ent_dev == dot_sb.dev {
            file_name.prepend(name.as_bytes());
            found = true;
            break;
        }
    }

    if !found {
        error_noerrno(&format!(
            "couldn't find directory entry in {} with matching i-node",
            npq
        ));
    }
    *dot_sb = parent_sb;
}

/// robust_getcwd: walk up via ".." dirent i-node matching.
fn robust_getcwd(file_name: &mut FileName) {
    let mut height = 1usize;
    let root_md = match std::fs::metadata("/") {
        Ok(m) => m,
        Err(e) => error_errno("failed to get attributes of '/'", e.raw_os_error()),
    };
    let root_sb = stat_dev_ino(&root_md);

    let mut dot_sb = {
        let m = match std::fs::metadata(".") {
            Ok(m) => m,
            Err(e) => error_errno("failed to stat '.'", e.raw_os_error()),
        };
        stat_dev_ino(&m)
    };

    while !same_inode(dot_sb, root_sb) {
        find_dir_entry(&mut dot_sb, file_name, height);
        height += 1;
    }

    if file_name.s.is_empty() {
        file_name.prepend(b"");
    }
}

/// logical_getcwd: validate $PWD and confirm it names the same inode.
fn logical_getcwd() -> Option<Vec<u8>> {
    let wd = std::env::var_os("PWD")?;
    let wdb = wd.as_bytes();
    if wdb.first() != Some(&b'/') {
        return None;
    }
    // reject any "/." or "/.." path component
    let mut p = 0usize;
    while let Some(pos) = find_sub(&wdb[p..], b"/.") {
        let i = p + pos;
        let p2 = wdb.get(i + 2).copied();
        let p3 = wdb.get(i + 3).copied();
        if p2.is_none()
            || p2 == Some(b'/')
            || (p2 == Some(b'.') && (p3.is_none() || p3 == Some(b'/')))
        {
            return None;
        }
        p = i + 1;
    }
    // system-call validation: stat(wd) must equal stat(".")
    let st1 = std::fs::metadata(Path::new(&wd)).ok()?;
    let st2 = std::fs::metadata(".").ok()?;
    if same_inode(stat_dev_ino(&st1), stat_dev_ino(&st2)) {
        Some(wdb.to_vec())
    } else {
        None
    }
}

fn find_sub(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Run pwd.  Returns exit code.
pub fn run() -> i32 {
    let args: Vec<Vec<u8>> = std::env::args_os()
        .skip(1)
        .map(|a| a.as_os_str().as_bytes().to_vec())
        .collect();

    // getopt_long("LP", {logical,physical,help,version}) with permutation
    let mut logical = std::env::var_os("POSIXLY_CORRECT").is_some();
    let mut i = 0usize;
    let mut operands = 0usize;
    while i < args.len() {
        let a = &args[i];
        if a == b"--" {
            operands += args.len() - i - 1;
            break;
        } else if a.starts_with(b"--") {
            // getopt_long: unique-prefix matching on the long table
            let body = &a[2..];
            let (name, has_eq) = match body.iter().position(|&c| c == b'=') {
                Some(p) => (&body[..p], true),
                None => (body, false),
            };
            const LONGS: &[&[u8]] = &[b"logical", b"physical", b"help", b"version"];
            let mut chosen: Option<&'static [u8]> = None;
            let mut ambiguous = false;
            for l in LONGS {
                if l.starts_with(name) {
                    if chosen == Some(*l) {
                        continue;
                    }
                    if chosen.is_some() {
                        ambiguous = true;
                    }
                    chosen = Some(l);
                }
            }
            // exact match wins over prefix ambiguity
            if ambiguous && !LONGS.contains(&name) {
                let mut poss = String::new();
                for l in LONGS.iter().filter(|l| l.starts_with(name)) {
                    poss.push_str(&format!(" '--{}'", String::from_utf8_lossy(l)));
                }
                eprintln!(
                    "{}: option '{}' is ambiguous; possibilities:{}",
                    progname_str(),
                    String::from_utf8_lossy(a),
                    poss
                );
                return usage_error();
            }
            if ambiguous {
                chosen = None;
            }
            match chosen {
                Some(b"logical") | Some(b"physical") => {
                    if has_eq {
                        eprintln!(
                            "{}: option '--{}' doesn't allow an argument",
                            progname_str(),
                            String::from_utf8_lossy(chosen.unwrap())
                        );
                        return usage_error();
                    }
                    logical = chosen == Some(b"logical");
                }
                Some(b"help") => {
                    if has_eq {
                        eprintln!(
                            "{}: option '--help' doesn't allow an argument",
                            progname_str()
                        );
                        return usage_error();
                    }
                    print!("{}", help_text());
                    return 0;
                }
                Some(b"version") => {
                    if has_eq {
                        eprintln!(
                            "{}: option '--version' doesn't allow an argument",
                            progname_str()
                        );
                        return usage_error();
                    }
                    print!("{}", version_text());
                    return 0;
                }
                _ => {
                    eprintln!(
                        "{}: unrecognized option '--{}'",
                        progname_str(),
                        String::from_utf8_lossy(name)
                    );
                    return usage_error();
                }
            }
        } else if a.first() == Some(&b'-') && a.len() > 1 {
            // short option cluster: L or P (no args)
            for &c in &a[1..] {
                match c {
                    b'L' => logical = true,
                    b'P' => logical = false,
                    _ => {
                        eprintln!(
                            "{}: invalid option -- '{}'",
                            progname_str(),
                            (c as char).escape_default()
                        );
                        eprintln!("Try '{} --help' for more information.", progname_str());
                        return 1;
                    }
                }
            }
        } else {
            operands += 1;
        }
        i += 1;
    }

    if operands > 0 {
        eprintln!("{}: ignoring non-option arguments", progname_str());
    }

    if logical {
        if let Some(wd) = logical_getcwd() {
            println!("{}", String::from_utf8_lossy(&wd));
            return 0;
        }
    }

    match std::env::current_dir() {
        Ok(p) => {
            println!("{}", p.display());
            0
        }
        Err(_) => {
            let mut fn_ = FileName::new();
            robust_getcwd(&mut fn_);
            let s = String::from_utf8_lossy(&fn_.s).into_owned();
            println!("{}", s);
            0
        }
    }
}

fn usage_error() -> i32 {
    eprintln!("Try '{} --help' for more information.", progname_str());
    1
}

fn help_text() -> String {
    let p = progname_str();
    let mut s = String::new();
    s.push_str(&format!("Usage: {p} [OPTION]...\n"));
    s.push_str("Print the full filename of the current working directory.\n\n");
    s.push_str("  -L, --logical   use PWD from environment, even if it contains symlinks\n");
    s.push_str("  -P, --physical  avoid all symlinks\n");
    s.push_str("      --help        display this help and exit\n");
    s.push_str("      --version     output version information and exit\n\n");
    s.push_str("If no option is specified, -P is assumed.\n\n");
    s.push_str("NOTE: your shell may have its own version of pwd, which usually supersedes\n");
    s.push_str("the version described here.  Please refer to your shell's documentation\n");
    s.push_str("for details about the options it supports.\n\n");
    s.push_str("GNU coreutils online help: <https://www.gnu.org/software/coreutils/>\n");
    s.push_str("Full documentation <https://www.gnu.org/software/coreutils/pwd>\n");
    s.push_str("or available locally via: info '(coreutils) pwd invocation'\n");
    s
}

fn version_text() -> String {
    String::from(
        "pwd (SigmaOS) 0.1.0\n\
Copyright (C) 2026 SigmaOS Contributors.\n\
License GPLv3+: GNU GPL version 3 or later <https://gnu.org/licenses/gpl.html>.\n\
This is free software: you are free to change and redistribute it.\n\
There is NO WARRANTY, to the extent permitted by law.\n\
\n\
Written by Jim Meyering.\n",
    )
}
