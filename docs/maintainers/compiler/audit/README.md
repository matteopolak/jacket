# Compiler surface audit

`surface.tsv` lists the language surface jaic implements, one row per item, with the public evidence for it. It is derived from the parser and checker sources, not from the docs.

## Columns

- `feature`: the item as written in a program (`#run`, `for < xs`, `Compiler.add_build_file`). A diagnostic code is shown in brackets.
- `kind`: `keyword`, `literal`, `implicit-name`, `builtin-type`, `builtin-procedure`, `builtin-constant`, `directive`, `directive-flag`, `statement-flag`, `expression-flag`, `cast-flag`, `using-filter`, `note`, `note-form`, `operator`, `operator-rule`, `punctuation`, `statement-form`, `expression-form`, `declaration-form`, `type-form`, `literal-form`, `lexical-form`, `intrinsic`, `compiler-api`, `build-option`, `build-option-value`, `implicit-lookup`, `directive-body`, `rejection` (a construct jaic refuses), `diagnostic-rule` and `diagnostic`.
- `impl`: the first place the parser or checker acts on it, as `file:line`.
- `evidence`: the sources that show the item in public use, joined with `+`: `corpus`, `claims`, `ocr`, `citation`. `none` means no source was found. A `rejection` row says whether public code uses the spelling jaic rejects. `n/a` marks a diagnostic that is not a language rule, and `see-feature` one whose rule is a feature row.
- `corpus_files`, `corpus_example`: the number of corpus files that use the item, and one `repository/path:line`.
- `claims`, `claim_example`: the number of claims that mention it, and the best one as `claim:<id> <folder>/<source>@<time>`.
- `ocr`, `ocr_example`: names read on screen in streams.
- `citations`, `citation_example`: stdlib citation manifests that cite the name (used for `Compiler` names).
- `note`: what is special about the row.

## Sources

- The corpus is every `.jai` file in the corpus repositories, with comments and strings blanked. Repositories by people who opened issues on the project, repositories that vendor copies of modules, and the `excluded` folder are left out.
- The claims are the claim files of public videos and posts. A claim counts when its code, subject or text names the item.
- A corpus or claim hit shows the item is used or discussed in public. It does not show the behaviour jaic gives it matches.

## Regenerating

```sh
JACKET_SOURCES=<sources folder> python3 -I tools/audit/corpus_index.py corpus.json
JACKET_SOURCES=<sources folder> python3 -I tools/audit/compiler_surface.py corpus.json docs/maintainers/compiler/audit/surface.tsv
```

`corpus_index.py` only reads files; it never compiles them.

An item with `none` is documented as jaic's own design; the audit removes nothing from the compiler.
