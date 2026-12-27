//! When a notice ends, and that nothing else ends it.

use std::time::{Duration, SystemTime};

use super::{About, Level, Notices, Topic, MAX_NOTICES};

fn at(secs: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
}

fn say(list: &mut Notices, secs: u64, topic: Topic, level: Level, text: &str) {
    list.say(at(secs), About::App, topic, level, text.to_string());
}

fn texts(list: &Notices) -> Vec<&str> {
    list.all().iter().map(|n| n.text.as_str()).collect()
}

#[test]
fn a_newer_notice_on_the_same_matter_takes_the_place_and_the_time() {
    let mut list = Notices::default();
    say(&mut list, 1, Topic::Vault, Level::Information, "opening");
    say(&mut list, 2, Topic::Banner, Level::Information, "wide");
    say(&mut list, 3, Topic::Vault, Level::Information, "open");
    assert_eq!(texts(&list), ["wide", "open"]);
    // The same words again are news too: the time is the new one.
    say(&mut list, 9, Topic::Vault, Level::Information, "open");
    assert_eq!(texts(&list), ["wide", "open"]);
    assert_eq!(list.all()[1].said, at(9));
}

#[test]
fn only_reading_or_a_newer_error_ends_an_error_for_another_notice() {
    let mut list = Notices::default();
    say(&mut list, 1, Topic::Vault, Level::Error, "refused");
    say(&mut list, 2, Topic::Vault, Level::Information, "busy");
    assert_eq!(texts(&list), ["refused", "busy"]);
    say(&mut list, 3, Topic::Vault, Level::Error, "refused again");
    assert_eq!(texts(&list), ["refused again"]);
    list.mark_read(&[0]);
    say(&mut list, 4, Topic::Vault, Level::Information, "open");
    assert_eq!(texts(&list), ["open"]);
}

#[test]
fn a_notice_ends_when_its_cause_is_gone_or_its_screen_closes_after_it_was_read() {
    let mut list = Notices::default();
    say(&mut list, 1, Topic::StateSave, Level::Error, "not saved");
    say(&mut list, 2, Topic::StateLoad, Level::Error, "not read");
    say(&mut list, 3, Topic::Interval, Level::Warning, "often");
    list.end(&About::App, &Topic::StateSave);
    list.mark_read(&[1, 7]);
    list.end_read();
    assert_eq!(texts(&list), ["not read"]);
}

/// A result on the Settings screen answers a key; the ones before it, once
/// read, answered an earlier one. What the app itself said stays.
#[test]
fn a_settings_result_ends_the_ones_read_there_before() {
    let mut list = Notices::default();
    let settings = |list: &mut Notices, topic, text: &str| {
        list.say(
            at(1),
            About::Settings,
            topic,
            Level::Error,
            text.to_string(),
        );
    };
    settings(&mut list, Topic::ServerList, "not saved");
    settings(&mut list, Topic::Banner, "wide");
    say(&mut list, 1, Topic::StateLoad, Level::Error, "not read");
    assert_eq!(texts(&list).len(), 3, "both results of one key are there");
    list.mark_read(&[0, 2]);
    settings(&mut list, Topic::Import, "3 hosts");
    assert_eq!(texts(&list), ["wide", "not read", "3 hosts"]);
}

/// The bound drops the oldest of what matters least, says so, and takes no error.
#[test]
fn a_full_list_drops_no_error_and_counts_what_it_drops() {
    let mut list = Notices::default();
    let account = |n: usize| Topic::SavedPassword(format!("ann@host-{n}:22"));
    say(&mut list, 0, Topic::Banner, Level::Warning, "a warning");
    say(
        &mut list,
        0,
        Topic::Import,
        Level::Information,
        "for information",
    );
    for n in 0..MAX_NOTICES + 5 {
        say(
            &mut list,
            1,
            account(n),
            Level::Error,
            &format!("error {n}"),
        );
    }
    assert_eq!(list.dropped(), 2);
    let want: Vec<String> = (0..MAX_NOTICES + 5).map(|n| format!("error {n}")).collect();
    assert_eq!(texts(&list), want);
    // Nothing is left to drop but the new one itself, and it is counted.
    say(&mut list, 2, Topic::Banner, Level::Information, "wide");
    assert_eq!((texts(&list).len(), list.dropped()), (want.len(), 3));
    // Read to the last, the count goes with them.
    let all: Vec<usize> = (0..want.len()).collect();
    list.mark_read(&all[1..]);
    list.end_read();
    assert_eq!((texts(&list), list.dropped()), (vec!["error 0"], 3));
    list.mark_read(&[0]);
    list.end_read();
    assert_eq!(list, Notices::default());
}

#[test]
fn the_most_serious_come_first_and_of_those_the_newest() {
    let mut list = Notices::default();
    say(&mut list, 1, Topic::Vault, Level::Error, "old error");
    say(&mut list, 2, Topic::Interval, Level::Warning, "warning");
    say(&mut list, 3, Topic::StateLoad, Level::Error, "new error");
    say(
        &mut list,
        4,
        Topic::Banner,
        Level::Information,
        "information",
    );
    assert_eq!(list.ranked(|_| true), [2, 0, 1, 3]);
    assert_eq!(list.ranked(|n| n.level == Level::Warning), [1]);
}

/// A row that names another account since is the same row; one that is gone
/// takes what was said about it along.
#[test]
fn a_hosts_notice_follows_its_row() {
    let mut list = Notices::default();
    for host in ["ann@a:22", "ann@b:22"] {
        let about = About::Host(host.to_string());
        list.say(
            at(1),
            about,
            Topic::Interval,
            Level::Warning,
            host.to_string(),
        );
    }
    say(&mut list, 1, Topic::StateLoad, Level::Error, "not read");
    list.rekey(|key| (key == "ann@a:22").then(|| "bob@a:22".to_string()));
    assert_eq!(texts(&list), ["ann@a:22", "not read"]);
    assert_eq!(list.all()[0].about, About::Host("bob@a:22".to_string()));
}

/// Three signs and three words: colour carries nothing alone.
#[test]
fn every_level_has_its_own_sign_and_word() {
    let all = [Level::Information, Level::Warning, Level::Error];
    for (a, b) in [(0, 1), (0, 2), (1, 2)] {
        assert_ne!(all[a].sign(), all[b].sign());
        assert_ne!(all[a].word(), all[b].word());
    }
}
