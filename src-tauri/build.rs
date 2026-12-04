// Tauri reads tauri.conf.json here, puts the page of the front end into the program, and does
// the steps that a bundle needs. Nothing else is built.
//
// The page is put in here, before the program is compiled, and taken up with
// `tauri_build_context!`. Done during the compile, by `generate_context!`, the packed copies of
// the page were written after the compile had begun, so cargo took them for changed and
// compiled the program a second time at the next build.
fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new().codegen(tauri_build::CodegenContext::new()),
    )
    .expect("the window could not be prepared");
}
