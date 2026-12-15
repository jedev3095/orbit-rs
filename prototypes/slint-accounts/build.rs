// the mitochondria knows what it did
fn main() {
    let config = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/accounts.slint", config).expect("compile Accounts UI");
}
