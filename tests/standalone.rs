//! Exercise a public checkout without the private distribution project.
include!("journey.rs");

impl Project {
    fn new() -> Self {
        fn copy(from: &Path, to: &Path) {
            assert!(!from.is_symlink());
            if from.is_file() {
                fs::copy(from, to).unwrap();
                return;
            }
            fs::create_dir_all(to).unwrap();
            for entry in fs::read_dir(from).unwrap() {
                let entry = entry.unwrap();
                let name = entry.file_name();
                if name == "target" || name.to_string_lossy().starts_with('.') {
                    continue;
                }
                copy(&entry.path(), &to.join(name));
            }
        }
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let scratch = env::var_os("TMPDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| base.join(".tmp"));
        fs::create_dir_all(&scratch).unwrap();
        let tmp = tempfile::Builder::new()
            .prefix("journey")
            .tempdir_in(scratch)
            .unwrap();
        let root = tmp.path().join("work");
        fs::create_dir_all(root.join("home/.config/IdolCut")).unwrap();
        let skill = tmp.path().join("snh48-live-cut");
        fs::create_dir_all(&skill).unwrap();
        for name in [
            "scripts",
            "templates",
            "references",
            "LICENSE",
            "SKILL.md",
            "README.md",
            "README.en.md",
        ] {
            copy(&base.join(name), &skill.join(name));
        }
        Project {
            _tmp: tmp,
            root,
            skill,
        }
    }
}
