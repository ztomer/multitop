//! launchd's jobs from the machine itself, without a program: the label in
//! each property list, and when a process started.
//!
//! A pass used to start `plutil` once per property list and then `ps`, about
//! 28 programs every few minutes (MON.AGENTLABELS). Nothing here is kept
//! between passes: a changed file and a restarted job are read as they are.

use std::collections::HashMap;
use std::path::Path;

/// The `Label` of the property list at `path`, as `plutil -extract Label raw`
/// prints it: XML, binary or the old text form. `None` for a file that is no
/// property list, has no label (an updater's empty stub is not a job), or
/// has one that is no name: launchd loads no such job.
#[cfg(target_os = "macos")]
#[must_use]
pub fn label_of(path: &Path) -> Option<String> {
    let file = plist::Value::from_file(path).ok()?;
    let label = match file.as_dictionary()?.get("Label")? {
        plist::Value::String(label) => label.trim().to_string(),
        plist::Value::Integer(label) => label.to_string(),
        _ => return None,
    };
    (!label.is_empty()).then_some(label)
}

/// There is no launchd here, so no file is one of its jobs.
#[cfg(not(target_os = "macos"))]
#[must_use]
pub const fn label_of(_path: &Path) -> Option<String> {
    None
}

/// When each of `pids` started, epoch seconds. One that has gone is left out.
#[must_use]
pub fn started(pids: &[u32]) -> HashMap<u32, i64> {
    pids.iter()
        .filter_map(|&pid| Some((pid, crate::sys::start_of(pid)?)))
        .collect()
}
