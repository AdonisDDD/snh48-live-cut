//! Exercise a public checkout without the private distribution project.
include!("journey.rs");

impl Project {
    fn new() -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let scratch = env::var_os("TMPDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| base.join(".tmp"));
        Self::from_checkout(base, &scratch)
    }
}
