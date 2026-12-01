Main :: (out: *Out, page: *Page(Content_Guide)) {
    html(out, "<div class=\"prose guide\">\n{Segments(page.content.segments)}</div>\n{PageNav(page.content.prev, page.content.next)}");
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
{if prev || next}<nav class="pager" aria-label="Previous and next page">{if prev}<a class="pager-prev" rel="prev" href="{esc(prev.href)}"><span class="pager-dir">&larr; Previous</span><span class="pager-title">{esc(prev.label)}</span></a>{end}{if next}<a class="pager-next" rel="next" href="{esc(next.href)}"><span class="pager-dir">Next &rarr;</span><span class="pager-title">{esc(next.label)}</span></a>{end}</nav>
{end}
HTML
    );
}
