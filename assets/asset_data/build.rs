fn main() {
    println!("cargo::rerun-if-changed=../printers.toml");
    println!("cargo::rerun-if-changed=../teapot.stl");
}
