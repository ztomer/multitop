// A test crate: the restriction lints are policy for production code and
// exempt for test code (clippy.toml).
#![cfg(test)]

//! `ProcName` reads as the `&str` it holds through every trait a caller
//! reaches for, and `size_line` is the spelling `parse_size_line` reads.

use multitop_agent::proc_name::ProcName;
use multitop_agent::stdin_watch::{parse_size_line, size_line};

#[test]
fn a_proc_name_reads_as_its_text_every_way() {
    let name = ProcName::from("kworker/0:1");
    let as_ref: &str = name.as_ref();
    assert_eq!(as_ref, "kworker/0:1");
    assert_eq!(format!("{name}"), "kworker/0:1");
    assert_eq!(format!("{name:?}"), "\"kworker/0:1\"");
    assert_eq!(name, *"kworker/0:1");
    assert_ne!(name, *"kworker/0:2");
    assert_eq!(name, ProcName::new("kworker/0:1"));
}

#[test]
fn size_line_is_what_parse_size_line_reads() {
    let line = size_line(132, 43);
    assert_eq!(line, "size 132 43\n");
    assert_eq!(parse_size_line(line.trim_end().as_bytes()), Some((132, 43)));
}
