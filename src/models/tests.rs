//! Tests for the shared model types and their error formatting.

use std::io;

use super::*;

#[test]
fn import_error_display_names_the_open_path_and_source() {
    let error = ImportError::Open {
        path: "missing.csv".to_owned(),
        source: io::Error::new(io::ErrorKind::NotFound, "no such file"),
    };

    let text = error.to_string();

    assert!(text.contains("missing.csv"));
    assert!(text.contains("no such file"));
    assert!(std::error::Error::source(&error).is_some());
}

#[test]
fn import_error_display_and_source_cover_read_write_and_finish() {
    let read = ImportError::Read(csv::Error::from(io::Error::other("read boom")));
    assert_eq!(read.to_string(), "reading input failed");
    assert!(std::error::Error::source(&read).is_some());

    let write = ImportError::Write(csv::Error::from(io::Error::other("write boom")));
    assert_eq!(write.to_string(), "writing output failed");
    assert!(std::error::Error::source(&write).is_some());

    let finish = ImportError::Finish(io::Error::other("flush boom"));
    assert_eq!(finish.to_string(), "writing output failed");
    assert!(std::error::Error::source(&finish).is_some());
}
