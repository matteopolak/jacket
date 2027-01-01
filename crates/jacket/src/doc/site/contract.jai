// Versioned rendering input. Keep in sync with ../view.rs.
#import "Extensions/Variant";

Site_View :: struct {
    format: u32;
    name: string;
    site_name: string;
    base: string;
    version: string;
    logo: *Image;
    icon: *Image;
    header_links: [] Link;
    repo: string;
    categories: [] Category;
    groups: [] string;
    nav: [] Nav_Category;
    index: Page_View;
    not_found: *Page_View; @Json(default)
    css_url: string; @Json(default)
    script_url: string; @Json(default)
    categories_url: string; @Json(default)
    early_js: string; @Json(default)
    playground_css_url: string; @Json(default)
    playground_script_url: string; @Json(default)
    icons_url: string; @Json(default)
    footer_version: string;
    module_files: [] string;
    guide_files: [] string;
    written_files: [] string;
    assets: [] string;
    resolve_links: bool;
}

Image :: struct {
    url: string;
    mime: string;
}

Category :: struct {
    name: string;
    class: string;
    badge: string;
    tip: string;
    color: string;
    color_dark: string;
    styled: bool;
    dark_override: bool;
}

Link :: struct {
    href: string;
    label: string;
}

Module_View :: struct {
    id: string;
    page: Page_View;
    items: [] Page_View;
    nav: [][] Nav_Link;
}

Page_Head :: struct {
    url: string;
    canonical: string;
    og_type: string;
    image: string;
    twitter_card: string;
    noindex: bool;
    json_ld: string;
}

Page_View :: struct {
    title: string;
    head: Page_Head;
    not_found: bool; @Json(default)
    description: string;
    path: string;
    side_label: string;
    sidebar: Sidebar; @Json(tag="kind", tags("modules", "item"))
    outline: [] Outline; @Json(tag="kind", tags("heading", "items"))
    content: Content; @Json(tag="kind", tags("index", "module", "item", "guide", "playground"))
}

Sidebar_Modules :: struct {
    categories: [] Nav_Category;
}

Sidebar_Item :: struct {
    back: Link;
    heading: string;
    nav: int;
    start: int;
    end: int;
    current: int;
    anchors: [] Link;
}

Sidebar :: Variant(Sidebar_Modules, Sidebar_Item);

Nav_Category :: struct {
    label: string;
    groups: [] Nav_Group;
}

Nav_Group :: struct {
    label: string;
    key: string;
    open: bool;
    links: [] Nav_Link;
}

Nav_Link :: struct {
    href: string;
    label: string;
    title: *string;
    depth: int;
    current: bool;
    experimental: bool;
    generated: bool; @Json(default)
}

Platform :: struct {
    name: string;
    state: string;
    tip: string;
}

Content_Index :: struct {}

Content_Module :: struct {
    crumbs: [] Crumb;
    title: Title;
    platforms: [] Platform;
    since: string;
    import: string;
    implicit: bool;
    docs: [] Doc_Segment; @Json(tag="kind", tags("html", "example", "code", "group", "compare"))
    parameters: [] Definition;
    sections: [] Section;
}

Content_Item :: struct {
    crumbs: [] Crumb;
    platforms: [] Platform;
    title: Title;
    summary_html: string;
    docs: [] Doc_Segment; @Json(tag="kind", tags("html", "example", "code", "group", "compare"))
    overloads: [] Overload_View;
    private: bool;
    declaration_html: string;
    value_html: string;
    members_label: string;
    members: [] Definition;
    variants: [] Variant_View;
    see_also: [] Link;
}

Variant_View :: struct {
    id: string;
    label: string;
    declaration_html: string;
    value_html: string;
    docs: [] Doc_Segment; @Json(tag="kind", tags("html", "example", "code", "group", "compare"))
    members_label: string;
    members: [] Definition;
}

Content_Guide :: struct {
    crumbs: [] Crumb;
    segments: [] Doc_Segment; @Json(tag="kind", tags("html", "example", "code", "group", "compare"))
    prev: *Link;
    next: *Link;
}

Content_Playground :: struct {
    ready: bool;
    hint: string;
    runtime_url: string;
}

Content :: Variant(Content_Index, Content_Module, Content_Item, Content_Guide, Content_Playground);

Badge :: struct {
    class: string;
    label: string;
    tip: string;
}

Crumb :: struct {
    label: string;
    href: *string;
    mono: bool;
}

Title :: struct {
    label: string;
    kind: string;
    procedure: bool;
    foreign: bool;
    generated: bool; @Json(default)
    category: *Badge;
    experimental: bool;
    overloads: *int;
    since: string;
    source_url: *string;
    mono: bool;
}

Definition :: struct {
    id: *string;
    name: string;
    type_html: string;
    default_html: string;
    default_separator: string;
    doc_html: string;
}

Section :: struct {
    id: string;
    label: string;
    groups: [] Row_Group;
}

Row_Group :: struct {
    heading: *Link;
    rows: [] Row;
}

Row :: struct {
    id: string;
    href: string;
    kind_badge: string;
    foreign: bool;
    generated: bool; @Json(default)
    experimental: bool;
    overloads: *int;
    platforms: [] string;
    since: string;
    source_url: *string;
    lines_html: [] string;
    summary_html: string;
    declaration_html: string;
    members: [] Definition;
    example: *Example;
    variants: [] Row_Variant;
}

Row_Variant :: struct {
    label: string;
    lines_html: [] string;
    declaration_html: string;
    members: [] Definition;
}

Overload_View :: struct {
    id: string;
    label: *string;
    card: bool;
    signature_html: string;
    prose: [] Doc_Segment; @Json(tag="kind", tags("html", "example", "code", "group", "compare"))
    notes: [] Definition;
    examples: [] Doc_Segment; @Json(tag="kind", tags("html", "example", "code", "group", "compare"))
}

DocSegment_Html :: struct {
    prose_html: string;
}

DocSegment_Example :: struct {
    example: Example;
}

DocSegment_Code :: struct {
    code_html: string;
    console: bool;
    file: *string;
}

Group_Part :: struct {
    label: string;
    code_html: string;
}

DocSegment_Group :: struct {
    parts: [] Group_Part;
}

DocSegment_Compare :: struct {
    before_html: string;
    after_html: string;
    settings: string;
}

Doc_Segment :: Variant(DocSegment_Html, DocSegment_Example, DocSegment_Code, DocSegment_Group, DocSegment_Compare);

Example :: struct {
    plain: bool;
    compact: bool;
    code_html: string;
    id: *string;
    note: *string;
    playground_url: *string;
    output_label: string; @Json(default)
    output_html: string; @Json(default)
    output_failed: bool; @Json(default)
    gutter: string; @Json(default)
    lone: bool; @Json(default)
    marks: string; @Json(default)
    first: int; @Json(default)
    above: int; @Json(default)
    below: int; @Json(default)
}

Outline_Heading :: struct {
    id: string;
    label: string;
    sub: bool;
}

Outline_Items :: struct {
    items: [] Outline_Item;
}

Outline :: Variant(Outline_Heading, Outline_Items);

Outline_Item :: struct {
    id: string;
    label: string;
}
