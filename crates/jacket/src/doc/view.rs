//! Fully resolved input to the documentation templates. No compiler models reach the renderer.
use serde::Serialize;
mod build;
pub(super) mod guide;
pub(super) use build::{module, site};

#[derive(Serialize)]
pub(super) struct SiteView {
    pub format: u32,
    pub name: String,
    pub site_name: String,
    pub base: String,
    pub version: String,
    pub logo: Option<Image>,
    pub icon: Option<Image>,
    pub header_links: Vec<Link>,
    pub repo: String,
    pub categories: Vec<Category>,
    pub groups: Vec<String>,
    pub nav: Vec<NavCategory>,
    pub index: PageView,
    pub not_found: Option<PageView>,
    pub module_files: Vec<String>,
    pub guide_files: Vec<String>,
    pub written_files: Vec<String>,
    pub assets: Vec<String>,
    pub resolve_links: bool,
    pub footer_version: String,
}

#[derive(Serialize)]
pub(super) struct Image {
    pub url: String,
    pub mime: String,
}

#[derive(Serialize)]
pub(super) struct Category {
    pub name: String,
    pub class: String,
    pub badge: String,
    pub tip: String,
    pub color: String,
    pub color_dark: String,
    pub styled: bool,
    pub dark_override: bool,
}

#[derive(Serialize, Clone)]
pub(super) struct Link {
    pub href: String,
    pub label: String,
}

#[derive(Serialize)]
pub(super) struct ModuleView {
    pub id: String,
    pub page: PageView,
    pub items: Vec<PageView>,
    pub nav: Vec<Vec<NavLink>>,
}

/// What `<head>` says about a page beyond its title and description. Empty strings are left out.
#[derive(Serialize, Default)]
pub(super) struct PageHead {
    pub url: String,
    pub canonical: String,
    pub og_type: String,
    pub image: String,
    pub twitter_card: String,
    pub noindex: bool,
    pub json_ld: String,
}

#[derive(Serialize)]
pub(super) struct PageView {
    pub head: PageHead,
    pub not_found: bool,
    pub title: String,
    pub description: String,
    pub path: String,
    pub side_label: String,
    pub sidebar: Sidebar,
    pub outline: Vec<Outline>,
    pub content: Content,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum Sidebar {
    Modules {
        categories: Vec<NavCategory>,
    },
    Item {
        back: Link,
        heading: String,
        nav: usize,
        start: usize,
        end: usize,
        current: usize,
        anchors: Vec<Link>,
    },
}

#[derive(Serialize, Clone)]
pub(super) struct NavCategory {
    pub label: String,
    pub groups: Vec<NavGroup>,
}

#[derive(Serialize, Clone)]
pub(super) struct NavGroup {
    pub label: String,
    pub key: String,
    pub open: bool,
    pub links: Vec<NavLink>,
}

#[derive(Serialize, Clone)]
pub(super) struct NavLink {
    pub href: String,
    pub label: String,
    pub title: Option<String>,
    pub depth: usize,
    pub current: bool,
    pub experimental: bool,
    /// Declared by the text a top-level `#insert` generated.
    pub generated: bool,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum Content {
    /// The front page when `[doc] home` names no file, and the 404 page.
    Index {},
    Module {
        crumbs: Vec<Crumb>,
        title: Title,
        platforms: Vec<Platform>,
        since: String,
        /// What `#import` takes; empty for the prelude, which every program gets.
        import: String,
        implicit: bool,
        docs: Vec<DocSegment>,
        parameters: Vec<Definition>,
        sections: Vec<Section>,
    },
    Item {
        crumbs: Vec<Crumb>,
        platforms: Vec<Platform>,
        title: Title,
        summary_html: String,
        docs: Vec<DocSegment>,
        overloads: Vec<OverloadView>,
        /// A type no code outside its module can name.
        private: bool,
        /// A struct, union or enum as written, with its type names linked; empty for others.
        declaration_html: String,
        value_html: String,
        members_label: String,
        members: Vec<Definition>,
        /// The definitions of a name that is written once per system, each under its systems;
        /// then the declaration, value and members above are empty.
        variants: Vec<VariantView>,
        see_also: Vec<Link>,
    },
    Guide {
        /// Where the page is in its section, outermost first; empty at the top of one.
        crumbs: Vec<Crumb>,
        segments: Vec<DocSegment>,
        /// The book pages before and after this one; both are empty off the book.
        prev: Option<Link>,
        next: Option<Link>,
    },
    /// The playground page. `ready` is whether the site carries the browser compiler; when it
    /// does not, `hint` says how to build it.
    Playground {
        ready: bool,
        hint: String,
        /// The address of `runtime.json`, which names the files the page loads.
        runtime_url: String,
    },
}

/// One system on a module page: `state` is `full`, `partial` or `none`, and `tip` says it in words.
#[derive(Serialize)]
pub(super) struct Platform {
    pub name: String,
    pub state: String,
    pub tip: String,
}

#[derive(Serialize)]
pub(super) struct Badge {
    pub class: String,
    pub label: String,
    pub tip: String,
}

#[derive(Serialize)]
pub(super) struct Crumb {
    pub label: String,
    pub href: Option<String>,
    pub mono: bool,
}

#[derive(Serialize)]
pub(super) struct Title {
    pub label: String,
    pub kind: String,
    pub procedure: bool,
    pub foreign: bool,
    pub generated: bool,
    pub category: Option<Badge>,
    pub experimental: bool,
    pub overloads: Option<usize>,
    pub since: String,
    pub source_url: Option<String>,
    pub mono: bool,
}

/// One of the definitions of an item that differs by system.
#[derive(Serialize)]
pub(super) struct VariantView {
    pub id: String,
    /// The systems it is for, in words.
    pub label: String,
    pub declaration_html: String,
    pub value_html: String,
    pub docs: Vec<DocSegment>,
    pub members_label: String,
    pub members: Vec<Definition>,
}

#[derive(Serialize)]
pub(super) struct Definition {
    pub id: Option<String>,
    pub name: String,
    pub type_html: String,
    pub default_html: String,
    pub default_separator: String,
    pub doc_html: String,
}

#[derive(Serialize)]
pub(super) struct Section {
    pub id: String,
    pub label: String,
    pub groups: Vec<RowGroup>,
}

#[derive(Serialize)]
pub(super) struct RowGroup {
    pub heading: Option<Link>,
    pub rows: Vec<Row>,
}

#[derive(Serialize)]
pub(super) struct Row {
    pub id: String,
    pub href: String,
    pub kind_badge: String,
    pub foreign: bool,
    pub generated: bool,
    pub experimental: bool,
    pub overloads: Option<usize>,
    /// Systems the module runs on that this item does not.
    pub platforms: Vec<String>,
    pub since: String,
    pub source_url: Option<String>,
    pub lines_html: Vec<String>,
    pub summary_html: String,
    pub declaration_html: String,
    pub members: Vec<Definition>,
    pub example: Option<Example>,
    /// The definitions of a name that is written once per system, each under its systems; then
    /// the lines, declaration and members above are empty.
    pub variants: Vec<RowVariant>,
}

/// One definition of a name that differs by system, as a module page row shows it.
#[derive(Serialize)]
pub(super) struct RowVariant {
    pub label: String,
    pub lines_html: Vec<String>,
    pub declaration_html: String,
    pub members: Vec<Definition>,
}

#[derive(Serialize)]
/// Overloads retain the legacy layout: prose, definitions, then examples. Each segment list
/// preserves display order; module/item prose and examples share a single mixed list.
pub(super) struct OverloadView {
    pub id: String,
    pub label: Option<String>,
    pub card: bool,
    pub signature_html: String,
    pub prose: Vec<DocSegment>,
    /// What the docs say about a parameter or result, as names and descriptions; the signature
    /// shows the rest.
    pub notes: Vec<Definition>,
    pub examples: Vec<DocSegment>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum DocSegment {
    Html {
        prose_html: String,
    },
    Example {
        example: Example,
    },
    Code {
        code_html: String,
        /// Commands and what they printed (a `console` block): shown as a terminal.
        console: bool,
        /// The file a block of `program=` shows lines of, as the caption names it.
        file: Option<String>,
    },
    /// Code with what came of it: an example, the diagnostic it draws, the fixed code.
    Group {
        parts: Vec<GroupPart>,
    },
    /// Code before and after formatting, side by side; `settings` the after side used.
    Compare {
        before_html: String,
        after_html: String,
        settings: String,
    },
}

/// One block of a group, under its caption.
#[derive(Serialize)]
pub(super) struct GroupPart {
    pub label: String,
    pub code_html: String,
}

#[derive(Serialize)]
pub(super) struct Example {
    pub plain: bool,
    pub compact: bool,
    pub code_html: String,
    pub id: Option<String>,
    pub note: Option<String>,
    pub playground_url: Option<String>,
    /// The output pane's status when the site build ran the example (`Ran`, `Failed`), shown as
    /// the icon's tooltip; empty when it did not run, and the pane waits for the reader's Run.
    pub output_label: String,
    /// What the example printed when the site was built, as HTML.
    pub output_html: String,
    /// The build's run failed, as the example meant it to.
    pub output_failed: bool,
    /// The line numbers of an editor block, one per line; empty for a block with no editor.
    pub gutter: String,
    /// The editor's code is one line, so its gutter starts hidden and shows with a second line.
    pub lone: bool,
    /// What the language server says about the block, as JSON (`Mark` in `example_check.rs`);
    /// empty when it says nothing.
    pub marks: String,
    /// For a block that shows part of a program (`program=`), the program's line it starts on,
    /// from 1; 0 for a block that is its whole program.
    pub first: usize,
    /// How many of the program's lines are above and below the part shown.
    pub above: usize,
    pub below: usize,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum Outline {
    Heading {
        id: String,
        label: String,
        sub: bool,
    },
    Items {
        items: Vec<OutlineItem>,
    },
}

#[derive(Serialize)]
pub(super) struct OutlineItem {
    pub id: String,
    pub label: String,
}


#[cfg(test)]
mod tests;
