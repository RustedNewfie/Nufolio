use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!("cargo:rerun-if-env-changed=NUFOLIO_ALLOW_NO_WIN_RESOURCES");
    if let Err(err) = embed_windows_resources() {
        let is_release = env::var("PROFILE").as_deref() == Ok("release");
        let allow_skip = env::var("NUFOLIO_ALLOW_NO_WIN_RESOURCES").as_deref() == Ok("1");
        if is_release && !allow_skip {
            eprintln!("error: Windows resource embedding failed in release build: {err}");
            eprintln!("note: Set NUFOLIO_ALLOW_NO_WIN_RESOURCES=1 to bypass this check.");
            std::process::exit(1);
        }
        println!("cargo:warning=Skipping Windows resource embedding: {err}");
    }
}

fn embed_windows_resources() -> Result<(), String> {
    let manifest_dir =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").map_err(|e| format!("manifest dir: {e}"))?);
    let out_dir = PathBuf::from(env::var("OUT_DIR").map_err(|e| format!("OUT_DIR: {e}"))?);
    let icon_path = manifest_dir.join("assets").join("icon.ico");
    if !icon_path.is_file() {
        return Err(format!("missing icon at {}", icon_path.display()));
    }
    let version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let major = env::var("CARGO_PKG_VERSION_MAJOR").unwrap_or_else(|_| "0".into());
    let minor = env::var("CARGO_PKG_VERSION_MINOR").unwrap_or_else(|_| "0".into());
    let patch = env::var("CARGO_PKG_VERSION_PATCH").unwrap_or_else(|_| "0".into());
    let icon_rc = icon_path
        .to_string_lossy()
        .replace('\\', "/")
        .replace('"', "\\\"");

    let rc_content = format!(
        r#"1 ICON "{icon_rc}"

1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "CompanyName", "RustedNewfie\0"
            VALUE "FileDescription", "Nufolio - EPUB Metadata & Cover Editor\0"
            VALUE "FileVersion", "{major}.{minor}.{patch}.0\0"
            VALUE "InternalName", "nufolio-epub-editor\0"
            VALUE "LegalCopyright", "MIT License - RustedNewfie\0"
            VALUE "OriginalFilename", "nufolio-epub-editor.exe\0"
            VALUE "ProductName", "Nufolio - EPUB Metadata & Cover Editor\0"
            VALUE "ProductVersion", "{version}\0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
"#
    );

    let rc_path = out_dir.join("nufolio.rc");
    fs::write(&rc_path, rc_content).map_err(|e| format!("write nufolio.rc: {e}"))?;
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();

    if target_env == "gnu" {
        let out_obj = out_dir.join("nufolio_res.o");
        let windres = find_in_path("windres")
            .or_else(|| find_in_path("windres.exe"))
            .ok_or_else(|| "windres not found in PATH".to_string())?;
        let status = Command::new(windres)
            .arg("-i")
            .arg(&rc_path)
            .arg("-o")
            .arg(&out_obj)
            .status()
            .map_err(|e| format!("run windres: {e}"))?;
        if !status.success() {
            return Err(format!("windres exited with {status}"));
        }
        println!(
            "cargo:rustc-link-arg-bin=nufolio-epub-editor={}",
            out_obj.display()
        );
        return Ok(());
    }

    let rc_exe = find_rc_exe(&target_arch)
        .ok_or_else(|| "rc.exe not found in PATH or Windows Kits".to_string())?;
    let out_res = out_dir.join("nufolio.res");
    let status = Command::new(rc_exe)
        .arg("/nologo")
        .arg("/fo")
        .arg(&out_res)
        .arg(&rc_path)
        .status()
        .map_err(|e| format!("run rc.exe: {e}"))?;
    if !status.success() {
        return Err(format!("rc.exe exited with {status}"));
    }
    println!(
        "cargo:rustc-link-arg-bin=nufolio-epub-editor={}",
        out_res.display()
    );
    Ok(())
}

fn find_in_path(exe: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(exe);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn find_rc_exe(target_arch: &str) -> Option<PathBuf> {
    if let Some(p) = find_in_path("rc.exe") {
        return Some(p);
    }
    let sdk_arch = match target_arch {
        "aarch64" => "arm64",
        "x86" => "x86",
        _ => "x64",
    };
    for var in ["ProgramFiles(x86)", "ProgramFiles"] {
        let Some(root) = env::var_os(var) else {
            continue;
        };
        let bin_dir = Path::new(&root).join("Windows Kits").join("10").join("bin");
        let Ok(entries) = fs::read_dir(bin_dir) else {
            continue;
        };
        let mut versions: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect();
        versions.sort_by(|a, b| parse_sdk_version(b).cmp(&parse_sdk_version(a)));
        for ver_dir in versions {
            let candidate = ver_dir.join(sdk_arch).join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn parse_sdk_version(path: &Path) -> (bool, Vec<u64>, String) {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let parts: Option<Vec<u64>> = name.split('.').map(|s| s.parse::<u64>().ok()).collect();
    match parts {
        Some(nums) if !nums.is_empty() => (true, nums, name),
        _ => (false, Vec::new(), name),
    }
}
