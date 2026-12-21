"""The language spec as pages for the docs site and the wiki (docs/maintainers/tools/spec-pages.md).

Citations become numbered references, the topics are grouped, and the keyword, directive, operator and symbol
indexes and the links between topics are built from the pages and `tools/spec/index.toml`.

    from toolkit.specdoc.spec import Spec
    spec = Spec.load(root)           # docs/language, tools/spec/index.toml and docs/sources
    spec.render("site")              # {file name: Markdown} for the docs site
    spec.problems()                  # what the index and the pages disagree on
"""
