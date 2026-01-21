fn main() {
    // Tauri build
    tauri_build::build();

    // Protobuf code generation
    prost_build::compile_protos(
        &["../../proto/tunnel.proto"],
        &["../../proto/"],
    ).expect("Failed to compile protos");
}
