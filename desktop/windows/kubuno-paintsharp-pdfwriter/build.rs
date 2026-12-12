fn main() {
    // The Win32 manifest and icon are embedded only in the Windows binary; off Windows (the portable
    // Linux and macOS builds of the same workspace) this build script does nothing.
    #[cfg(windows)]
    {
        // DPI awareness + common controls v6, like the other Kubuno desktop apps.
        embed_manifest::embed_manifest(embed_manifest::new_manifest("Kubuno.Paintsharp.PdfWriter")).expect("unable to embed application manifest");
        // The app icon: built from the module's own web logo (core/web/public/paintsharp-pdfwriter-logo.png).
        let mut res = winresource::WindowsResource::new();
        res.set_icon_with_id("assets/pdfwriter.ico", "app_icon");
        res.compile().expect("unable to embed icon resource");
        println!("cargo:rerun-if-changed=assets/pdfwriter.ico");
    }
    println!("cargo:rerun-if-changed=build.rs");
}
