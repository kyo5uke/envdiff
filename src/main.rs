//! envdiff — .env と .env.example のズレを検出する CLI。

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("envdiff: error: {e}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<ExitCode, String> {
    let args = Args::parse(std::env::args().skip(1))?;

    if args.help {
        print_help();
        return Ok(ExitCode::SUCCESS);
    }
    if args.version {
        println!("envdiff {VERSION}");
        return Ok(ExitCode::SUCCESS);
    }

    let palette = color::Palette::new(args.no_color);

    // example 側は「あるべきキー」の正本なので、無ければエラーにする。
    let example_src = fs::read_to_string(&args.example)
        .map_err(|e| format!("cannot read example file '{}': {e}", args.example))?;

    // .env が無いのも立派な情報。documented なキーが全部未設定という意味なので空扱いにする。
    let env_src = match fs::read_to_string(&args.env) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            eprintln!(
                "{} '{}' not found — treating it as empty (every key counts as missing)",
                palette.yellow("note:"),
                args.env
            );
            String::new()
        }
        Err(e) => return Err(format!("cannot read env file '{}': {e}", args.env)),
    };

    let example = parse_env(&example_src);
    let envf = parse_env(&env_src);
    let report = diff(&example, &envf);

    let env_values: BTreeMap<&str, &str> = envf
        .iter()
        .map(|e| (e.key.as_str(), e.value.as_str()))
        .collect();

    print_report(&report, &env_values, &args, &palette);

    if args.fix && !report.extra.is_empty() {
        apply_fix(&args.example, &report.extra)
            .map_err(|e| format!("--fix failed to write '{}': {e}", args.example))?;
        println!(
            "\n{} added {} undocumented key(s) to {}",
            palette.green("fixed:"),
            report.extra.len(),
            palette.cyan(&args.example)
        );
    }

    // ドリフトとみなす条件。未文書化キー (extra) は --strict のときだけ失敗扱い。
    let drift = !report.missing.is_empty()
        || !report.empty.is_empty()
        || (args.strict && !report.extra.is_empty());

    if args.ci && drift {
        return Ok(ExitCode::from(1));
    }
    Ok(ExitCode::SUCCESS)
}

// dotenv 形式のパース

/// `KEY=value` 1 件分。value はクオートを外した後の文字列で、空文字もありうる。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub key: String,
    pub value: String,
}

/// dotenv 形式のテキストを、出現順を保ったままパースする。
///
/// 空行と `#` コメントは飛ばし、先頭の `export` を許容する。クオートは外し、
/// クオート無しの値に付いた末尾の ` # ...` はコメントとして落とす。
pub fn parse_env(content: &str) -> Vec<Entry> {
    // Windows のエディタが付ける UTF-8 BOM を先頭から剥がす。
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);

    let mut out = Vec::new();
    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // `export KEY=...`（スペースでもタブでも、複数でも）を許容する。
        let line = match line.strip_prefix("export") {
            Some(rest) if rest.starts_with(char::is_whitespace) => rest.trim_start(),
            _ => line,
        };
        let Some(eq) = line.find('=') else { continue };
        let key = line[..eq].trim().to_string();
        if !is_valid_key(&key) {
            continue;
        }
        let value = unquote_value(line[eq + 1..].trim());
        out.push(Entry { key, value });
    }
    out
}

/// キーとして妥当か。`[A-Za-z_][A-Za-z0-9_]*` のみ通す（URL 等のゴミを弾くため）。
fn is_valid_key(key: &str) -> bool {
    let mut chars = key.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    // 先頭は検証済みなので、残りだけ見ればよい。
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// 値の前後のクオートを外す。クオート無しなら ` #` 以降をコメントとして切る。
fn unquote_value(v: &str) -> String {
    let v = v.trim();
    let bytes = v.as_bytes();
    if v.len() >= 2 {
        let (first, last) = (bytes[0], bytes[v.len() - 1]);
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            return v[1..v.len() - 1].to_string();
        }
    }
    // クオート無しの値では ` #` から後ろを行コメントとみなす。
    if let Some(idx) = v.find(" #") {
        return v[..idx].trim().to_string();
    }
    v.to_string()
}

/// .env が .env.example からズレる 3 パターン。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct DiffReport {
    /// example にあるのに env に無い（設定し忘れ）。
    pub missing: Vec<String>,
    /// example に定義されているが env で値が空。
    pub empty: Vec<String>,
    /// env にあるが example に書かれていない（example が古い）。
    pub extra: Vec<String>,
}

pub fn diff(example: &[Entry], envf: &[Entry]) -> DiffReport {
    let env_keys: BTreeSet<&str> = envf.iter().map(|e| e.key.as_str()).collect();
    let example_keys: BTreeSet<&str> = example.iter().map(|e| e.key.as_str()).collect();

    let mut report = DiffReport::default();

    let mut seen = BTreeSet::new();
    for e in example {
        if !env_keys.contains(e.key.as_str()) && seen.insert(e.key.as_str()) {
            report.missing.push(e.key.clone());
        }
    }

    // empty は「example に定義されたキー」に限る。未文書化かつ空のキーは extra 側だけで扱う。
    let (mut seen_empty, mut seen_extra) = (BTreeSet::new(), BTreeSet::new());
    for e in envf {
        if e.value.is_empty()
            && example_keys.contains(e.key.as_str())
            && seen_empty.insert(e.key.as_str())
        {
            report.empty.push(e.key.clone());
        }
        if !example_keys.contains(e.key.as_str()) && seen_extra.insert(e.key.as_str()) {
            report.extra.push(e.key.clone());
        }
    }
    report
}

// 出力

/// 値を伏せる。空かどうかだけ区別し、長さは漏らさない（非空は固定長マスク）。
fn mask(value: &str, show: bool) -> String {
    if show {
        return value.to_string();
    }
    if value.is_empty() {
        "(empty)".to_string()
    } else {
        "********".to_string()
    }
}

fn print_report(
    report: &DiffReport,
    env_values: &BTreeMap<&str, &str>,
    args: &Args,
    p: &color::Palette,
) {
    println!(
        "{} {} {} {}",
        p.bold("envdiff"),
        p.cyan(&args.example),
        p.dim("\u{2194}"),
        p.cyan(&args.env)
    );

    if report.missing.is_empty() && report.empty.is_empty() && report.extra.is_empty() {
        println!(
            "\n{} {} is in sync with {}",
            p.green("\u{2713}"),
            args.env,
            args.example
        );
        return;
    }

    if !report.missing.is_empty() {
        println!(
            "\n  {} (defined in {} but absent from {}):",
            p.red(&format!("Missing in {}", args.env)),
            args.example,
            args.env
        );
        for k in &report.missing {
            println!("    {} {}", p.red("-"), k);
        }
    }

    if !report.empty.is_empty() {
        println!(
            "\n  {}:",
            p.yellow(&format!("Empty values in {}", args.env))
        );
        for k in &report.empty {
            println!("    {} {}", p.yellow("\u{2205}"), k);
        }
    }

    if !report.extra.is_empty() {
        let head = format!("Undocumented in {} (present in {})", args.example, args.env);
        println!("\n  {}:", p.cyan(&head));
        for k in &report.extra {
            let v = env_values.get(k.as_str()).copied().unwrap_or("");
            println!(
                "    {} {} = {}",
                p.cyan("+"),
                k,
                p.dim(&mask(v, args.show_values))
            );
        }
    }

    println!(
        "\n  {} {} missing, {} empty, {} undocumented",
        p.bold("Summary:"),
        report.missing.len(),
        report.empty.len(),
        report.extra.len()
    );
}

/// extra なキー（example に無いキー）を雛形として .env.example の末尾に追記する。
fn apply_fix(example_path: &str, extra: &[String]) -> std::io::Result<()> {
    let mut content = fs::read_to_string(example_path)?;
    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }
    content.push_str("\n# Added by `envdiff --fix`\n");
    for key in extra {
        content.push_str(key);
        content.push_str("=\n");
    }
    fs::write(example_path, content)
}

// 引数パース

#[derive(Debug)]
struct Args {
    example: String,
    env: String,
    ci: bool,
    strict: bool,
    fix: bool,
    show_values: bool,
    no_color: bool,
    help: bool,
    version: bool,
}

impl Args {
    fn parse(mut argv: impl Iterator<Item = String>) -> Result<Args, String> {
        let mut args = Args {
            example: String::new(),
            env: String::new(),
            ci: false,
            strict: false,
            fix: false,
            show_values: false,
            no_color: false,
            help: false,
            version: false,
        };
        let mut positionals: Vec<String> = Vec::new();

        while let Some(arg) = argv.next() {
            match arg.as_str() {
                "-h" | "--help" => args.help = true,
                "-V" | "--version" => args.version = true,
                "--ci" => args.ci = true,
                "--strict" => args.strict = true,
                "--fix" => args.fix = true,
                "--show-values" => args.show_values = true,
                "--no-color" => args.no_color = true,
                "--example" => {
                    args.example = argv.next().ok_or("--example requires a file path")?;
                }
                "--env" => {
                    args.env = argv.next().ok_or("--env requires a file path")?;
                }
                s if s.starts_with("--") => return Err(format!("unknown option '{s}'")),
                s if s.starts_with('-') && s.len() > 1 => {
                    return Err(format!("unknown option '{s}'"))
                }
                _ => positionals.push(arg),
            }
        }

        // 位置引数のフォールバック: EXAMPLE → ENV の順。
        if args.example.is_empty() {
            args.example = positionals
                .first()
                .cloned()
                .unwrap_or_else(|| ".env.example".into());
        }
        if args.env.is_empty() {
            args.env = positionals.get(1).cloned().unwrap_or_else(|| ".env".into());
        }
        Ok(args)
    }
}

fn print_help() {
    println!(
        "envdiff {VERSION}
Catch drift between your .env and .env.example before it breaks CI.

USAGE:
    envdiff [OPTIONS] [EXAMPLE] [ENV]

ARGS:
    EXAMPLE    Reference file with documented keys   [default: .env.example]
    ENV        Actual environment file to check      [default: .env]

OPTIONS:
        --example <FILE>   Set the reference file explicitly
        --env <FILE>       Set the env file explicitly
        --ci               Exit with code 1 if drift is found (missing/empty keys)
        --strict           With --ci, also fail on undocumented keys
        --fix              Append undocumented keys to EXAMPLE as blank templates
        --show-values      Print real values instead of masking them
        --no-color         Disable colored output (also respects NO_COLOR)
    -h, --help             Show this help
    -V, --version          Show version

EXIT CODES:
    0    in sync (or drift found without --ci)
    1    drift found while running with --ci
    2    usage or I/O error

EXAMPLES:
    envdiff                         # compare .env.example -> .env
    envdiff --ci                    # fail CI on drift
    envdiff --fix                   # document new keys back into .env.example
    envdiff .env.example .env.prod  # check a specific env file"
    );
}

// 色付け。portkill と同設計の自己完結コピー（小さいので共有クレート化はしない）。
mod color {
    use std::io::IsTerminal;

    #[derive(Clone, Copy)]
    pub struct Palette {
        enabled: bool,
    }

    impl Palette {
        pub fn new(force_off: bool) -> Self {
            // 端末以外（パイプ・CI）や NO_COLOR 指定では色を付けない。
            let enabled = !force_off
                && std::env::var_os("NO_COLOR").is_none()
                && std::io::stdout().is_terminal();
            if enabled {
                enable_vt();
            }
            Palette { enabled }
        }

        pub fn red(&self, s: &str) -> String {
            self.wrap(s, "31")
        }
        pub fn green(&self, s: &str) -> String {
            self.wrap(s, "32")
        }
        pub fn yellow(&self, s: &str) -> String {
            self.wrap(s, "33")
        }
        pub fn cyan(&self, s: &str) -> String {
            self.wrap(s, "36")
        }
        pub fn dim(&self, s: &str) -> String {
            self.wrap(s, "2")
        }
        pub fn bold(&self, s: &str) -> String {
            self.wrap(s, "1")
        }

        fn wrap(&self, s: &str, code: &str) -> String {
            if self.enabled {
                format!("\x1b[{code}m{s}\x1b[0m")
            } else {
                s.to_string()
            }
        }
    }

    // 古い Windows コンソールで ANSI エスケープを有効化する。
    // std が既にリンクしている kernel32 を直接叩くので外部クレートは不要。
    #[cfg(windows)]
    fn enable_vt() {
        extern "system" {
            fn GetStdHandle(n_std_handle: u32) -> isize;
            fn GetConsoleMode(handle: isize, mode: *mut u32) -> i32;
            fn SetConsoleMode(handle: isize, mode: u32) -> i32;
        }
        const STD_OUTPUT_HANDLE: u32 = 0xFFFF_FFF5; // (DWORD)-11
        const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;
        unsafe {
            let handle = GetStdHandle(STD_OUTPUT_HANDLE);
            let mut mode: u32 = 0;
            if GetConsoleMode(handle, &mut mode) != 0 {
                let _ = SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
            }
        }
    }

    #[cfg(not(windows))]
    fn enable_vt() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_basic_pairs() {
        let entries = parse_env("FOO=bar\nBAZ=qux\n");
        assert_eq!(
            entries,
            vec![
                Entry {
                    key: "FOO".into(),
                    value: "bar".into()
                },
                Entry {
                    key: "BAZ".into(),
                    value: "qux".into()
                },
            ]
        );
    }

    #[test]
    fn skips_comments_and_blanks() {
        let entries = parse_env("# コメント\n\n  \nKEY=value\n");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].key, "KEY");
    }

    #[test]
    fn handles_export_and_quotes() {
        let entries = parse_env("export TOKEN=\"abc\"\nNAME='Ada'\n");
        assert_eq!(
            entries[0],
            Entry {
                key: "TOKEN".into(),
                value: "abc".into()
            }
        );
        assert_eq!(
            entries[1],
            Entry {
                key: "NAME".into(),
                value: "Ada".into()
            }
        );
    }

    #[test]
    fn export_allows_tab_and_extra_spaces() {
        let entries = parse_env("export\tTABBED=1\nexport   SPACED=2\n");
        assert_eq!(entries[0].key, "TABBED");
        assert_eq!(entries[1].key, "SPACED");
    }

    #[test]
    fn strips_inline_comments_on_unquoted_values() {
        let entries = parse_env("PORT=8080 # http のポート\n");
        assert_eq!(entries[0].value, "8080");
    }

    #[test]
    fn keeps_hash_inside_quoted_values() {
        let entries = parse_env("PASS=\"a#b#c\"\n");
        assert_eq!(entries[0].value, "a#b#c");
    }

    #[test]
    fn rejects_invalid_keys() {
        let entries = parse_env("123=bad\nhttp://x=y\nGOOD_1=ok\n");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].key, "GOOD_1");
    }

    #[test]
    fn empty_value_is_preserved() {
        let entries = parse_env("EMPTY=\n");
        assert_eq!(entries[0].value, "");
    }

    #[test]
    fn strips_utf8_bom_before_first_key() {
        let entries = parse_env("\u{feff}FIRST=1\nSECOND=2\n");
        assert_eq!(entries[0].key, "FIRST");
        assert_eq!(entries.len(), 2);
    }

    #[test]
    fn diff_finds_missing_empty_and_extra() {
        let example = parse_env("A=1\nB=2\nC=3\n");
        let envf = parse_env("A=set\nB=\nD=extra\n");
        let report = diff(&example, &envf);
        assert_eq!(report.missing, vec!["C".to_string()]);
        assert_eq!(report.empty, vec!["B".to_string()]);
        assert_eq!(report.extra, vec!["D".to_string()]);
    }

    #[test]
    fn empty_excludes_undocumented_keys() {
        // B は example に無く、かつ空。empty ではなく extra にだけ出るべき。
        let example = parse_env("A=\n");
        let envf = parse_env("A=\nB=\n");
        let report = diff(&example, &envf);
        assert_eq!(report.empty, vec!["A".to_string()]);
        assert_eq!(report.extra, vec!["B".to_string()]);
    }

    #[test]
    fn diff_in_sync_is_clean() {
        let example = parse_env("A=\nB=\n");
        let envf = parse_env("A=1\nB=2\n");
        let report = diff(&example, &envf);
        assert!(report.missing.is_empty());
        assert!(report.empty.is_empty());
        assert!(report.extra.is_empty());
    }

    #[test]
    fn mask_hides_values_but_marks_empty() {
        assert_eq!(mask("secret", false), "********");
        assert_eq!(mask("", false), "(empty)");
        assert_eq!(mask("secret", true), "secret");
    }

    #[test]
    fn args_defaults_and_positionals() {
        let d = Args::parse(std::iter::empty()).unwrap();
        assert_eq!(d.example, ".env.example");
        assert_eq!(d.env, ".env");

        let a = Args::parse(["a.example", "b.env", "--ci"].iter().map(|s| s.to_string())).unwrap();
        assert_eq!(a.example, "a.example");
        assert_eq!(a.env, "b.env");
        assert!(a.ci);
    }

    #[test]
    fn args_reject_unknown_option() {
        assert!(Args::parse(["--nope"].iter().map(|s| s.to_string())).is_err());
    }
}
