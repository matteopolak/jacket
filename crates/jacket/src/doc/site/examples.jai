ExampleButtons :: (out: *Out, e: *Example) {
    html(out, #run trim(#string HTML
{if e.id}<button type="button" class="btn sm js-only" data-act="reset" hidden title="Put the original example back">Reset</button>{end}<button type="button" class="btn sm js-only" data-act="copy" aria-label="Copy this example" title="Copy">Copy</button>{if e.playground_url}<a class="btn sm" href="{esc(e.playground_url.*)}" aria-label="Open this example in the playground" title="Open in the playground">↗</a>{end}{if e.id}<button type="button" class="btn sm js-only" data-act="run" data-program="{cast(Html) e.id.*}">Run ▸</button>{else if e.note}<button type="button" class="btn sm js-only" disabled title="{esc(e.note.*)}">Run ▸</button>{end}
HTML
    ));
}

// Runnable examples reserve their editor before enhancement: <div class="ed"><pre>...</pre></div>.
ExampleCode :: (out: *Out, e: *Example) {
    editable := e.id != null && !e.plain;
    html(out, "{if editable}<div class=\"ed\"><pre class=\"code\"><code>{cast(Html) e.code_html}</code></pre></div>{else}<pre class=\"code\"><code>{cast(Html) e.code_html}</code></pre>{end}");
}

// The pane under an example: what the site build's run printed, or empty and hidden until the
// reader runs it. A run in the page replaces it (`report` in site.js).
ExampleOutput :: (out: *Out, e: *Example) {
    class := ifx e.output_failed then "ex-out bad" else "ex-out";
    html(out, #run trim(#string HTML
{if e.output_label.count}<div class="{class}" role="status"><div>{esc(e.output_label)}</div>{if e.output_html.count}<pre>{cast(Html) e.output_html}</pre>{end}</div>{else}<div class="ex-out" role="status" hidden></div>{end}
HTML
    ));
}

ExampleBlock :: (out: *Out, e: *Example) {
    html(out, #run trim(#string HTML
{if e.plain}<figure class="ex plain">{ExampleCode(e)}</figure>{else if e.compact}<figure class="ex compact"><div class="ex-row">{ExampleCode(e)}{ExampleButtons(e)}</div>{ExampleOutput(e)}</figure>{else}<figure class="ex"><div class="ex-bar"><span class="ex-title">Example</span><span class="spacer"></span>{ExampleButtons(e)}</div>{ExampleCode(e)}{ExampleOutput(e)}</figure>{end}
HTML
    ));
}
