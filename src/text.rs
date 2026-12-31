//! The language of the interface. Every text stands where it is used, in all of them.
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// Codes and own names, in the order of the texts given to `t`.
pub const INTERFACE: [(&str, &str); 3] = [("en", "English"), ("de", "Deutsch"), ("ru", "Русский")];

static CURRENT: AtomicUsize = AtomicUsize::new(0);

pub fn set(language: usize) {
    CURRENT.store(language.min(INTERFACE.len() - 1), Relaxed);
}

pub fn t(texts: [&'static str; 3]) -> &'static str {
    texts[CURRENT.load(Relaxed)]
}
