use std::{fs::OpenOptions, io::Write, path::Path};

pub(crate) const BUILD_LABEL: &str = concat!(
    "v",
    env!("CARGO_PKG_VERSION"),
    " · Build ",
    env!("MATHSAVER_BUILD_SHORT")
);
pub(crate) const BUILD_REVISION: &str =
    concat!("Source revision: ", env!("MATHSAVER_BUILD_REVISION"), ".");

pub(crate) fn write_report(path: &Path) -> std::io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    writeln!(file, "{BUILD_LABEL}\n{BUILD_REVISION}")
}
