fn main() {
    println!("cargo:rerun-if-changed=native/process.cpp");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref()==Ok("windows") {
        cc::Build::new().cpp(true).file("native/process.cpp").flag_if_supported("/std:c++17").define("UNICODE",None).define("_UNICODE",None).compile("speech_process");
    }
}
