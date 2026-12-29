fn main() {
    #[cfg(windows)]
    {
        let icon = "../../assets/newyear/images/icon.ico";
        println!("cargo:rerun-if-changed={icon}");
        let mut res = winresource::WindowsResource::new();
        res.set_icon(icon).set("ProductName", "Новогодняя Зума").set("FileDescription", "Новогодняя Зума");
        // Без Windows SDK игра всё равно соберётся, просто без значка.
        if let Err(e) = res.compile() {
            println!("cargo:warning=значок exe не добавлен: {e}");
        }
    }
}
