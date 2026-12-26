// Standalone test crate compiled only by credential_review.py in a temporary workspace.
use std::{env, fs, path::PathBuf};
pub enum Error {
    NoEntry,
    Locked,
}
pub struct Entry(PathBuf);
type Result<T> = std::result::Result<T, Error>;
impl Entry {
    fn log(&self, op: &str) {
        use std::io::Write;
        let name = self.0.file_name().unwrap().to_str().unwrap();
        let service = if name.starts_with("pulsebar.bound-") {
            "bound"
        } else if name.starts_with("pulsebar-pb1-") {
            "desktop"
        } else {
            "legacy"
        };
        let mut f = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(self.0.parent().unwrap().join("calls"))
            .unwrap();
        f.write_all(format!("{service} {op}\n").as_bytes()).unwrap();
    }

    pub fn new(service: &str, name: &str) -> Result<Self> {
        let base = PathBuf::from(env::var_os("PULSEBAR_TEST_VAULT").unwrap());
        assert!(base.ends_with("test-vault"));
        assert!(matches!(service, "pulsebar" | "pulsebar.bound"));
        assert!(name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'));
        let entry = Self(base.join(format!("{service}-{name}")));
        entry.log("open");
        Ok(entry)
    }
    pub fn get_password(&self) -> Result<String> {
        self.log("read");
        if env::var_os("MOCK_LOCK").is_some() {
            return Err(Error::Locked);
        }
        fs::read_to_string(&self.0).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Error::NoEntry
            } else {
                Error::Locked
            }
        })
    }
    pub fn get_attributes(&self) -> Result<()> {
        self.log("attributes");
        self.get_password().map(drop)
    }
    pub fn set_password(&self, value: &str) -> Result<()> {
        self.log("write");
        if env::var_os("MOCK_LOCK").is_some() {
            return Err(Error::Locked);
        }
        fs::write(&self.0, value).map_err(|_| Error::Locked)
    }
    pub fn delete_credential(&self) -> Result<()> {
        self.log("delete");
        fs::remove_file(&self.0).map_err(|_| Error::Locked)
    }
}
