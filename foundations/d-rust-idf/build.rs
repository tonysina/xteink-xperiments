fn main() {
    embuild::espidf::sysenv::output();
    // cap-* builds need sdkconfig.caps (FATFS long names, NimBLE bonds in NVS).
    println!("cargo:rerun-if-env-changed=ESP_IDF_SDKCONFIG_DEFAULTS");
    let defaults = std::env::var("ESP_IDF_SDKCONFIG_DEFAULTS").unwrap_or_default();
    if std::env::var_os("CARGO_FEATURE_CAPS").is_some() && !defaults.contains("sdkconfig.caps") {
        panic!("cap-* features need ESP_IDF_SDKCONFIG_DEFAULTS=\"sdkconfig.defaults;sdkconfig.caps\" (see sdkconfig.caps)");
    }
}
