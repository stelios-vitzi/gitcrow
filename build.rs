fn main() {
    println!("cargo:rerun-if-changed=assets/icons/icon.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icons/icon.ico")
            .set("ProductName", "VijiGit")
            .set("FileDescription", "VijiGit");
        if let Err(error) = res.compile() {
            println!("cargo:warning=Could not embed the Windows icon: {error}");
        }
    }
}
