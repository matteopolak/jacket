use super::{
    DocSegment, Kind, Link, Page, Programs, Segment, chapters, editor_fences, file_caption,
    file_labels, neighbours, promote, read_programs, repo_path, segments, split,
};

#[test]
fn book_pages_link_to_the_pages_beside_them() {
    let order: Vec<(String, Link)> = ["Contents", "One", "Two"]
        .iter()
        .enumerate()
        .map(|(n, label)| {
            (
                format!("learn/{n}.html"),
                Link {
                    href: format!("/learn/{n}"),
                    label: (*label).into(),
                },
            )
        })
        .collect();
    let at = |n: usize| {
        let (prev, next) = neighbours(&order, &format!("learn/{n}.html"));

        (prev.map(|l| l.label), next.map(|l| l.label))
    };

    // The first page has nothing before it and the last nothing after.
    assert_eq!(at(0), (None, Some("One".into())));
    assert_eq!(at(1), (Some("Contents".into()), Some("Two".into())));
    assert_eq!(at(2), (Some("One".into()), None));
    assert_eq!(neighbours(&order, "other.html").0.map(|l| l.label), None);
}

#[test]
fn a_book_lists_the_chapters_its_contents_link_under_each_part() {
    let found = chapters(
        "# Book\n\nSee [the reference](../ref.md).\n\n## Basics\n\n1. [Hello](hello.md): first.\n2. [`Types`](types.md#top) and [more](x.md)\n\n```\n- [no](code.md)\n```\n\n## Later\n\n- [Web](https://e.com/a.md), [Build](build.md)\n",
    );
    let found: Vec<(&str, &str, &str)> = found
        .iter()
        .map(|(p, l, f)| (p.as_str(), l.as_str(), f.as_str()))
        .collect();

    assert_eq!(
        found,
        [
            ("Basics", "Hello", "hello.md"),
            ("Basics", "Types", "types.md"),
            ("Later", "Build", "build.md"),
        ]
    );
}

#[test]
fn book_blocks_are_editors_unless_they_say_fragment() {
    let md = "```jai\nmain :: () {}\n```\n\n```jai fragment\nx := 1;\n```\n\n```jai example\ny\n```\n\n```sh\nls\n```\n";
    let found: Vec<usize> = editor_fences(md, true).iter().map(|(l, ..)| *l).collect();

    assert_eq!(found, [1]);
    assert!(editor_fences(md, false).is_empty());
    let opted = editor_fences("```jai editor\nmain :: () {}\n```\n", false);

    assert_eq!(opted.len(), 1);
    assert_eq!(opted[0].2, "main :: () {}\n");
}

#[test]
fn only_a_books_blocks_are_editors_without_saying_so() {
    assert!(Kind::Book.book());
    assert!(!Kind::Spec.book());
    assert!(!Kind::Plain.book());
}

#[test]
fn a_spec_lists_its_parts_like_a_book_does() {
    let contents = "# Spec\n\n## Basics\n\n- [Defer](defer.md): The `defer` statement.\n- [Index](index-keywords.md)\n\n## Types\n\n- [Pointers](pointers.md)\n";

    assert_eq!(
        chapters(contents),
        [
            ("Basics".into(), "Defer".into(), "defer.md".into()),
            ("Basics".into(), "Index".into(), "index-keywords.md".into()),
            ("Types".into(), "Pointers".into(), "pointers.md".into()),
        ]
    );
}

fn page(md: &str) -> Page {
    Page {
        name: "p".into(),
        md: md.into(),
        repo: "page.md".into(),
        path: "p.html".into(),
        heading: String::new(),
        trail: Vec::new(),
        consoles: super::Consoles::default(),
        kind: Kind::Book,
        programs: Programs::default(),
    }
}

#[test]
fn a_first_line_naming_a_file_is_an_error_that_asks_for_program() {
    let found = file_labels(&page(
        "```jai fragment\n// calc/build.jai\nx := 1;\n```\n\n```jai fragment program=a.jai\n// calc/b.jai\n```\n\n```jai fragment\n// a note about a.jai\nx := 1;\n```\n",
    ));

    assert_eq!(found.len(), 1);
    assert!(found[0].starts_with("page.md:1: "), "{found:?}");
    assert!(found[0].contains("program=PATH"), "{found:?}");
}

#[test]
fn a_fragment_that_shows_lines_of_a_file_must_find_them_there() {
    let dir = test_support::TempDir::new("guide-fragments");

    std::fs::write(dir.join("build.jai"), "a :: 1;\nb :: 2;\nc :: 3;\n").unwrap();
    let ok = "```jai fragment program=build.jai\nb :: 2;\nc :: 3;\n```\n";
    let programs = read_programs(&dir, "guide.md", ok, true).unwrap();

    assert_eq!(programs["build.jai"], "a :: 1;\nb :: 2;\nc :: 3;\n");

    let drifted = "```jai fragment program=build.jai\nb :: 20;\n```\n";
    let err = read_programs(&dir, "guide.md", drifted, true).unwrap_err();

    assert!(
        err.contains("guide.md:1: a block of program=build.jai: its lines are not in the program"),
        "{err}"
    );
}

#[test]
fn a_files_caption_is_its_path_under_the_examples_folder_without_the_chapter() {
    assert_eq!(
        file_caption("../examples/build-programs/calc/build.jai"),
        "calc/build.jai"
    );
    assert_eq!(file_caption("calculator/memory.jai"), "memory.jai");
}

fn code(info: &str) -> Segment {
    Segment::Code {
        info: info.into(),
        code: "x\n".into(),
    }
}

#[test]
fn an_example_and_what_follows_from_it_are_one_group() {
    let segs = [
        code("jai example"),
        code("diagnostic"),
        code("jai fixed"),
        code("jai"),
    ];
    let out = segments(&segs, &super::Consoles::default(), None);

    assert_eq!(out.len(), 2);
    let DocSegment::Group {
        parts,
    } = &out[0]
    else {
        panic!("the first three fences are a group");
    };
    let labels: Vec<_> = parts.iter().map(|p| p.label.as_str()).collect();

    assert_eq!(labels, ["Example", "Diagnostic", "Fixed"]);
    assert!(matches!(out[1], DocSegment::Code { .. }));
    // Without an example before it, a diagnostic is a plain block.
    assert!(matches!(
        segments(&[code("diagnostic")], &super::Consoles::default(), None)[0],
        DocSegment::Code { .. }
    ));
}

#[test]
fn repo_links_resolve_from_the_page() {
    assert_eq!(
        repo_path("docs/reference/lint-rules.md", "../tools/jailint.md"),
        "docs/tools/jailint.md"
    );
    assert_eq!(
        repo_path("docs/reference/a.md", "b.md"),
        "docs/reference/b.md"
    );
}

#[test]
fn sections_split_at_their_headings() {
    let (intro, groups) = split(
        "# T\n\nIntro.\n\n## A\n\nAbout A.\n\n### one\n\nOne.\n\n```\n### not\n```\n\n### two\n\nTwo.\n",
    );

    assert_eq!(intro, "# T\n\nIntro.\n\n");
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "A");
    assert_eq!(groups[0].prose, "\nAbout A.\n\n");
    let names: Vec<_> = groups[0].entries.iter().map(|(n, _)| n.as_str()).collect();

    assert_eq!(names, ["one", "two"]);
    assert!(groups[0].entries[0].1.contains("### not"));
}

#[test]
fn entry_headings_move_up_two_levels() {
    assert_eq!(
        promote("#### Options\n##### Deep\n```\n#### kept\n```\n## Kept\n"),
        "## Options\n### Deep\n```\n#### kept\n```\n## Kept\n"
    );
}

#[test]
fn a_page_with_a_trail_ends_its_breadcrumb_with_itself_unlinked_and_one_without_has_none() {
    let mut p = page("# p\n");

    assert!(super::crumbs(&p).is_empty());

    p.trail = vec![
        ("Spec".into(), Some("/spec".into())),
        ("Core".into(), Some("/spec#core".into())),
    ];
    let crumbs = super::crumbs(&p);
    let labels: Vec<_> = crumbs.iter().map(|c| c.label.as_str()).collect();
    let hrefs: Vec<_> = crumbs.iter().map(|c| c.href.as_deref()).collect();

    assert_eq!(labels, ["Spec", "Core", "p"]);
    assert_eq!(hrefs, [Some("/spec"), Some("/spec#core"), None]);
}
