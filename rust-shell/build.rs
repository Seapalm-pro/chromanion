use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const APP_ICON_ID: u16 = 1;
const DEFAULT_UPDATE_REPO: &str = "Seapalm-pro/chromanion";

const SHELL_UI_ROOT: &str = "src/ui/shell";

fn main() {
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR not set"));

    emit_build_metadata();
    assemble_shell_ui(&out_dir);
    embed_windows_app_icon(&out_dir);
}

fn emit_build_metadata() {
    println!("cargo:rerun-if-env-changed=CHROMANION_APP_VERSION");
    println!("cargo:rerun-if-env-changed=CHROMANION_UPDATE_REPO");
    println!("cargo:rerun-if-env-changed=CHROMANION_BUILD_DATE");
    println!("cargo:rerun-if-env-changed=SOURCE_DATE_EPOCH");
    println!("cargo:rerun-if-env-changed=CHROMANION_GIT_COMMIT");
    println!("cargo:rerun-if-env-changed=CHROMANION_GIT_BRANCH");

    let pkg_version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.1.0".to_string());
    let raw_version = env::var("CHROMANION_APP_VERSION")
        .ok()
        .map(|v| v.trim().trim_start_matches(['v', 'V']).to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or(pkg_version);
    println!("cargo:rustc-env=CHROMANION_VERSION={raw_version}");

    let raw_repo = env::var("CHROMANION_UPDATE_REPO")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty() && v.contains('/'))
        .unwrap_or_else(|| DEFAULT_UPDATE_REPO.to_string());
    println!("cargo:rustc-env=CHROMANION_UPDATE_REPO={raw_repo}");

    // Build timestamp & ISO-8601 UTC date (supports SOURCE_DATE_EPOCH / CHROMANION_BUILD_DATE for CI).
    let build_ts: u64 = env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0)
        });
    let build_date = env::var("CHROMANION_BUILD_DATE")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format_utc_iso8601(build_ts));
    println!("cargo:rustc-env=CHROMANION_BUILD_TIMESTAMP={build_ts}");
    println!("cargo:rustc-env=CHROMANION_BUILD_DATE={build_date}");

    // Track git HEAD / current branch ref when available so build metadata stays fresh on commits.
    let git_head = Path::new("../.git/HEAD");
    if git_head.is_file() {
        println!("cargo:rerun-if-changed={}", git_head.display());
        if let Ok(head_contents) = fs::read_to_string(git_head) {
            if let Some(ref_rel) = head_contents.trim().strip_prefix("ref:") {
                let ref_path = Path::new("../.git").join(ref_rel.trim());
                if ref_path.is_file() {
                    println!("cargo:rerun-if-changed={}", ref_path.display());
                }
            }
        }
    }

    let git_commit = env::var("CHROMANION_GIT_COMMIT")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| run_cmd_trimmed("git", &["rev-parse", "--short=8", "HEAD"]))
        .unwrap_or_else(|| "local".to_string());
    println!("cargo:rustc-env=CHROMANION_GIT_COMMIT={git_commit}");

    let git_branch = env::var("CHROMANION_GIT_BRANCH")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| run_cmd_trimmed("git", &["rev-parse", "--abbrev-ref", "HEAD"]))
        .unwrap_or_default();
    println!("cargo:rustc-env=CHROMANION_GIT_BRANCH={git_branch}");

    let target = env::var("TARGET").unwrap_or_else(|_| "unknown".to_string());
    println!("cargo:rustc-env=CHROMANION_TARGET_TRIPLE={target}");

    let profile = env::var("PROFILE").unwrap_or_else(|_| "unknown".to_string());
    println!("cargo:rustc-env=CHROMANION_BUILD_PROFILE={profile}");

    let rustc_bin = env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let rustc_ver = run_cmd_trimmed(&rustc_bin, &["--version"])
        .unwrap_or_else(|| "rustc".to_string());
    println!("cargo:rustc-env=CHROMANION_RUSTC_VERSION={rustc_ver}");
}

fn run_cmd_trimmed(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Converts a UNIX timestamp (seconds) into an ISO-8601 UTC string (`YYYY-MM-DDTHH:MM:SSZ`)
/// using Howard Hinnant's civil-from-days algorithm (zero external build dependencies).
fn format_utc_iso8601(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let sod = secs % 86_400;
    let hour = sod / 3600;
    let min = (sod % 3600) / 60;
    let sec = sod % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let mut y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    if m <= 2 {
        y += 1;
    }
    format!("{y:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z")
}

/// Assemble the modular UI files under `src/ui/shell/` into `$OUT_DIR/shell.html`.
///
/// Supported include directives inside `src/ui/shell/index.html` (one per line):
/// - `/* @include styles/<file>.css */`
/// - `<!-- @include markup/<file>.html -->`
/// - `// @include scripts/<file>.js`
fn assemble_shell_ui(out_dir: &Path) {
    let root = Path::new(SHELL_UI_ROOT);
    let template_path = root.join("index.html");

    println!("cargo:rerun-if-changed={}", template_path.display());
    for sub in ["styles", "markup", "scripts"] {
        println!("cargo:rerun-if-changed={}", root.join(sub).display());
    }

    let template = fs::read_to_string(&template_path)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", template_path.display()));

    let mut assembled = String::with_capacity(1_200_000);
    let mut included = BTreeSet::new();

    for (line_no, raw_line) in template.lines().enumerate() {
        if let Some(rel) = parse_include_directive(raw_line) {
            validate_relative_include(rel, line_no + 1);
            let normalized = rel.replace('\\', "/");
            if !included.insert(normalized.clone()) {
                panic!(
                    "duplicate @include '{}' in {}:{}",
                    normalized,
                    template_path.display(),
                    line_no + 1
                );
            }
            let part_path = root.join(&normalized);
            println!("cargo:rerun-if-changed={}", part_path.display());
            let content = fs::read_to_string(&part_path).unwrap_or_else(|err| {
                panic!(
                    "failed to read included UI file '{}' ({}:{}): {err}",
                    part_path.display(),
                    template_path.display(),
                    line_no + 1
                )
            });
            assembled.push_str(&content);
            if !content.ends_with('\n') {
                assembled.push('\n');
            }
        } else {
            assembled.push_str(raw_line);
            assembled.push('\n');
        }
    }

    verify_no_orphan_ui_files(root, &included);

    let out_path = out_dir.join("shell.html");
    fs::write(&out_path, assembled)
        .unwrap_or_else(|err| panic!("failed to write {}: {err}", out_path.display()));
}

fn parse_include_directive(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    if let Some(rest) = trimmed
        .strip_prefix("/* @include ")
        .and_then(|s| s.strip_suffix(" */"))
    {
        return Some(rest.trim());
    }
    if let Some(rest) = trimmed
        .strip_prefix("<!-- @include ")
        .and_then(|s| s.strip_suffix(" -->"))
    {
        return Some(rest.trim());
    }
    if let Some(rest) = trimmed.strip_prefix("// @include ") {
        return Some(rest.trim());
    }
    None
}

fn validate_relative_include(rel: &str, line_no: usize) {
    assert!(
        !rel.is_empty(),
        "empty @include directive at {SHELL_UI_ROOT}/index.html:{line_no}"
    );
    let path = Path::new(rel);
    for comp in path.components() {
        match comp {
            Component::Normal(_) => {}
            _ => panic!(
                "invalid @include path '{rel}' at {SHELL_UI_ROOT}/index.html:{line_no} (must be a clean relative path)"
            ),
        }
    }
}

fn verify_no_orphan_ui_files(root: &Path, included: &BTreeSet<String>) {
    for sub in ["styles", "markup", "scripts"] {
        let dir = root.join(sub);
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let rel = format!("{sub}/{name}");
            assert!(
                included.contains(&rel),
                "unreferenced UI module '{SHELL_UI_ROOT}/{rel}': add an @include in {SHELL_UI_ROOT}/index.html or remove the unused file"
            );
        }
    }
}

fn embed_windows_app_icon(out_dir: &Path) {
    println!("cargo:rerun-if-changed=assets/chromanion.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // shortcut: MSVC link.exe / lld-link accepts .res directly; GNU ld would need windres.
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }

    let ico = fs::read("assets/chromanion.ico").expect("failed to read assets/chromanion.ico");
    let res = build_icon_res(&ico);

    let res_path = out_dir.join("chromanion-icon.res");
    fs::write(&res_path, res).expect("failed to write chromanion-icon.res");

    println!("cargo:rustc-link-arg-bins={}", res_path.display());
}

fn build_icon_res(ico: &[u8]) -> Vec<u8> {
    assert!(ico.len() >= 6, "chromanion.ico is truncated");
    let reserved = u16::from_le_bytes([ico[0], ico[1]]);
    let res_type = u16::from_le_bytes([ico[2], ico[3]]);
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    assert!(reserved == 0 && res_type == 1 && count > 0, "invalid ICO header");

    let dir_end = 6 + usize::from(count) * 16;
    assert!(ico.len() >= dir_end, "chromanion.ico directory is truncated");

    let mut res = Vec::with_capacity(ico.len() + 512);
    // Empty 32-byte header required by the 32-bit Windows .res format.
    append_res_record(&mut res, 0, 0, 0, &[]);

    let mut group = Vec::with_capacity(6 + usize::from(count) * 14);
    group.extend_from_slice(&ico[0..6]);

    for idx in 0..usize::from(count) {
        let entry = &ico[6 + idx * 16..6 + (idx + 1) * 16];
        let size = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
        let end = offset.checked_add(size).expect("ICO entry overflow");
        assert!(end <= ico.len(), "ICO entry {idx} out of bounds");

        let icon_id = u16::try_from(idx + 1).expect("too many ICO entries");
        append_res_record(&mut res, RT_ICON, icon_id, 0x1030, &ico[offset..end]);

        group.extend_from_slice(&entry[0..12]);
        group.extend_from_slice(&icon_id.to_le_bytes());
    }

    append_res_record(&mut res, RT_GROUP_ICON, APP_ICON_ID, 0x1030, &group);
    res
}

fn append_res_record(buf: &mut Vec<u8>, res_type: u16, res_id: u16, mem_flags: u16, data: &[u8]) {
    let data_size = u32::try_from(data.len()).expect("resource too large");
    buf.extend_from_slice(&data_size.to_le_bytes());
    buf.extend_from_slice(&32u32.to_le_bytes()); // HeaderSize (numeric type + numeric name)
    buf.extend_from_slice(&0xFFFFu16.to_le_bytes());
    buf.extend_from_slice(&res_type.to_le_bytes());
    buf.extend_from_slice(&0xFFFFu16.to_le_bytes());
    buf.extend_from_slice(&res_id.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    buf.extend_from_slice(&mem_flags.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes()); // LanguageId (LANG_NEUTRAL)
    buf.extend_from_slice(&0u32.to_le_bytes()); // Version
    buf.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    buf.extend_from_slice(data);
    while buf.len() % 4 != 0 {
        buf.push(0);
    }
}
