//! Fuzzes what RW does with a map, which can come from a stranger (D-26):
//! reading it, and checking it against a change.
//!
//! The change is the one the conformance maps describe, so that an input
//! grown from one of them gets past "this map is for another change" and
//! into the rules. The repository is built once, when the fuzzer starts.
#![no_main]

use std::cell::RefCell;

use libfuzzer_sys::fuzz_target;
use rw_fuzz::support::Conformance;
use rw_map::GitTrees;

thread_local! {
    /// The repository and what RW has read of its trees so far. The trees
    /// are read from git once, so most inputs start no process.
    static WORLD: (&'static Conformance, RefCell<GitTrees<'static>>) = {
        let conformance: &'static Conformance = Box::leak(Box::new(Conformance::build()));
        (conformance, RefCell::new(conformance.trees()))
    };
}

fuzz_target!(|text: &[u8]| {
    WORLD.with(|(conformance, trees)| {
        if let Err(broken) = conformance.hold(&mut *trees.borrow_mut(), text) {
            panic!("{broken}");
        }
    });
});
