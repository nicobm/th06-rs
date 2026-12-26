//! Translation ledger: computes C++ -> Rust coverage and verification metrics
//! from the bundled C++ authored-function snapshot and the Rust module ledger.
//!
//! Usage:
//!   port-ledger                  print the ledger summary
//!   port-ledger --write          regenerate README.md and docs/TRANSLATION_LEDGER.md
//!   port-ledger --check          verify those generated sections are up to date
//!   port-ledger --reference DIR  validate the snapshot against a th06 C++ checkout

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};

const README_START: &str = "<!-- PORT-LEDGER:START -->";
const README_END: &str = "<!-- PORT-LEDGER:END -->";
const DOC_START: &str = "<!-- TRANSLATION-LEDGER:START -->";
const DOC_END: &str = "<!-- TRANSLATION-LEDGER:END -->";

/// First address of third-party library code in the reference executable
/// (`scripts/update_decompile_stats.py` uses the same boundary).
const TH06_THIRD_PARTY_ADDRESS: u64 = 0x43d160;

#[derive(Debug)]
struct LedgerError(String);

impl fmt::Display for LedgerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for LedgerError {}

impl From<std::io::Error> for LedgerError {
    fn from(error: std::io::Error) -> Self {
        Self(error.to_string())
    }
}

impl From<std::num::ParseIntError> for LedgerError {
    fn from(error: std::num::ParseIntError) -> Self {
        Self(error.to_string())
    }
}

impl From<String> for LedgerError {
    fn from(message: String) -> Self {
        Self(message)
    }
}

type Result<T> = std::result::Result<T, LedgerError>;

macro_rules! bail {
    ($($arg:tt)*) => {
        return Err(LedgerError(format!($($arg)*)))
    };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Stat {
    functions: u64,
    bytes: u64,
}

impl Stat {
    fn add(&mut self, other: Stat) {
        self.functions += other.functions;
        self.bytes += other.bytes;
    }
}

#[derive(Clone, Debug)]
struct LedgerRow {
    cxx_module: String,
    rust_targets: Vec<String>,
    status: String,
    notes: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Print,
    Write,
    Check,
}

fn read_text(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|error| {
        LedgerError(format!("read {}: {error}", path.display()))
    })
}

fn parse_csv(input: &str) -> Result<Vec<Vec<String>>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
            continue;
        }
        match ch {
            '"' => in_quotes = true,
            ',' => {
                row.push(std::mem::take(&mut field));
            }
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                row.push(std::mem::take(&mut field));
                if !row.iter().all(String::is_empty) {
                    rows.push(std::mem::take(&mut row));
                } else {
                    row.clear();
                }
            }
            '\n' => {
                row.push(std::mem::take(&mut field));
                if !row.iter().all(String::is_empty) {
                    rows.push(std::mem::take(&mut row));
                } else {
                    row.clear();
                }
            }
            _ => field.push(ch),
        }
    }
    if in_quotes {
        bail!("unterminated quoted CSV field");
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        if !row.iter().all(String::is_empty) {
            rows.push(row);
        }
    }
    Ok(rows)
}

fn parse_u64(text: &str) -> Result<u64> {
    let text = text.trim();
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Ok(u64::from_str_radix(hex, 16)?)
    } else {
        Ok(text.parse::<u64>()?)
    }
}

fn parse_snapshot(path: &Path) -> Result<BTreeMap<String, Stat>> {
    let raw = read_text(path)?;
    let rows = parse_csv(&raw)?;
    let Some(header) = rows.first() else {
        bail!("{} is empty", path.display());
    };
    let module_col = header
        .iter()
        .position(|h| h == "module")
        .ok_or_else(|| LedgerError("missing module column".to_owned()))?;
    let funcs_col = header
        .iter()
        .position(|h| h == "functions")
        .ok_or_else(|| LedgerError("missing functions column".to_owned()))?;
    let bytes_col = header
        .iter()
        .position(|h| h == "bytes")
        .ok_or_else(|| LedgerError("missing bytes column".to_owned()))?;
    let mut out = BTreeMap::new();
    for (index, row) in rows.iter().enumerate().skip(1) {
        let line = index + 1;
        let module = row
            .get(module_col)
            .ok_or_else(|| LedgerError(format!("row {line} missing module")))?;
        let functions = parse_u64(
            row.get(funcs_col)
                .ok_or_else(|| LedgerError(format!("row {line} missing functions")))?,
        )?;
        let bytes = parse_u64(
            row.get(bytes_col)
                .ok_or_else(|| LedgerError(format!("row {line} missing bytes")))?,
        )?;
        if out
            .insert(module.clone(), Stat { functions, bytes })
            .is_some()
        {
            bail!("duplicate snapshot module {module}");
        }
    }
    Ok(out)
}

fn parse_ledger(path: &Path) -> Result<Vec<LedgerRow>> {
    let raw = read_text(path)?;
    let mut lines = raw.lines();
    let header = lines
        .next()
        .ok_or_else(|| LedgerError("ledger is empty".to_owned()))?;
    if header != "cxx_module\trust_targets\tstatus\tnotes" {
        bail!("unexpected ledger header: {header}");
    }
    let mut rows = Vec::new();
    for (index, line) in lines.enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 4 {
            bail!(
                "ledger line {}: expected 4 tab-separated fields",
                index + 2
            );
        }
        let rust_targets = if fields[1] == "-" {
            Vec::new()
        } else {
            fields[1].split(';').map(str::to_owned).collect()
        };
        rows.push(LedgerRow {
            cxx_module: fields[0].to_owned(),
            rust_targets,
            status: fields[2].to_owned(),
            notes: fields[3].to_owned(),
        });
    }
    Ok(rows)
}

fn validate_snapshot(snapshot: &BTreeMap<String, Stat>, ledger: &[LedgerRow]) -> Result<()> {
    let mut seen = BTreeMap::<String, ()>::new();
    for row in ledger {
        if seen.insert(row.cxx_module.clone(), ()).is_some() {
            bail!("duplicate ledger row for {}", row.cxx_module);
        }
        if !matches!(
            row.status.as_str(),
            "verified" | "ported" | "partial" | "excluded"
        ) {
            bail!("{}: unknown status {}", row.cxx_module, row.status);
        }
        if !snapshot.contains_key(&row.cxx_module) {
            bail!("ledger row {} is not in the C++ snapshot", row.cxx_module);
        }
        if row.status == "excluded" {
            if !row.rust_targets.is_empty() {
                bail!("{} is excluded but has Rust targets", row.cxx_module);
            }
        } else if row.rust_targets.is_empty() {
            bail!("{} has no Rust targets", row.cxx_module);
        }
    }
    for module in snapshot.keys() {
        if !seen.contains_key(module) {
            bail!("C++ module {module} is missing from the ledger");
        }
    }
    Ok(())
}

fn is_safe_relative_target(target: &str) -> bool {
    let path = Path::new(target);
    if path.is_absolute() {
        return false;
    }
    let mut components = path.components();
    let Some(first) = components.next() else {
        return false;
    };
    matches!(first, Component::Normal(_))
        && components.all(|component| matches!(component, Component::Normal(_)))
}

fn validate_targets(root: &Path, ledger: &[LedgerRow]) -> Result<()> {
    for row in ledger {
        if row.status == "excluded" {
            continue;
        }
        let mut has_test = false;
        for target in &row.rust_targets {
            if !is_safe_relative_target(target) {
                bail!(
                    "{}: Rust target {} must be a relative path inside the repository",
                    row.cxx_module,
                    target
                );
            }
            let path = root.join(target);
            if !path.is_file() {
                bail!("{}: missing Rust target {}", row.cxx_module, target);
            }
            if let Ok(text) = fs::read_to_string(&path)
                && (text.contains("#[test]") || text.contains("#[cfg(test)]"))
            {
                has_test = true;
            }
        }
        if row.status == "verified" && !has_test {
            bail!(
                "{}: status verified requires a Rust test in one of {:?}",
                row.cxx_module,
                row.rust_targets
            );
        }
    }
    Ok(())
}

#[derive(Debug, Default)]
struct ModuleIndex {
    exact: BTreeMap<String, String>,
    classes: BTreeMap<String, BTreeSet<String>>,
}

fn parse_module_index(path: &Path) -> Result<ModuleIndex> {
    let raw = read_text(path)?;
    let rows = parse_csv(&raw)?;
    let mut index = ModuleIndex::default();
    for row in rows {
        let Some(obj) = row.first().map(|value| value.trim()) else {
            continue;
        };
        if obj.is_empty() {
            continue;
        }
        for token in row.iter().skip(1).map(|value| value.trim()) {
            if token.is_empty() {
                continue;
            }
            if let Some(previous) = index.exact.insert(token.to_owned(), obj.to_owned())
                && previous != obj
            {
                bail!(
                    "ghidra_ns_to_obj.csv maps {token} to both {previous} and {obj}"
                );
            }
            if let Some(rest) = token.strip_prefix("th06::")
                && !rest.contains("::")
            {
                index
                    .classes
                    .entry(token.to_owned())
                    .or_default()
                    .insert(obj.to_owned());
            }
        }
    }
    Ok(index)
}

fn explicit_module_alias(name: &str) -> Option<&'static str> {
    match name {
        "th06::AnmVmBase::Initialize" => Some("SpriteEngine"),
        "th06::Ending_RegisterChain" => Some("Ending"),
        "th06::UpdateSpellEffects" => Some("EnemyManager"),
        "th06::BulletBase::BulletBase" => Some("BulletManager"),
        _ => None,
    }
}

fn resolve_module(
    name: &str,
    index: &ModuleIndex,
    previous: Option<&str>,
) -> Option<String> {
    // `DebugPrint` is a static header helper that survives in two translation
    // units; the mapping list is address ordered, so the preceding function
    // identifies the object that instantiated it.
    if name == "th06::DebugPrint" {
        return previous.map(str::to_owned);
    }
    if let Some(module) = index.exact.get(name) {
        return Some(module.clone());
    }
    if let Some(module) = explicit_module_alias(name) {
        return Some(module.to_owned());
    }
    let rest = name.strip_prefix("th06::")?;
    let (class, method) = rest.split_once("::")?;
    if method.is_empty() {
        return None;
    }
    let key = format!("th06::{class}");
    let objects = index.classes.get(&key)?;
    if objects.len() == 1 {
        objects.iter().next().cloned()
    } else {
        None
    }
}

fn validate_reference(root: &Path, snapshot: &BTreeMap<String, Stat>) -> Result<()> {
    let config = root.join("config");
    let index = parse_module_index(&config.join("ghidra_ns_to_obj.csv"))?;
    let implemented_raw = read_text(&config.join("implemented.csv"))?;
    let implemented_count = implemented_raw
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count() as u64;

    let mapping_path = config.join("mapping.csv");
    let mapping_raw = read_text(&mapping_path)?;
    let mapping_rows = parse_csv(&mapping_raw)?;
    let mut computed = BTreeMap::<String, Stat>::new();
    let mut previous_module: Option<String> = None;
    let mut total_functions = 0u64;
    for (line_index, row) in mapping_rows.iter().enumerate() {
        let line = line_index + 1;
        let name = row
            .first()
            .ok_or_else(|| LedgerError(format!("mapping row {line} missing name")))?;
        let address = parse_u64(
            row.get(1)
                .ok_or_else(|| LedgerError(format!("mapping row {line} missing address")))?,
        )?;
        let size = parse_u64(
            row.get(2)
                .ok_or_else(|| LedgerError(format!("mapping row {line} missing size")))?,
        )?;
        if address > TH06_THIRD_PARTY_ADDRESS {
            break;
        }
        let Some(module) = resolve_module(name, &index, previous_module.as_deref()) else {
            bail!("cannot assign a C++ module to {name} (mapping row {line})");
        };
        previous_module = Some(module.clone());
        let entry = computed.entry(module).or_default();
        entry.functions += 1;
        entry.bytes += size;
        total_functions += 1;
    }
    if computed != *snapshot {
        let keys: BTreeSet<&String> = computed
            .keys()
            .chain(snapshot.keys())
            .filter(|key| computed.get(*key) != snapshot.get(*key))
            .collect();
        bail!(
            "bundled C++ snapshot differs from reference for modules: {}",
            keys.iter()
                .map(|module| module.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    if implemented_count != total_functions {
        bail!(
            "reference implemented.csv lists {implemented_count} functions but the game boundary has {total_functions}"
        );
    }
    Ok(())
}

fn percent(part: u64, total: u64) -> String {
    if total == 0 {
        return "0.00%".to_owned();
    }
    format!("{:.2}%", part as f64 * 100.0 / total as f64)
}

fn count_cell(stat: Stat, total: Stat) -> String {
    format!(
        "{} / {} ({})",
        stat.functions,
        total.functions,
        percent(stat.functions, total.functions)
    )
}

fn format_u64(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn byte_cell(stat: Stat, total: Stat) -> String {
    format!(
        "{} / {} ({})",
        format_u64(stat.bytes),
        format_u64(total.bytes),
        percent(stat.bytes, total.bytes)
    )
}

struct Totals {
    reference: Stat,
    verified: Stat,
    ported: Stat,
    partial: Stat,
    excluded: Stat,
    implemented: Stat,
}

fn compute_totals(snapshot: &BTreeMap<String, Stat>, ledger: &[LedgerRow]) -> Totals {
    let mut totals = Totals {
        reference: Stat::default(),
        verified: Stat::default(),
        ported: Stat::default(),
        partial: Stat::default(),
        excluded: Stat::default(),
        implemented: Stat::default(),
    };
    for row in ledger {
        let stat = snapshot.get(&row.cxx_module).copied().unwrap_or_default();
        totals.reference.add(stat);
        match row.status.as_str() {
            "verified" => {
                totals.verified.add(stat);
                totals.implemented.add(stat);
            }
            "ported" => {
                totals.ported.add(stat);
                totals.implemented.add(stat);
            }
            "partial" => {
                totals.partial.add(stat);
                totals.implemented.add(stat);
            }
            "excluded" => totals.excluded.add(stat),
            _ => {}
        }
    }
    totals
}

fn append_summary_row(
    table: &mut String,
    label: &str,
    stat: Stat,
    total: Stat,
) {
    if stat.functions == 0 {
        return;
    }
    table.push_str(&format!(
        "| {label} | {} | {} |\n",
        count_cell(stat, total),
        byte_cell(stat, total),
    ));
}

fn render_summary_table(totals: &Totals) -> String {
    let mut table = String::from(
        "| Measure | Functions | Authored C++ bytes |\n| :--- | ---: | ---: |\n",
    );
    append_summary_row(
        &mut table,
        "C++ reference authored functions exact",
        totals.reference,
        totals.reference,
    );
    append_summary_row(
        &mut table,
        "Rust implementation present (verified + ported + partial)",
        totals.implemented,
        totals.reference,
    );
    append_summary_row(
        &mut table,
        "Rust verified by module tests",
        totals.verified,
        totals.reference,
    );
    append_summary_row(
        &mut table,
        "Rust ported (not unit-verified per module)",
        totals.ported,
        totals.reference,
    );
    append_summary_row(
        &mut table,
        "Rust partial / approximate",
        totals.partial,
        totals.reference,
    );
    append_summary_row(
        &mut table,
        "Excluded (debug-only C++ code)",
        totals.excluded,
        totals.reference,
    );
    table
}

fn render_readme(totals: &Totals) -> String {
    render_summary_table(totals)
}

fn render_docs(
    snapshot: &BTreeMap<String, Stat>,
    ledger: &[LedgerRow],
    totals: &Totals,
) -> String {
    let mut rows: Vec<&LedgerRow> = ledger.iter().collect();
    rows.sort_by(|a, b| {
        let sa = snapshot.get(&a.cxx_module).copied().unwrap_or_default();
        let sb = snapshot.get(&b.cxx_module).copied().unwrap_or_default();
        sb.bytes
            .cmp(&sa.bytes)
            .then_with(|| a.cxx_module.cmp(&b.cxx_module))
    });
    let mut table = String::from(
        "| C++ module | Rust target(s) | Status | Functions | Bytes | Notes |\n| :--- | :--- | :--- | ---: | ---: | :--- |\n",
    );
    for row in rows {
        let stat = snapshot.get(&row.cxx_module).copied().unwrap_or_default();
        let targets = if row.rust_targets.is_empty() {
            "—".to_owned()
        } else {
            row.rust_targets
                .iter()
                .map(|target| format!("`{target}`"))
                .collect::<Vec<_>>()
                .join("<br>")
        };
        table.push_str(&format!(
            "| `{}` | {} | {} | {} | {} | {} |\n",
            row.cxx_module,
            targets,
            row.status,
            stat.functions,
            format_u64(stat.bytes),
            row.notes
        ));
    }
    format!(
        "> Generated by `cargo run --release --bin port-ledger -- --write`. Do not edit the table manually.\n\n### Summary\n\n{}\n### Per-module ledger\n\n{}",
        render_summary_table(totals),
        table
    )
}

fn replace_block(text: &str, start: &str, end: &str, body: &str) -> Result<String> {
    let start_at = text
        .find(start)
        .ok_or_else(|| LedgerError(format!("missing marker {start}")))?;
    let body_start = start_at + start.len();
    let end_rel = text[body_start..]
        .find(end)
        .ok_or_else(|| LedgerError(format!("missing marker {end}")))?;
    let body_end = body_start + end_rel;
    Ok(format!(
        "{}{}\n{}{}",
        &text[..body_start],
        if body.ends_with('\n') { "" } else { "\n" },
        body,
        &text[body_end..]
    ))
}

fn find_root(start: &Path) -> Result<PathBuf> {
    let mut dir = start.to_path_buf();
    loop {
        if dir.join("tools/port-ledger/cxx-authored.csv").is_file() {
            return Ok(dir);
        }
        if !dir.pop() {
            bail!("could not locate repository root from {}", start.display());
        }
    }
}

fn parse_args() -> Result<(Mode, Option<PathBuf>, PathBuf)> {
    let mut mode = Mode::Print;
    let mut reference = None;
    let mut root = None;
    let mut iter = std::env::args().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--write" => {
                if mode == Mode::Check {
                    bail!("--write and --check are mutually exclusive");
                }
                mode = Mode::Write;
            }
            "--check" => {
                if mode == Mode::Write {
                    bail!("--write and --check are mutually exclusive");
                }
                mode = Mode::Check;
            }
            "--reference" => {
                let Some(path) = iter.next() else {
                    bail!("--reference needs a path");
                };
                reference = Some(PathBuf::from(path));
            }
            "--root" => {
                let Some(path) = iter.next() else {
                    bail!("--root needs a path");
                };
                root = Some(PathBuf::from(path));
            }
            "-h" | "--help" => {
                println!(
                    "Usage: port-ledger [--write|--check] [--reference <th06-cxx-dir>] [--root <repo-dir>]"
                );
                std::process::exit(0);
            }
            other => bail!("unknown argument {other}"),
        }
    }
    let root = match root {
        Some(root) => root,
        None => find_root(&std::env::current_dir()?)?,
    };
    Ok((mode, reference, root))
}

fn run() -> Result<()> {
    let (mode, reference, root) = parse_args()?;
    let snapshot = parse_snapshot(&root.join("tools/port-ledger/cxx-authored.csv"))?;
    let ledger = parse_ledger(&root.join("tools/port-ledger/ledger.tsv"))?;
    validate_snapshot(&snapshot, &ledger)?;
    validate_targets(&root, &ledger)?;
    if let Some(reference) = reference {
        validate_reference(&reference, &snapshot)?;
        println!("C++ reference snapshot matches {}", reference.display());
    }
    let totals = compute_totals(&snapshot, &ledger);
    let readme_block = render_readme(&totals);
    let docs_block = render_docs(&snapshot, &ledger, &totals);

    let readme_path = root.join("README.md");
    let docs_path = root.join("docs/TRANSLATION_LEDGER.md");
    let expected_readme = replace_block(
        &read_text(&readme_path)?,
        README_START,
        README_END,
        &readme_block,
    )?;
    let expected_docs = replace_block(
        &read_text(&docs_path)?,
        DOC_START,
        DOC_END,
        &docs_block,
    )?;

    match mode {
        Mode::Print => print!("{readme_block}"),
        Mode::Write => {
            fs::write(&readme_path, expected_readme)?;
            fs::write(&docs_path, expected_docs)?;
            println!("updated {}", readme_path.display());
            println!("updated {}", docs_path.display());
        }
        Mode::Check => {
            if read_text(&readme_path)? != expected_readme {
                bail!(
                    "README.md ledger is stale; run `cargo run --release --bin port-ledger -- --write`"
                );
            }
            if read_text(&docs_path)? != expected_docs {
                bail!(
                    "docs/TRANSLATION_LEDGER.md is stale; run `cargo run --release --bin port-ledger -- --write`"
                );
            }
            println!("translation ledger is up to date");
        }
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_parser_handles_quotes() {
        let rows = parse_csv("a,b\n1,\"x, y\"\n2,\"he said \"\"hi\"\"\"\n")
            .unwrap_or_default();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1][1], "x, y");
        assert_eq!(rows[2][1], "he said \"hi\"");
    }

    #[test]
    fn percentage_formats_two_decimals() {
        assert_eq!(percent(1, 3), "33.33%");
        assert_eq!(percent(0, 0), "0.00%");
    }

    #[test]
    fn byte_formatter_uses_thousands_separators() {
        assert_eq!(format_u64(0), "0");
        assert_eq!(format_u64(999), "999");
        assert_eq!(format_u64(1_000), "1,000");
        assert_eq!(format_u64(241_266), "241,266");
    }

    #[test]
    fn module_resolver_prefers_exact_then_alias_then_class_then_previous() {
        let mut exact = BTreeMap::new();
        exact.insert("th06::OldGlobal".to_owned(), "Global".to_owned());
        let mut classes = BTreeMap::new();
        classes.insert(
            "th06::ModernGui".to_owned(),
            BTreeSet::from(["Gui".to_owned()]),
        );
        let index = ModuleIndex { exact, classes };

        assert_eq!(
            resolve_module("th06::OldGlobal", &index, None),
            Some("Global".to_owned())
        );
        assert_eq!(
            resolve_module("th06::ModernGui::Method", &index, None),
            Some("Gui".to_owned())
        );
        assert_eq!(
            resolve_module("th06::UpdateSpellEffects", &index, None),
            Some("EnemyManager".to_owned())
        );
        assert_eq!(
            resolve_module("th06::DebugPrint", &index, Some("ResultScreen")),
            Some("ResultScreen".to_owned())
        );
        assert_eq!(resolve_module("th06::Unknown::Method", &index, None), None);
    }

    #[test]
    fn snapshot_validation_rejects_missing_ledger_rows() {
        let mut snapshot = BTreeMap::new();
        snapshot.insert("Gui".to_owned(), Stat { functions: 1, bytes: 2 });
        let ledger = Vec::new();
        assert!(validate_snapshot(&snapshot, &ledger).is_err());
    }

    fn totals_with_counts(ported: u64, partial: u64, excluded: u64) -> Totals {
        let reference = Stat {
            functions: 10,
            bytes: 100,
        };
        let verified = Stat {
            functions: 10 - ported - partial - excluded,
            bytes: 100 - (ported + partial + excluded) * 10,
        };
        let mut implemented = verified;
        implemented.add(Stat {
            functions: ported + partial,
            bytes: (ported + partial) * 10,
        });
        Totals {
            reference,
            verified,
            ported: Stat {
                functions: ported,
                bytes: ported * 10,
            },
            partial: Stat {
                functions: partial,
                bytes: partial * 10,
            },
            excluded: Stat {
                functions: excluded,
                bytes: excluded * 10,
            },
            implemented,
        }
    }

    #[test]
    fn summary_omits_categories_with_zero_functions() {
        let empty = totals_with_counts(0, 0, 0);
        let readme = render_readme(&empty);
        let docs = render_docs(&BTreeMap::new(), &[], &empty);
        for output in [&readme, &docs] {
            assert!(output.contains("| Rust verified by module tests |"));
            assert!(!output.contains("| Rust ported (not unit-verified per module) |"));
            assert!(!output.contains("| Rust partial / approximate |"));
            assert!(!output.contains("| Excluded (debug-only C++ code) |"));
            assert!(!output.contains("(0.00%)"));
        }

        let populated = totals_with_counts(1, 2, 3);
        let readme = render_readme(&populated);
        let docs = render_docs(&BTreeMap::new(), &[], &populated);
        for output in [&readme, &docs] {
            for label in [
                "| Rust ported (not unit-verified per module) |",
                "| Rust partial / approximate |",
                "| Excluded (debug-only C++ code) |",
            ] {
                assert!(output.contains(label));
            }
        }
    }

    #[test]
    fn target_paths_must_stay_inside_repository() {
        assert!(is_safe_relative_target("src/lib.rs"));
        assert!(!is_safe_relative_target("../outside.rs"));
        assert!(!is_safe_relative_target("/etc/passwd"));
        assert!(!is_safe_relative_target(""));
    }
}
