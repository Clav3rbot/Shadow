fn main() {
    winresource::WindowsResource::new()
        .set_icon("assets/shadow.ico")
        .compile()
        .expect("risorse dell'exe");
}
