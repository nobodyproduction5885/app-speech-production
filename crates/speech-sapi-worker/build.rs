fn main(){
    println!("cargo:rerun-if-changed=native/sapi.cpp");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref()==Ok("windows") {
        cc::Build::new().cpp(true).file("native/sapi.cpp").flag_if_supported("/std:c++17").define("UNICODE",None).define("_UNICODE",None).compile("speech_sapi");
        for library in ["ole32","sapi","uuid"] {println!("cargo:rustc-link-lib={library}");}
    }
}
