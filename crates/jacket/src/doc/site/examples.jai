// The tools float in the block's top-right corner. Their icons come from site.css by `data-act`;
// the labels are what a screen reader and a hover tooltip show.
ExampleButtons :: (out: *Out, e: *Example) {
    html(out, #run trim(#string HTML
<div class="ex-tools">{if e.id}<button type="button" class="btn ico js-only" data-act="reset" hidden aria-label="Reset" title="Reset: put the original example back"></button>{end}<button type="button" class="btn ico js-only" data-act="copy" aria-label="Copy" title="Copy"></button>{if e.playground_url}<a class="btn ico" data-act="open" href="{esc(e.playground_url.*)}" aria-label="Open in the playground" title="Open in the playground"></a>{end}{if e.id}<button type="button" class="btn run js-only" data-act="run" data-program="{cast(Html) e.id.*}" title="Run"><i class="ic" aria-hidden="true"></i>Run</button>{else if e.note}<button type="button" class="btn run js-only" disabled title="{esc(e.note.*)}"><i class="ic" aria-hidden="true"></i>Run</button>{end}<span class="sr ex-live" role="status"></span></div>
HTML
    ));
}

// Runnable examples reserve their editor before enhancement: <div class="ed"><pre>...</pre></div>.
ExampleCode :: (out: *Out, e: *Example) {
    editable := e.id != null && !e.plain;
    ed_class := ifx e.gutter.count then "ed num" else "ed";
    code_class := ifx e.gutter.count then "code col" else "code";
    html(out, "{if editable}<div class=\"{ed_class}\">{if e.gutter.count}<div class=\"gut\" aria-hidden=\"true\"{if e.lone} hidden{end}>{esc(e.gutter)}</div>{end}<pre class=\"{code_class}\"><code>{cast(Html) e.code_html}</code></pre></div>{else}<pre class=\"code\"><code>{cast(Html) e.code_html}</code></pre>{end}");
}

// The pane under an example: what the site build's run printed, or empty and hidden until the
// reader runs it. A run in the page replaces it with the same markup (`paneHtml` in
// assets/output.mjs); tools/browser/test_example_output.ts holds both to the same strings.
ExampleOutput :: (out: *Out, e: *Example) {
    class := ifx e.output_failed then "ex-out bad" else "ex-out";
    html(out, #run trim(#string HTML
{if e.output_label.count}<div class="{class}" role="status"><span class="ex-st" role="img" aria-label="{esc(e.output_label)}" title="{esc(e.output_label)}"></span>{if e.output_html.count}<pre>{cast(Html) e.output_html}</pre>{else}<span class="ex-none">No output</span>{end}</div>{else}<div class="ex-out" role="status" hidden></div>{end}
HTML
    ));
}

ExampleBlock :: (out: *Out, e: *Example) {
    html(out, #run trim(#string HTML
{if e.plain}<figure class="ex plain">{ExampleCode(e)}</figure>{else if e.compact}<figure class="ex compact">{ExampleButtons(e)}<div class="ex-row">{ExampleCode(e)}</div>{ExampleOutput(e)}</figure>{else}<figure class="ex"{if e.first} data-first="{e.first}"{end}{if e.marks.count} data-marks="{esc(e.marks)}"{end}>{ExampleButtons(e)}{if e.above}<button type="button" class="ex-more js-only" data-act="more-up" aria-label="Show more of the program above">{e.above} more above</button>{end}{ExampleCode(e)}{if e.below}<button type="button" class="ex-more js-only" data-act="more-down" aria-label="Show more of the program below">{e.below} more below</button>{end}{ExampleOutput(e)}</figure>{end}
HTML
    ));
}
