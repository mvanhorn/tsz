//! Regression tests for the `ensure_refs_resolved` closure memo.
//!
//! Relation preconditioning resolves a type's reachable lazy-`DefId`/type-query
//! closure into the type environment. The memo records every type visited by a
//! closure-complete walk (not just the root) in `CheckerContext::refs_resolved`
//! so that each distinct method signature on a huge lib interface (the
//! `Document`/`Window` family) skips the shared, already-resolved subgraph
//! instead of re-walking it — the cost was 23-66ms per distinct method.
//!
//! Behavior must be byte-identical: method calls on lib-interface receivers
//! still resolve, and wrong arguments still produce their diagnostics after
//! the memoized walk is skipped.

use crate::context::{CheckerOptions, LibContext};
use crate::query_boundaries::common::TypeInterner;
use crate::state::CheckerState;
use crate::test_utils::{check_source_with_libs, load_default_lib_files};
use std::sync::Arc;
use tsz_binder::BinderState;
use tsz_parser::parser::ParserState;

fn strict_codes_with_libs(source: &str) -> Vec<u32> {
    let libs = load_default_lib_files();
    check_source_with_libs(
        source,
        "test.ts",
        CheckerOptions {
            strict: true,
            ..CheckerOptions::default()
        },
        &libs,
    )
    .into_iter()
    .map(|diagnostic| diagnostic.code)
    .filter(|&code| code != 2318)
    .collect()
}

/// Distinct method calls on the same lib interface receiver: later calls take
/// the memoized-subgraph skip and must still resolve cleanly.
#[test]
fn distinct_lib_methods_resolve_after_memoized_walk() {
    let codes = strict_codes_with_libs(
        r##"
declare const host: Document;
const byId = host.getElementById("a");
const bySel = host.querySelector("#b");
host.addEventListener("click", () => {});
const made = host.createElement("div");
"##,
    );
    assert!(
        codes.is_empty(),
        "distinct lib-interface method calls must resolve cleanly, got: {codes:?}"
    );
}

/// The skip must not weaken checking: a wrong argument to a method resolved
/// through the memoized closure still fails assignability.
#[test]
fn memoized_walk_keeps_negative_diagnostics() {
    let codes = strict_codes_with_libs(
        r##"
declare const host: Document;
const first = host.getElementById("a");
const bad: number = host.querySelector("#b");
host.createElement(123);
"##,
    );
    assert!(
        codes.contains(&2322),
        "querySelector result assigned to number must trip TS2322, got: {codes:?}"
    );
    assert!(
        codes.iter().any(|&code| code == 2345 || code == 2769),
        "createElement(123) must trip TS2345/TS2769, got: {codes:?}"
    );
}

/// Global augmentation merges into the lib interface; the merged member must
/// resolve and its diagnostics must fire alongside memoized lib closures.
#[test]
fn augmented_lib_member_checks_alongside_memoized_closure() {
    let codes = strict_codes_with_libs(
        r##"
export {};
declare global {
    interface Document {
        zetaProbe(flag: boolean): string;
    }
}
declare const host: Document;
const before = host.getElementById("a");
const merged: string = host.zetaProbe(true);
const bad: number = host.zetaProbe(true);
"##,
    );
    assert_eq!(
        codes,
        vec![2322],
        "augmented member must resolve (one TS2322 for the bad assignment), got: {codes:?}"
    );
}

/// Mechanics (the flip): a closure-complete walk memoizes the visited interior,
/// not just the walk roots. Checking one lib-interface method call must leave
/// far more than a handful of root entries in `refs_resolved`; without the
/// closure memo the set holds only the few exact relation roots.
#[test]
fn closure_complete_walk_memoizes_interior_types() {
    let libs = load_default_lib_files();
    let source = r##"
declare const host: Document;
const byId = host.getElementById("a");
"##;

    let mut parser = ParserState::new("test.ts".to_string(), source.to_string());
    let source_file = parser.parse_source_file();

    let mut binder = BinderState::new();
    binder.bind_source_file_with_libs(parser.get_arena(), source_file, &libs);

    let types = TypeInterner::new();
    let mut checker = CheckerState::new(
        parser.get_arena(),
        &binder,
        &types,
        "test.ts".to_string(),
        CheckerOptions {
            strict: true,
            ..CheckerOptions::default()
        },
    );
    let lib_contexts: Vec<LibContext> = libs
        .iter()
        .map(|lib| LibContext {
            arena: Arc::clone(&lib.arena),
            binder: Arc::clone(&lib.binder),
        })
        .collect();
    checker.ctx.set_lib_contexts(lib_contexts);
    checker.ctx.set_actual_lib_file_count(libs.len());

    checker.check_source_file(source_file);

    let memoized = checker.ctx.refs_resolved.borrow().len();
    assert!(
        memoized > 100,
        "a closure-complete walk over a lib method's referenced types must \
         memoize the visited interior (expected hundreds of entries, got {memoized}); \
         root-only memoization re-walks the closure per distinct method"
    );
}
