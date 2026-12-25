//! What `#[derive(Args)]` makes of declarations that no tool here writes yet.
use argdef::Args;

/** A tool.
 *
 * It does one thing.
 */
#[derive(Args, Default)]
#[args(name = "demo", usage = "demo [options]")]
struct Block {
    /** Say more
     * about it.
     */
    #[arg(name = "-verbose")]
    verbose: bool,
    /// The level.
    #[arg(name = "-level", section = "Options")]
    level: Option<u8>,
}

#[derive(Args, Default)]
#[args(name = "shared", usage = "shared")]
struct Shared {
    #[arg(name = "-q")]
    quiet: bool,
}

#[derive(Args, Default)]
#[args(name = "twice", usage = "twice")]
struct Twice {
    #[arg(flatten)]
    shared: Shared,
    #[arg(name = "-q")]
    quick: bool,
}

#[test]
fn a_block_comment_is_help_without_its_stars() {
    let text = Block::spec().help().render(false);

    assert!(!text.contains('*'), "{text}");
    assert!(text.contains("It does one thing."), "{text}");
    assert!(text.contains("about it."), "{text}");
}

#[test]
fn options_with_and_without_that_section_share_one_heading() {
    let text = Block::spec().help().render(false);

    assert_eq!(text.matches("Options:").count(), 1, "{text}");
}

#[test]
#[should_panic(expected = "`-q` is spelt by more than one option")]
fn a_spelling_repeated_across_flatten_is_refused() {
    let _ = Twice::spec();
}
