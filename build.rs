fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("assets/icon.ico").set("ProductName", "HUD iRacing").set("FileDescription", "HUD iRacing");
    // Sem o compilador de recursos do Windows o programa funciona igual, só fica sem ícone próprio.
    if let Err(e) = r.compile() {
        println!("cargo:warning=sem ícone no .exe: {e}");
    }
}
