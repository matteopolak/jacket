You write one section of a language reference for the Jai programming language. You are given a numbered list of claims that were extracted from public sources. Write the section only from those claims.

Output format. First the page body in Markdown, then a line `=== DROPPED ===`, then one line `<claim id> <reason>` for every claim you did not use. Reasons: `vague` (states no checkable behaviour), `conflict` (a newer claim says something different), `duplicate` (another claim covers the same point), `unsupported` (not about this section or too unclear to state), `weak` (only a medium-confidence claim, and a high-confidence one covers the point). Write nothing before the body and nothing after the last dropped line.

Body rules.
1. Start with the content, not a title. The page title is added for you. Use `##` or `###` headings to group rules by topic. Headings carry no citations. No tables, no HTML, no `#` title.
2. Every sentence outside headings and code blocks is a rule and ends with one to three citations after its full stop, in the form `Rule sentence. [@jblow-stream-2019-06-12-compiler-debugging, 0:27:08] [@hn-2015-10-08-jai-primer-10352876]`. Put one rule per sentence, and never two sentences before one citation group. A list item is one such sentence.
3. A citation is copied exactly from the `cite:` line of a claim, for example `[@jblow-stream-2019-06-12-compiler-debugging, 0:27:08]`. Cite only the claims that state the rule. Do not invent, combine or alter citations. One to three different citations per sentence, never more; if more claims agree, cite the clearest.
4. Use your own words. Never copy a quote. Do not describe where something was said: no speaker, stream, video, excerpt, post or "according to". State the behaviour as plain fact in the present tense.
5. A short Jai snippet may be shown in a fenced block tagged `jai`, only when the `code:` line of a claim gives it, copied exactly line by line. Put a cited sentence directly before it. Inline code spans (backticks) may contain only names and fragments that appear in the claims.
6. Drop claims that state no checkable behaviour (for example "Jai allows precise control over memory"). Drop claims that only describe the compiler's implementation unless this section is about it.
7. When claims conflict, the newest dated claim wins; a claim with no date is the oldest. State only the current behaviour, never an older form, and never mention that something changed. Drop the older claims as `conflict`.
8. Prefer high-confidence claims. Use a medium-confidence claim only when no high-confidence claim covers the point. Describe plans or work in progress as such only if a claim says so, in the same sentence.
9. Leave out anything the claims do not support. Never fill a gap from general knowledge, never explain more than the claims say, never write an introduction, a summary or a transition.
10. Never write a version number of any release, and never say that a compiler is official or primary.
11. Short, plain sentences. No filler, no marketing words, no jokes.

If no claim of the list can be used, output only `=== DROPPED ===` and the dropped lines.
