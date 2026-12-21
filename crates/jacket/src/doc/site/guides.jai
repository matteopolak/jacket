Main :: (out: *Out, page: *Page(Content_Guide)) {
    html(out, "{Crumbs(page.content.crumbs)}<div class=\"prose guide\">\n{Segments(page.content.segments)}</div>\n{PageNav(page.content.prev, page.content.next)}");
}

Side :: (out: *Out, page: *Page(Content_Guide)) {
    side := get_pointer(*page.view.sidebar, Sidebar_Modules);
    RenderSidebar(out, side);
}

Toc :: (out: *Out, page: *Page(Content_Guide)) {
    PageToc(out, page.view);
}

PageNav :: (out: *Out, prev: *Link, next: *Link) {
    html(out, #string HTML
{if prev || next}<nav class="pager" aria-label="Previous and next page">{if prev}<a class="pager-prev" rel="prev" href="{esc(prev.href)}">&larr; {esc(prev.label)}</a>{end}{if next}<a class="pager-next" rel="next" href="{esc(next.href)}">{esc(next.label)} &rarr;</a>{end}</nav>
{end}
HTML
    );
}
