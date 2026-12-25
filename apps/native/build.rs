//! Gives the window its icon, and embeds it, the version details and the manifest in the Windows programs.

#[path = "build/icon.rs"]
mod icon;

use std::{env, fs, path::PathBuf};

/// Libraries come from the system, never from the folder the programs are in, where a careless download may have put
/// one with the name of a system library.
///
/// The first flag says so for those that are loaded before `main`. It does not reach the ones that these bring along
/// themselves: GLU32 with OpenGL and SspiCli with secur32. So the two that do that are only loaded when they are
/// needed, and by then `trust_only_the_system` has told Windows where to look. `scripts/planted.mjs` tries it out.
fn trust_only_the_system() {
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    println!("cargo:rustc-link-arg-bins=/DELAYLOAD:secur32.dll");
    println!("cargo:rustc-link-arg-bins=/DELAYLOAD:opengl32.dll");
    println!("cargo:rustc-link-arg-bins=delayimp.lib");
    // The program for AI apps draws nothing, so there it finds nothing to put off.
    println!("cargo:rustc-link-arg-bins=/IGNORE:4199");
}

const MANIFEST: &str = r#"
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
        processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
    </windowsSettings>
  </application>
</assembly>
"#;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=build/icon.rs");
    let brand = PathBuf::from("../../assets/brand");
    println!("cargo:rerun-if-changed={}", brand.display());
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let ico = out.join("icon.ico");
    fs::write(&ico, icon::ico(&brand)).expect("write icon.ico");
    fs::write(out.join("icon.rgba"), icon::rgba(&brand, icon::WINDOW_SIZE))
        .expect("write icon.rgba");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        trust_only_the_system();
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon(&ico.to_string_lossy())
        .set("ProductName", "Roadie")
        .set("FileDescription", "Roadie")
        .set_manifest(MANIFEST);
    // Without the Windows SDK's resource compiler the app still works, only without its icon.
    if let Err(e) = res.compile() {
        println!("cargo:warning=no icon or version info in the exe: {e}");
    }
}
