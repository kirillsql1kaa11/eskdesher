#[cfg(windows)]
fn main() {
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("assets/icon.ico");
    resource.set("ProductName", "ЕСКДЕШЕР");
    resource.set("FileDescription", "Форматирование документов .docx по правилам ЕСКД");
    resource.set("CompanyName", "Kirill Sqweezy");
    resource.set("LegalCopyright", "Copyright (c) 2026 Kirill Sqweezy");
    resource.compile().expect("failed to compile Windows resources");
}

#[cfg(not(windows))]
fn main() {}
