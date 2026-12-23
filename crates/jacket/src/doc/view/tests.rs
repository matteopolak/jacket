use super::super::categories;
use super::super::model::{Item, Kind, Member, Module, Overload, Param, Parameter, TypeRef};
use super::super::site::Site;
use super::*;

fn fixture() -> Site {
    let mut site = Site::new(
        vec![
            Module {
                id: "Vendor/Nested".into(),
                docs: "A module.\n\n```jai\nx := 1;\n```".into(),
                experimental: true,
                category: Some(0),
                parameters: vec![Parameter {
                    name: "STRICT".into(),
                    ty: "bool".into(),
                    default: "false".into(),
                    doc: "Checks more.".into(),
                    refs: Vec::new(),
                }],
                // Deliberately put a foreign item first in source order.
                items: vec![
                    Item {
                        name: "MAX".into(),
                        kind: Kind::Constant,
                        binding: true,
                        value: "8".into(),
                        ..Item::default()
                    },
                    Item {
                        name: "own".into(),
                        kind: Kind::Constant,
                        docs: "Ours.".into(),
                        ..Item::default()
                    },
                    Item {
                        name: "Mode".into(),
                        kind: Kind::Enum,
                        binding: true,
                        members: vec![Member {
                            name: "FAST".into(),
                            ty: "1".into(),
                            ..Member::default()
                        }],
                        ..Item::default()
                    },
                ],
                ..Module::default()
            },
            Module {
                id: "Steady".into(),
                items: vec![Item {
                    name: "still".into(),
                    kind: Kind::Constant,
                    ..Item::default()
                }],
                ..Module::default()
            },
        ],
        Vec::new(),
        "/docs/".into(),
        "0.31.0".into(),
        String::new(),
        String::new(),
        false,
    );

    site.categories = vec![categories::Category {
        name: "Extensions".into(),
        badge: "extension".into(),
        tip: "Not part of the library".into(),
        color: "#1f7a8c".into(),
        color_dark: "#6cc4d4".into(),
    }];
    site
}

#[test]
fn badges_and_flags_are_resolved_before_rendering() {
    let site = fixture();
    let module = module(&site, 0);
    let Content::Module {
        title,
        sections,
        ..
    } = &module.page.content
    else {
        panic!()
    };

    assert!(title.experimental);
    let badge = title.category.as_ref().unwrap();

    assert_eq!(
        (&*badge.class, &*badge.label, &*badge.tip),
        ("cat-0", "extension", "Not part of the library")
    );
    assert!(
        sections
            .iter()
            .flat_map(|s| &s.groups)
            .flat_map(|g| &g.rows)
            .all(|r| r.experimental)
    );

    for page in &module.items {
        let Content::Item {
            title, ..
        } = &page.content
        else {
            panic!()
        };

        assert!(title.experimental);
        assert_eq!(title.category.as_ref().unwrap().class, "cat-0");
    }

    let steady = super::module(&site, 1);
    let Content::Module {
        title, ..
    } = &steady.page.content
    else {
        panic!()
    };

    assert!(!title.experimental);
    assert!(title.category.is_none());
    let shared = super::site(&site);

    assert!(
        shared
            .nav
            .iter()
            .flat_map(|c| &c.groups)
            .flat_map(|g| &g.links)
            .any(|l| l.experimental && l.label == "Nested")
    );
    assert!(shared.categories[0].styled && shared.categories[0].dark_override);
    let search: serde_json::Value =
        serde_json::from_str(&super::super::search::index(&site)).unwrap();
    let flags: Vec<_> = search["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r[6].as_u64().unwrap())
        .collect();

    assert_eq!(flags, [9, 11, 9, 11, 0, 0]);
    assert_eq!(search["cats"][0][0], "extension");
}

#[test]
fn foreign_rows_follow_own_rows_and_have_item_pages() {
    let bundle = module(&fixture(), 0);
    let Content::Module {
        sections, ..
    } = &bundle.page.content
    else {
        panic!()
    };
    let constants = sections.iter().find(|s| s.id == "constants").unwrap();
    let rows = &constants.groups[0].rows;

    assert_eq!(
        rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        ["own", "MAX"]
    );
    assert!(!rows[0].foreign && rows[1].foreign);
    assert_eq!(rows[1].href, "/docs/api/Vendor/Nested/MAX");
    let page = bundle
        .items
        .iter()
        .find(|p| p.path == "api/Vendor/Nested/MAX.html")
        .unwrap();
    let Content::Item {
        title,
        value_html,
        ..
    } = &page.content
    else {
        panic!()
    };

    assert!(title.foreign);
    assert!(!value_html.is_empty());
    let mode = sections.iter().find(|s| s.id == "types").unwrap();

    assert_eq!(mode.groups[0].rows[0].members[0].name, "FAST");
}

#[test]
fn generated_items_are_tagged_on_rows_pages_and_neighbours() {
    let mut site = fixture();

    site.modules[0].items[1].generated = true;
    let bundle = module(&site, 0);
    let Content::Module {
        sections, ..
    } = &bundle.page.content
    else {
        panic!()
    };
    let constants = sections.iter().find(|s| s.id == "constants").unwrap();
    let rows = &constants.groups[0].rows;

    assert!(rows[0].generated && !rows[1].generated);
    let page = bundle
        .items
        .iter()
        .find(|p| p.path == "api/Vendor/Nested/own.html")
        .unwrap();
    let Content::Item {
        title, ..
    } = &page.content
    else {
        panic!()
    };

    assert!(title.generated);
    let tagged: Vec<_> = bundle
        .nav
        .iter()
        .flatten()
        .filter(|l| l.generated)
        .map(|l| l.label.as_str())
        .collect();

    assert_eq!(tagged, ["own"]);
}

#[test]
fn parameters_and_outline_are_data() {
    let bundle = module(&fixture(), 0);
    let Content::Module {
        parameters, ..
    } = &bundle.page.content
    else {
        panic!()
    };
    let p = &parameters[0];

    assert_eq!(p.name, "STRICT");
    assert_eq!(p.type_html, "<span class=\"ty\">bool</span>");
    assert_eq!(p.default_html, "<span class=\"k\">false</span>");
    assert_eq!(p.default_separator, " = ");
    assert_eq!(p.doc_html, "Checks more.");
    assert!(
        matches!(&bundle.page.outline[0],Outline::Heading { id,label,sub: false } if id == "parameters" && label == "Module parameters")
    );
    let steady = module(&fixture(), 1);
    let Content::Module {
        parameters, ..
    } = &steady.page.content
    else {
        panic!()
    };

    assert!(parameters.is_empty());
}

#[test]
fn json_contract_has_tagged_content_and_ordered_segments() {
    let site = fixture();
    let shared = serde_json::to_value(super::site(&site)).unwrap();
    let keys: Vec<_> = shared
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();

    assert_eq!(
        keys,
        [
            "assets",
            "base",
            "categories",
            "footer_version",
            "format",
            "groups",
            "guide_files",
            "header_links",
            "icon",
            "index",
            "logo",
            "module_files",
            "name",
            "nav",
            "not_found",
            "repo",
            "resolve_links",
            "site_name",
            "version",
            "written_files"
        ]
    );
    assert_eq!(shared["format"], 10);
    assert_eq!(shared["index"]["content"]["kind"], "index");
    assert_eq!(shared["index"]["sidebar"]["kind"], "modules");
    let bundle = serde_json::to_value(module(&site, 0)).unwrap();

    assert_eq!(
        bundle
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["id", "items", "nav", "page"]
    );
    let content = &bundle["page"]["content"];

    assert_eq!(content["kind"], "module");
    assert_eq!(
        content["docs"][0],
        serde_json::json!({"kind":"html","prose_html":"<p class=\"lead\">A module.</p>\n"})
    );
    let example = &content["docs"][1];

    assert_eq!(example["kind"], "example");
    assert!(
        example["example"]["code_html"]
            .as_str()
            .unwrap()
            .contains('x')
    );
    assert!(example["example"]["id"].is_null());
    assert_eq!(bundle["items"][0]["content"]["kind"], "item");
    assert_eq!(bundle["items"][0]["sidebar"]["kind"], "item");
    assert_eq!(
        bundle["items"][0]["sidebar"]["back"]["href"],
        "/docs/api/Vendor/Nested"
    );
}

#[test]
fn grouped_procedures_list_each_item_once() {
    let procedure = |name: &str, group: &str, binding: bool| Item {
        name: name.into(),
        kind: Kind::Procedure,
        group: group.into(),
        binding,
        ..Item::default()
    };
    let mut site = fixture();

    site.modules[1].items = vec![
        procedure("open", "Window", false),
        procedure("play", "Audio", false),
        procedure("SDL_Init", "Window", true),
    ];
    let bundle = module(&site, 1);
    let Content::Module {
        sections, ..
    } = &bundle.page.content
    else {
        panic!()
    };
    let procedures = sections.iter().find(|s| s.id == "procedures").unwrap();
    let rows: Vec<_> = procedures
        .groups
        .iter()
        .flat_map(|g| g.rows.iter().map(|r| r.id.as_str()))
        .collect();

    assert_eq!(rows, ["open", "play", "SDL_Init"]);
}

fn declared_site() -> Site {
    let reference = |path: &str, file: &str, line: usize, private: bool| TypeRef {
        path: path.into(),
        file: file.into(),
        line,
        private,
    };

    Site::new(
        vec![
            Module {
                id: "Io".into(),
                items: vec![Item {
                    name: "Channel".into(),
                    kind: Kind::Struct,
                    file: "Io/channel.jai".into(),
                    line: 5,
                    scope: vec!["T".into()],
                    declaration: "Channel :: struct(T: Type) {\n    senders: Waiter;\n    allocator: Allocator;\n    next: *Channel(T);\n    limit: int;\n}".into(),
                    decl_refs: vec![
                        reference("Waiter", "Io/sync.jai", 3, true),
                        reference("Allocator", "prelude/allocation.jai", 31, true),
                        reference("Channel", "Io/channel.jai", 5, false),
                    ],
                    members: vec![
                        Member {
                            name: "senders".into(),
                            ty: "Waiter".into(),
                            refs: vec![reference("Waiter", "Io/sync.jai", 3, true)],
                            line: Some(1),
                            ..Member::default()
                        },
                        Member {
                            name: "allocator".into(),
                            ty: "Allocator".into(),
                            refs: vec![reference("Allocator", "prelude/allocation.jai", 31, true)],
                            doc: "Where it allocates, see `Allocator`.".into(),
                            line: Some(2),
                        },
                        Member {
                            name: "limit".into(),
                            ty: "int".into(),
                            doc: "How many it holds. Zero means no limit.\n\n```jai\nlimit = 4;\n```".into(),
                            line: Some(4),
                            ..Member::default()
                        },
                    ],
                    ..Item::default()
                }],
                private: vec![Item {
                    name: "Waiter".into(),
                    kind: Kind::Struct,
                    file: "Io/sync.jai".into(),
                    line: 3,
                    declaration: "Waiter :: struct {\n    ticket: int;\n}".into(),
                    ..Item::default()
                }],
                ..Module::default()
            },
            Module {
                id: "prelude".into(),
                implicit: true,
                items: vec![Item {
                    name: "Allocator".into(),
                    kind: Kind::Struct,
                    file: "prelude/allocation.jai".into(),
                    line: 31,
                    declaration: "Allocator :: struct {\n    data: *void;\n}".into(),
                    ..Item::default()
                }],
                ..Module::default()
            },
        ],
        Vec::new(),
        "/docs/".into(),
        "0.32.0".into(),
        String::new(),
        String::new(),
        false,
    )
}

#[test]
fn a_declaration_links_private_and_prelude_types_and_not_itself() {
    let site = declared_site();
    let bundle = module(&site, 0);
    let Content::Module {
        sections, ..
    } = &bundle.page.content
    else {
        panic!()
    };

    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0].groups[0].rows.len(), 1);
    let row = &sections[0].groups[0].rows[0];

    assert!(row.lines_html.is_empty() && row.members.is_empty());
    let declaration = &row.declaration_html;

    assert!(
        declaration.contains("<a href=\"/docs/api/Io/Waiter\" class=\"t\">Waiter</a>"),
        "{declaration}"
    );
    assert!(
        declaration.contains("<a href=\"/docs/api/prelude/Allocator\" class=\"t\">Allocator</a>"),
        "{declaration}"
    );
    assert!(!declaration.contains("api/Io/Channel"), "{declaration}");
    assert!(declaration.contains("<span class=\"k\">struct</span>"));
    // A short description is a comment above its field; only one that does not fit keeps a row.
    let page = bundle
        .items
        .iter()
        .find(|p| p.path == "api/Io/Channel.html")
        .unwrap();
    let Content::Item {
        members,
        declaration_html,
        private,
        ..
    } = &page.content
    else {
        panic!()
    };

    assert!(!private && !declaration_html.is_empty());
    assert!(declaration_html.contains(
        "<span class=\"fc\" style=\"--i:4\">// Where it allocates, see <code>Allocator</code>.</span><span class=\"fl\" style=\"--i:4\" id=\"m-allocator\">"
    ), "{declaration_html}");
    assert!(declaration_html.contains("<span class=\"fl\" style=\"--i:4\" id=\"m-senders\">"));
    assert!(declaration_html.contains("// How many it holds.</span>"));
    assert!(!declaration_html.contains("limit = 4"));
    // The full text of the long one is in the table, anchored on its line instead.
    assert_eq!(members.len(), 1);
    assert_eq!(members[0].name, "limit");
    assert!(members[0].id.is_none());
    assert!(members[0].doc_html.contains("limit = 4;"));
}

#[test]
fn a_page_without_a_fields_table_has_no_fields_entry_in_its_outline() {
    let mut site = declared_site();

    site.modules[0].items[0]
        .members
        .retain(|m| m.name != "limit");
    let bundle = module(&site, 0);
    let page = bundle
        .items
        .iter()
        .find(|p| p.path == "api/Io/Channel.html")
        .unwrap();
    let Content::Item {
        members, ..
    } = &page.content
    else {
        panic!()
    };

    assert!(members.is_empty());
    let Sidebar::Item {
        anchors, ..
    } = &page.sidebar
    else {
        panic!()
    };

    assert!(anchors.iter().all(|a| a.href != "#members"));
}

#[test]
fn a_private_type_has_a_page_but_is_in_no_list() {
    let site = declared_site();
    let bundle = module(&site, 0);

    assert_eq!(bundle.items.len(), 2);
    let page = &bundle.items[1];

    assert_eq!(page.path, "api/Io/Waiter.html");
    let Content::Item {
        private,
        title,
        declaration_html,
        ..
    } = &page.content
    else {
        panic!()
    };

    assert!(*private && title.label == "Waiter" && declaration_html.contains("ticket"));
    // Its sidebar has no neighbours to list, and the shared lists hold only the exported type.
    let Sidebar::Item {
        nav,
        start,
        end,
        heading,
        ..
    } = &page.sidebar
    else {
        panic!()
    };

    assert!(heading.is_empty() && start == end);
    assert!(bundle.nav[*nav].is_empty());
    let listed: Vec<_> = bundle
        .nav
        .iter()
        .flatten()
        .map(|l| l.label.as_str())
        .collect();

    assert_eq!(listed, ["Channel"]);
    let outline = serde_json::to_string(&bundle.page.outline).unwrap();

    assert!(!outline.contains("Waiter"));
    let search = super::super::search::index(&site);

    assert!(!search.contains("Waiter"));
    assert!(
        site.unlinked_types().is_empty(),
        "{:?}",
        site.unlinked_types()
    );
    assert_eq!(site.item_href("Io", "Waiter"), "/docs/api/Io/Waiter");
}

#[test]
fn the_prelude_page_has_nothing_to_import() {
    let site = declared_site();
    let bundle = module(&site, 1);
    let Content::Module {
        import,
        implicit,
        ..
    } = &bundle.page.content
    else {
        panic!()
    };

    assert!(*implicit && import.is_empty());
    let io = module(&site, 0);
    let Content::Module {
        import, ..
    } = &io.page.content
    else {
        panic!()
    };

    assert_eq!(import, "Io");
}

#[test]
fn documentation_sidebar_sections_precede_library_categories() {
    let mut site = fixture();

    site.categories.insert(
        0,
        categories::Category {
            name: "Standard library".into(),
            ..categories::Category::default()
        },
    );
    site.modules[0].category = Some(1);
    site.modules[1].category = Some(0);
    site.extra_nav = ["Guides", "Tools", "Reference"]
        .into_iter()
        .map(|label| NavCategory {
            label: label.into(),
            groups: Vec::new(),
        })
        .collect();
    let nav = super::build::nav(&site, Some(0));
    let labels: Vec<_> = nav.iter().map(|category| category.label.as_str()).collect();

    assert_eq!(
        labels,
        [
            "Guides",
            "Tools",
            "Reference",
            "Standard library",
            "Extensions"
        ]
    );
    assert!(nav[4].groups[0].open);
    assert_eq!(nav[4].groups[0].links[0].href, "/docs/api/Vendor/Nested");
}

fn procedure_site(overloads: &[&str]) -> Site {
    Site::new(
        vec![Module {
            id: "Flow".into(),
            items: vec![Item {
                name: "go".into(),
                kind: Kind::Procedure,
                overloads: overloads
                    .iter()
                    .enumerate()
                    .map(|(n, docs)| Overload {
                        file: "Flow/module.jai".into(),
                        line: n + 1,
                        docs: (*docs).into(),
                        ..Overload::default()
                    })
                    .collect(),
                ..Item::default()
            }],
            ..Module::default()
        }],
        Vec::new(),
        "/docs/".into(),
        "0.31.0".into(),
        String::new(),
        String::new(),
        false,
    )
}

fn item_parts(site: &Site) -> (String, Vec<String>) {
    let bundle = module(site, 0);
    let Content::Item {
        summary_html,
        overloads,
        ..
    } = &bundle.items[0].content
    else {
        panic!()
    };
    let cards = overloads
        .iter()
        .map(|o| {
            o.prose
                .iter()
                .map(|s| match s {
                    DocSegment::Html {
                        prose_html,
                    } => prose_html.clone(),
                    _ => String::new(),
                })
                .collect::<String>()
        })
        .collect();

    (summary_html.clone(), cards)
}

#[test]
fn overloads_with_different_docs_each_keep_their_whole_text() {
    let (summary, cards) = item_parts(&procedure_site(&[
        "Goes one way.\n\nAlso stops.",
        "Goes the other way.\n\nAlso waits.",
    ]));

    assert!(summary.is_empty(), "{summary}");

    for (card, words) in cards
        .iter()
        .zip([["one way", "stops"], ["other way", "waits"]])
    {
        for word in words {
            assert!(card.contains(word), "{word} missing from {card}");
        }
    }
}

#[test]
fn overloads_that_share_a_lead_lift_it_to_the_page() {
    let (summary, cards) = item_parts(&procedure_site(&[
        "Goes.\n\nOne way.",
        "Goes.\n\nThe other way.",
    ]));

    assert!(summary.contains("Goes."), "{summary}");

    for (card, word) in cards.iter().zip(["One way.", "The other way."]) {
        assert!(!card.contains("Goes.") && card.contains(word), "{cards:?}");
    }
}

#[test]
fn a_type_defined_once_per_system_shows_each_definition_under_its_systems() {
    let struct_for = |field: &str, platforms: &[&str], docs: &str| Item {
        name: "Watcher".into(),
        kind: Kind::Struct,
        docs: docs.into(),
        declaration: format!("Watcher :: struct {{\n    {field}: int;\n}}"),
        members: vec![Member {
            name: field.into(),
            ty: "int".into(),
            line: Some(1),
            ..Member::default()
        }],
        platforms: platforms.iter().map(|p| (*p).to_owned()).collect(),
        defined_on: platforms.iter().map(|p| (*p).to_owned()).collect(),
        ..Item::default()
    };
    let mut watcher = struct_for("stream", &["MACOS"], "Watches.");

    watcher.variants = vec![struct_for(
        "handle",
        &["LINUX", "WINDOWS"],
        "Watches elsewhere.",
    )];
    watcher.platforms.clear();
    let site = Site::new(
        vec![Module {
            id: "Files".into(),
            items: vec![watcher],
            ..Module::default()
        }],
        Vec::new(),
        "/".into(),
        String::new(),
        String::new(),
        String::new(),
        false,
    );
    let page = &module(&site, 0).items[0];
    let Content::Item {
        declaration_html,
        variants,
        summary_html,
        ..
    } = &page.content
    else {
        panic!()
    };

    assert!(declaration_html.is_empty());
    assert!(summary_html.contains("Watches."), "{summary_html}");
    let labels: Vec<_> = variants.iter().map(|v| v.label.as_str()).collect();

    assert_eq!(labels, ["macOS", "Linux and Windows"]);
    assert!(variants[0].declaration_html.contains("stream"));
    assert!(variants[1].declaration_html.contains("handle"));
    assert!(variants[0].docs.is_empty() && variants[1].docs.len() == 1);
    // Both define a field per line, so their anchors must not collide.
    assert!(variants[0].declaration_html.contains("id=\"d1-m-stream\""));
    assert!(variants[1].declaration_html.contains("id=\"d2-m-handle\""));
}

#[test]
fn a_module_row_shows_each_definition_of_a_name_under_its_systems() {
    let constant = |value: &str, platforms: &[&str]| Item {
        name: "Handle".into(),
        kind: Kind::Constant,
        value: value.into(),
        platforms: platforms.iter().map(|p| (*p).to_owned()).collect(),
        defined_on: platforms.iter().map(|p| (*p).to_owned()).collect(),
        ..Item::default()
    };
    let mut handle = constant("s32", &["MACOS"]);

    handle.variants = vec![constant("*void", &["LINUX", "WINDOWS"])];
    let site = Site::new(
        vec![Module {
            id: "Files".into(),
            items: vec![handle],
            ..Module::default()
        }],
        Vec::new(),
        "/".into(),
        String::new(),
        String::new(),
        String::new(),
        false,
    );
    let bundle = module(&site, 0);
    let Content::Module {
        sections, ..
    } = &bundle.page.content
    else {
        panic!()
    };
    let rows = &sections[0].groups[0].rows;
    let variants = &rows[0].variants;
    let labels: Vec<_> = variants.iter().map(|v| v.label.as_str()).collect();

    assert_eq!(labels, ["macOS", "Linux and Windows"]);
    assert!(variants[0].lines_html[0].contains("s32"));
    assert!(variants[1].lines_html[0].contains("void"));
    assert!(rows[0].lines_html.is_empty());
}

#[test]
fn a_lone_overload_gives_the_page_its_lead_and_keeps_the_rest() {
    let (summary, cards) = item_parts(&procedure_site(&["Goes one way.\n\nAlso stops."]));

    assert!(summary.contains("Goes one way."), "{summary}");
    assert!(
        !cards[0].contains("Goes one way.") && cards[0].contains("Also stops."),
        "{cards:?}"
    );
}

/// `A` names `Thing` of `B` and `Local` of its own folder, which has no page.
fn importing_site(with_b: bool) -> Site {
    let reference = |path: &str, file: &str| TypeRef {
        path: path.into(),
        file: file.into(),
        line: 3,
        private: false,
    };
    let param = |name: &str, ty: &str, file: &str| Param {
        name: name.into(),
        ty: ty.into(),
        refs: vec![reference(ty, file)],
        ..Param::default()
    };
    let mut modules = vec![Module {
        id: "A".into(),
        file: "A/module.jai".into(),
        items: vec![Item {
            name: "take".into(),
            kind: Kind::Procedure,
            file: "A/module.jai".into(),
            line: 9,
            overloads: vec![Overload {
                params: vec![
                    param("thing", "Thing", "B/module.jai"),
                    param("local", "Local", "A/module.jai"),
                ],
                ..Overload::default()
            }],
            ..Item::default()
        }],
        ..Module::default()
    }];

    if with_b {
        modules.push(Module {
            id: "B".into(),
            file: "B/module.jai".into(),
            items: vec![Item {
                name: "Thing".into(),
                kind: Kind::Struct,
                file: "B/module.jai".into(),
                line: 3,
                ..Item::default()
            }],
            ..Module::default()
        });
    }

    Site::new(
        modules,
        Vec::new(),
        "/docs/".into(),
        String::new(),
        String::new(),
        String::new(),
        false,
    )
}

#[test]
fn a_type_of_an_import_that_is_not_documented_is_not_reported() {
    let unlinked = importing_site(false).unlinked_types();

    // `Local` is in the documented folder and has no page: that stays a gap.
    assert_eq!(unlinked.len(), 1, "{unlinked:?}");
    assert!(unlinked[0].ends_with("`Local`"), "{unlinked:?}");
}

#[test]
fn a_type_of_a_documented_import_links_to_its_page() {
    let site = importing_site(true);
    let unlinked = site.unlinked_types();

    assert_eq!(unlinked.len(), 1, "{unlinked:?}");
    assert!(unlinked[0].ends_with("`Local`"), "{unlinked:?}");
    let thing = &site.modules[0].items[0].overloads[0].params[0];
    let html = site.type_html(&thing.ty, &thing.refs, 0);

    assert!(
        html.contains("<a ") && html.contains("/docs/api/B/Thing"),
        "{html}"
    );
}

#[test]
fn the_playground_is_the_sites_own_page_unless_a_setting_names_another() {
    let mut site = fixture();

    assert_eq!(site.playground_href(), "/docs/playground");
    let links = super::site(&site).header_links;

    assert_eq!(links.last().unwrap().href, "/docs/playground");
    assert_eq!(links.last().unwrap().label, "Playground");
    // The links on examples need a playground that can run them.
    assert!(!site.has_playground());
    site.runtime = true;
    assert!(site.has_playground());
    site.playground = "https://example.com/play".into();
    assert_eq!(site.playground_href(), "https://example.com/play");
    let links = super::site(&site).header_links;

    assert_eq!(links.last().unwrap().href, "https://example.com/play");
}

#[test]
fn an_example_opens_in_the_sites_own_playground() {
    let mut site = fixture();

    site.runtime = true;
    let module = &site.modules[0];
    let shown = super::super::example::view(
        &site,
        (module, module),
        ("a.jai", 1),
        ("jai", "x := 1;\n"),
        false,
    );
    let link = shown.playground_url.expect("a runnable example has a link");

    assert!(link.starts_with("/docs/playground#code="), "{link}");
    assert!(!link.contains("matteopolak.com"), "{link}");
}

#[test]
fn the_playground_page_says_whether_the_site_has_a_compiler() {
    let mut site = fixture();
    let shared = super::site(&site);
    let page = super::super::playground::page(&site, &shared.nav);

    assert_eq!(page.path, "playground.html");
    let json = serde_json::to_value(&page).unwrap();

    assert_eq!(json["content"]["kind"], "playground");
    assert_eq!(json["content"]["ready"], false);
    assert!(
        json["content"]["hint"]
            .as_str()
            .unwrap()
            .contains("jacket doc")
    );
    assert_eq!(json["content"]["runtime_url"], "/docs/runtime.json");
    site.runtime = true;
    let page = super::super::playground::page(&site, &shared.nav);

    assert_eq!(
        serde_json::to_value(&page).unwrap()["content"]["ready"],
        true
    );
}

#[test]
fn an_overload_from_another_modules_file_runs_its_examples_under_that_module() {
    let target = Overload {
        file: "/s/Math/scalar.jai".into(),
        line: 4,
        docs: "The sine.\n\n```jai\nassert(sin(PI64) < 1);\n```".into(),
        ..Overload::default()
    };
    let site = Site::new(
        vec![
            Module {
                id: "Math".into(),
                file: "/s/Math/module.jai".into(),
                items: vec![Item {
                    name: "sin".into(),
                    kind: Kind::Procedure,
                    overloads: vec![target.clone()],
                    ..Item::default()
                }],
                ..Module::default()
            },
            Module {
                id: "Extensions/Linear".into(),
                file: "/s/Extensions/Linear/module.jai".into(),
                items: vec![Item {
                    name: "sin".into(),
                    kind: Kind::Procedure,
                    docs: "The sine, again.\n\n```jai\nassert(sin(0.0) == 0);\n```".into(),
                    overloads: vec![target],
                    ..Item::default()
                }],
                ..Module::default()
            },
        ],
        Vec::new(),
        "/docs/".into(),
        "0.31.0".into(),
        String::new(),
        String::new(),
        false,
    );

    module(&site, 1);
    let programs: Vec<String> = site.runnable().into_iter().map(|p| p.text).collect();
    let importing = |code: &str| {
        programs.iter().find(|p| p.contains(code)).map(|p| {
            (
                p.contains("#import \"Math\";"),
                p.contains("#import \"Extensions/Linear\";"),
            )
        })
    };

    // The alias's own example is Linear's; the overload's is written in Math's file.
    assert_eq!(importing("sin(0.0)"), Some((false, true)), "{programs:#?}");
    assert_eq!(importing("sin(PI64)"), Some((true, false)), "{programs:#?}");
}

#[test]
fn an_alias_shows_the_targets_docs_and_runs_their_examples_where_they_are_written() {
    let site = Site::new(
        vec![
            Module {
                id: "Math".into(),
                file: "/s/Math/module.jai".into(),
                items: vec![Item {
                    name: "Vector2".into(),
                    kind: Kind::Struct,
                    file: "/s/Math/vector.jai".into(),
                    line: 9,
                    docs: "A pair.\n\n```jai\nv := Vector2.{ 3, 4 };\n```".into(),
                    ..Item::default()
                }],
                ..Module::default()
            },
            Module {
                id: "ImGui".into(),
                file: "/s/ImGui/module.jai".into(),
                items: vec![Item {
                    name: "ImVec2".into(),
                    kind: Kind::Type,
                    file: "/s/ImGui/declarations/windows.jai".into(),
                    line: 19,
                    docs: "A pair.\n\n```jai\nv := Vector2.{ 3, 4 };\n```".into(),
                    docs_file: "/s/Math/vector.jai".into(),
                    docs_line: 8,
                    ..Item::default()
                }],
                ..Module::default()
            },
        ],
        Vec::new(),
        "/docs/".into(),
        "0.31.0".into(),
        String::new(),
        String::new(),
        false,
    );

    module(&site, 1);
    let programs = site.runnable();
    let imgui: Vec<_> = programs
        .iter()
        .filter(|p| p.text.contains("Vector2.{ 3, 4 }"))
        .collect();

    assert!(!imgui.is_empty(), "{programs:#?}");

    for p in &imgui {
        assert!(p.text.contains("#import \"Math\";"), "{}", p.text);
        assert!(!p.text.contains("#import \"ImGui\";"), "{}", p.text);
        assert!(p.label.ends_with("vector.jai:8"), "{}", p.label);
    }

    let checked = super::super::example::checked_programs(&site.modules);

    assert!(
        checked
            .iter()
            .filter(|p| p.contains("Vector2.{ 3, 4 }"))
            .all(|p| p.contains("#import \"Math\";")),
        "{checked:#?}"
    );
}
