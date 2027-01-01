//! Embeds the git build identity used by `th06 --version` (read with the
//! pure-Rust `gix` crate, no `git` subprocess) and checks the build host for
//! the Vulkan runtime required by the default feature set.

use std::path::Path;

fn git_dir_from_repo(repo: &gix::Repository) -> &Path {
    repo.git_dir()
}

fn git_identity() -> Option<(String, bool, std::path::PathBuf)> {
    let root = std::env::var_os("CARGO_MANIFEST_DIR")?;
    let repo = gix::open(root).ok()?;
    let head = repo.head_id().ok()?;
    let full = head.detach().to_string();
    let short: String = full.chars().take(7).collect();
    if short.is_empty() {
        return None;
    }
    let dirty = repo.is_dirty().unwrap_or(false);
    Some((short, dirty, git_dir_from_repo(&repo).to_path_buf()))
}

fn emit_git_rerun_paths(git_dir: &Path) {
    println!(
        "cargo:rerun-if-changed={}",
        git_dir.join("HEAD").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        git_dir.join("index").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        git_dir.join("packed-refs").display()
    );
    if let Ok(head) = std::fs::read_to_string(git_dir.join("HEAD"))
        && let Some(reference) = head.trim().strip_prefix("ref:")
    {
        println!(
            "cargo:rerun-if-changed={}",
            git_dir.join(reference.trim()).display()
        );
    }
}

fn has_vulkan_loader() -> bool {
    let mut dirs: Vec<std::path::PathBuf> = vec![
        "/usr/lib".into(),
        "/usr/lib64".into(),
        "/lib".into(),
        "/lib64".into(),
        "/usr/local/lib".into(),
        "/usr/local/lib64".into(),
    ];
    if let Ok(arch) = std::env::var("CARGO_CFG_TARGET_ARCH") {
        dirs.push(format!("/usr/lib/{arch}-linux-gnu").into());
        dirs.push(format!("/usr/lib64/{arch}-linux-gnu").into());
    }
    if let Ok(ld_path) = std::env::var("LD_LIBRARY_PATH") {
        dirs.extend(std::env::split_paths(&ld_path));
    }
    dirs.iter().any(|dir| {
        dir.join("libvulkan.so.1").exists() || dir.join("libvulkan.so").exists()
    })
}

fn has_vulkan_icd() -> bool {
    for key in ["VK_ICD_FILENAMES", "VK_DRIVER_FILES"] {
        if let Ok(value) = std::env::var(key)
            && value
                .split(':')
                .filter(|entry| !entry.is_empty())
                .any(|entry| std::path::Path::new(entry).is_file())
        {
            return true;
        }
    }
    let mut dirs: Vec<std::path::PathBuf> = vec![
        "/usr/share/vulkan/icd.d".into(),
        "/usr/local/share/vulkan/icd.d".into(),
        "/etc/vulkan/icd.d".into(),
    ];
    if let Ok(xdg_data) = std::env::var("XDG_DATA_DIRS") {
        dirs.extend(
            xdg_data
                .split(':')
                .filter(|entry| !entry.is_empty())
                .map(|entry| std::path::Path::new(entry).join("vulkan/icd.d")),
        );
    }
    dirs.iter().any(|dir| {
        std::fs::read_dir(dir).is_ok_and(|entries| {
            entries.flatten().any(|entry| {
                entry.path().extension().is_some_and(|ext| ext == "json")
            })
        })
    })
}

fn check_vulkan_feature() {
    let vulkan_feature = std::env::var_os("CARGO_FEATURE_VULKAN").is_some();
    let gl_feature = std::env::var_os("CARGO_FEATURE_GL").is_some();
    if !vulkan_feature || gl_feature {
        return;
    }
    let has_loader = has_vulkan_loader();
    let has_icd = has_vulkan_icd();
    if !has_loader || !has_icd {
        let missing = match (has_loader, has_icd) {
            (false, false) => "libvulkan and Vulkan ICD JSON",
            (false, true) => "libvulkan.so.1",
            (true, false) => "Vulkan ICD JSON",
            (true, true) => "Vulkan runtime",
        };
        println!(
            "cargo:warning=Vulkan runtime not detected on this build host ({missing} missing); \
             the default build compiles Vulkan only. Use \
             `cargo build --release --no-default-features --features gl` for the pure \
             OpenGL/Zink fallback."
        );
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-env-changed=LD_LIBRARY_PATH");
    println!("cargo:rerun-if-env-changed=VK_ICD_FILENAMES");
    println!("cargo:rerun-if-env-changed=VK_DRIVER_FILES");
    println!("cargo:rerun-if-env-changed=XDG_DATA_DIRS");
    check_vulkan_feature();
    let mut commit = "unknown".to_owned();
    if let Some((short, dirty, git_dir)) = git_identity() {
        emit_git_rerun_paths(&git_dir);
        commit = short;
        if dirty {
            commit.push_str("-dirty");
        }
    }
    println!("cargo:rustc-env=TH06_GIT_COMMIT={commit}");
}
