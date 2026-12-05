fn main() {
    println!("cargo:rerun-if-changed=build/windows.rc");
    println!("cargo:rerun-if-changed=build/icon.ico");

    embed_resource::compile_for(
        "build/windows.rc",
        ["superior"],
        embed_resource::ParamsIncludeDirs(["build"]),
    )
    .manifest_required()
    .expect("failed to embed the Windows application icon");
}
