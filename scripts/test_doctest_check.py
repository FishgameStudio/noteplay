from pathlib import Path

from .check_missing_doctest import scan

def test_doctest_check():
    # No content -> Success
    assert not scan("", Path.cwd())

    # Public function without doctests -> Failure
    assert scan("""
/// xxx
pub fn foo();
""", Path.cwd())

    # With attributes & qualifiers
    assert scan("""
/// xxx
/// xxx
#[foo]
#[bar(baz = "qux")]
pub unsafe fn quux();
""", Path.cwd())

    # With doctests -> Success
    assert not scan("""
/// ```
/// let x = 1;
/// ```
#[foo]
pub fn bar();
""", Path.cwd())

    # Private / non-pub functions -> Success
    assert not scan("""
/// xxx
fn foo();
/// xxx
pub(crate) fn bar();
""", Path.cwd())

    # Public macros without doctests -> Failure
    assert scan("""
/// some macro
#[macro_export]
macro_rules! my_macro {
    () => {};
}
""", Path.cwd())

    # Macro with doctest fence -> Success
    assert not scan("""
/// ```
/// example
/// ```
#[macro_export]
macro_rules! another_macro {
    () => {};
}
""", Path.cwd())

    # macro_rules without #[macro_export] -> skip, success
    assert not scan("""
/// no fence here
macro_rules! internal_macro {
    () => {};
}
""", Path.cwd())
