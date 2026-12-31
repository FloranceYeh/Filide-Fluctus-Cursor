fn main() {
    println!("cargo:rerun-if-changed=../../assets/app-icon.ico");
    println!("cargo:rerun-if-changed=../../assets/ffcpack-file-icon.ico");
    println!("cargo:rerun-if-changed=../../assets/ffmpack-file-icon.ico");
    println!("cargo:rerun-if-changed=../../assets/ffapack-file-icon.ico");
    println!("cargo:rerun-if-changed=../../assets/app.manifest");
    println!("cargo:rerun-if-changed=../../assets/default-config.json");
    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/app-icon.ico");
        // Second icon resource (,1) used by HKCU .ffcpack DefaultIcon association.
        res.set_icon_with_id("../../assets/ffcpack-file-icon.ico", "2");
        // Third icon resource (,2) reserved for HKCU .ffmpack DefaultIcon association.
        res.set_icon_with_id("../../assets/ffmpack-file-icon.ico", "3");
        // Fourth icon resource (,3) used by HKCU .ffapack DefaultIcon association.
        res.set_icon_with_id("../../assets/ffapack-file-icon.ico", "4");
        res.set_manifest_file("../../assets/app.manifest");
        res.set("FileDescription", "Filide Fluctus Cursor");
        res.set("ProductName", "Filide Fluctus Cursor");
        res.set("InternalName", "Filide-Fluctus-Cursor");
        res.set("OriginalFilename", "Filide-Fluctus-Cursor.exe");
        if let Err(err) = res.compile() {
            println!("cargo:warning=failed to embed Windows icon/manifest: {err}");
        }
    }
}
