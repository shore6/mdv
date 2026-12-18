// Shared by the build scripts of `mdv` and `mdv-pdf` (pulled in with
// `include!`): embeds the icon, the application manifest and version
// information into the Windows executables.

fn embed_windows_resources() {
    use std::path::Path;

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let resources = Path::new(&manifest_dir).join("..").join("..").join("resources");
    let icon = resources.join("mdv.ico");
    let manifest = resources.join("app.manifest");
    println!("cargo:rerun-if-changed={}", icon.display());
    println!("cargo:rerun-if-changed={}", manifest.display());

    let name = std::env::var("CARGO_PKG_NAME").unwrap();
    let description = std::env::var("CARGO_PKG_DESCRIPTION").unwrap_or_default();
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let num = |v: &str| v.parse::<u16>().unwrap_or(0);
    let major = num(&std::env::var("CARGO_PKG_VERSION_MAJOR").unwrap());
    let minor = num(&std::env::var("CARGO_PKG_VERSION_MINOR").unwrap());
    let patch = num(&std::env::var("CARGO_PKG_VERSION_PATCH").unwrap());
    let quote = |p: &Path| p.display().to_string().replace('\\', "\\\\");
    let rc = format!(
        r#"#pragma code_page(65001)
1 ICON "{icon}"
1 24 "{manifest}"
1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "FileDescription", "{description}"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "{name}"
      VALUE "OriginalFilename", "{name}.exe"
      VALUE "ProductName", "mdv"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        icon = quote(&icon),
        manifest = quote(&manifest),
    );
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("app.rc");
    std::fs::write(&out, rc).unwrap();
    embed_resource::compile(&out, embed_resource::NONE)
        .manifest_optional()
        .unwrap();
}
