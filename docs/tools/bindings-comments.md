# Comments in the bound C headers

`Bindings_Generator` turns the comment above a C declaration, or after a member, into a [doc comment](doc-comments.md) on the Jai one. Headers write comments in many styles, and this page lists the ones the bound headers use, how common each is and what the generator writes for it. All of it is one transform, `ge_comment_text` in `stdlib/internal/developer-tools/generator-comment-markdown.jai`, with no per-library switch.

## Counting

The counts come from `tools/bindings/generator/comment_survey.py`, which reads the headers `tools/bindings/sources.py fetch` puts in `.work/bindings`, plus the x64 Debian sysroot for POSIX and Linux:

```sh
python3 tools/bindings/sources.py fetch
python3 tools/bindings/generator/comment_survey.py SDL2 Vulkan
```

It counts every comment in every header, not only those above a bound declaration, so licence blocks and file banners weigh more here than in the output. A count is of comments with a feature, so one with three `\param` lines counts once.

| Library | Headers | Comments | Main style |
| --- | --- | --- | --- |
| SDL3 | 86 | 6343 | Doxygen `/** */` with SDL's wiki Markdown |
| SDL2 | 91 | 4566 | Doxygen `/** */`, plain `/* */` for the rest |
| WebGPU | 1 | 1465 | Doxygen with `\ref` and `@copydoc`, Markdown lists |
| Vulkan | 1 | 521 | one `//` line per item |
| X11 and xorgproto | 150 | 10292 | plain `/* */`, license blocks |
| Curl | 12 | 1204 | plain `/* */`, man-page words |
| ImGui | 1 | 1368 | `//` after the declaration |
| GL, EGL | 8 | 1347 | plain `/* */` |
| POSIX, Linux | 911 | 31082 | glibc prose, kernel-doc, license blocks |
| MinGW | 1524 | 85185 | `/** */` license banner on each file |
| Raylib | 1 | 1258 | `//` after the declaration |
| FreeType | 46 | 1616 | docmaker (`@description:`) |
| stb, lz4, meshoptimizer, MojoShader, rpmalloc, libevdev | 13 | 1740 | each its own |

## Styles

### Markers

| Marker | Where | Count |
| --- | --- | --- |
| `/** ... */` | MinGW 54428 (its license banner), SDL3 2389, SDL2 1298, glibc and Linux 1155, WebGPU 964, FreeType 784, X11 295, libevdev 123, meshoptimizer 81 | about 61,500 |
| `/* ... */` | glibc and Linux 29925, MinGW 30435, X11 9774, SDL2 2575, SDL3 2374, Curl 1189, GL 1141, FreeType 832, WebGPU 462, EGL 203, lz4 142, MojoShader 343 | about 79,500 |
| `/*! ... */` | lz4 (68), one in glibc | 69 |
| `//` lines | ImGui 1367, Raylib 1257, stb 755, Vulkan 519, MinGW 316 | about 4,200 |
| `///`, `//!` | rpmalloc (`//!` 78), stb (11), MinGW (5) | 94 |
| `///<`, `//!<`, `/**<`, `/*!<` after a member | SDL3 1578, SDL2 691, X11 216, libevdev 22, lz4 7 | about 2,500 |

2544 SDL3 comments have a leading `*` column, as do 3655 from POSIX and Linux and 8469 from MinGW. The generator removes it, the marker and the closing `*/` before reading the text.

### Doxygen

A tag may be written with `\` or `@`, and counts are of comments that have it.

| Tag | SDL3 | SDL2 | libevdev | FreeType | Others |
| --- | --- | --- | --- | --- | --- |
| `param` | 1334 | 690 | 88 | | WebGPU 26 |
| `returns`, `return` | 1231 | 656 | 71 | 189 | lz4 33, WebGPU 32 |
| `sa`, `see` | 1185 | 596 | 22 | | |
| `since` | 2209 | 750 | 2 | 123 | |
| `threadsafety` | 1206 | 2 | | | |
| `note` | 3 | 3 | 53 | 224 | WebGPU 3 |
| `brief` | | 66 | | | WebGPU 38 |
| `deprecated` | | 1 | 3 | | |
| `code` / `endcode` | | | 9 | | glibc 5 |
| `ref` | | | 8 | | WebGPU 699 |
| `defgroup`, `ingroup`, `addtogroup` | 68 | 121 | 103 | | WebGPU 78, glibc 19 |
| `[in]`, `[out]` after `param` | | | 4 | | MinGW 6 |
| `\c`, `\p`, `\a`, `\e`, `\b` | | | 6 | | X11 1 |
| `retval` | | | 4 | | glibc 1 |
| `warning` | none in any bound header | | | | |

HTML is rare: `<b>`, `<tt>` and `<code>` turn up in libevdev (4) and glibc (1), and `<pre>` and `<table>` twice in SDL3. `\li`, `\par`, `\todo`, `\bug` and `\verbatim` don't turn up at all.

```c
/**
 * \param title the title of the window, in UTF-8 encoding.
 * \returns the window that was created or NULL on failure; call
 *          SDL_GetError() for more information.
 *
 * \threadsafety This function should only be called on the main thread.
 *
 * \since This function is available since SDL 3.2.0.
 *
 * \sa SDL_CreateWindowAndRenderer
 * \sa SDL_DestroyWindow
 */
```

### Wiki-style Markdown (SDL3, SDL2)

SDL writes its comments for a wiki that reads Markdown, so they have backticks (619 comments), `- ` lists (273), headings such as `# CategoryVideo` (59), fenced code (72), `**bold**` (51), `[text](url)` links (27) and four-space indented code (1121). There's no `\brief`, the first paragraph being the summary, and a wrapped list item continues on the next line indented two spaces.

### Spec style (Vulkan)

`vulkan_core.h` has no prose for its functions or structs. 519 of its 521 comments are a single `//` line, 443 of them `// VK_X is a preprocessor guard. Do not pass it to API calls.` above the macro `VK_X`, and the rest name a version (`// Vulkan 1.1 version number`) or follow a macro on its line.

### Docmaker (FreeType)

```c
/**************************************************************************
 *
 * @function:
 *   FT_Init_FreeType
 *
 * @description:
 *   Initialize a new FreeType library object.
 *
 * @output:
 *   alibrary ::
 *     A handle to a new library object.
 *
 * @return:
 *   FreeType error code.  0~means success.
 *
 * @note:
 *   ... use @FT_New_Library instead ...
 */
```

Here tags end in a colon (`@description:`), arguments are `name ::` entries under `@input:` and `@output:`, a name is referred to as `@Name` mid-sentence and a box of `*` surrounds the whole. 619 comments use a tag.

### Kernel-doc, LZ4 and other tag styles

- Kernel-doc (`linux/*.h`): `struct name - summary` and `@field:<tab>text` lines.
- LZ4: `/*! name() :` as a title, then `@name : text` or an indented `name : text` per argument, `@return : text` or `return : text`, and `Note 1 :` paragraphs.
- Curl: man-page words, `NAME name()` and `DESCRIPTION` on their own lines, then prose.
- glibc: plain prose, with an indented block for an example (1079 comments have one).
- MojoShader, meshoptimizer, stb: prose, with a blank-line-free list of arguments (`destination must contain enough space ...`).

### Trailing and decoration

- Trailing member comments: `///<`, `//!<`, `/**<` in SDL, X11, lz4, libevdev; plain `// text` after a member in ImGui, Raylib, stb and Curl (the member's comment can also be the line above).
- Banners and separators: `/*---- Title ----*/`, `//---`, `/*****/` boxes, `// [SECTION] ...` headings. 14 in SDL3, 26 in ImGui, 20 in lz4, 36 in glibc, 756 lines in FreeType.
- License and copyright blocks: 96 in SDL3, 144 in X11, 1153 in glibc, 1253 in MinGW. The first comment of a header often reaches the first declaration.
- Commented-out code: 33 in SDL3, 32 in FreeType, 17 in X11 (a few per library).
- Version and availability notes: `\since` in SDL, `Available since ...` in Curl, `OpenGL 1.3` in GL, `// Patch version should always be set to 0` in Vulkan.
- Bare URLs: 359 in glibc, 103 in SDL3, 94 in MinGW.

## What the generator writes

| In the header | In the Jai comment |
| --- | --- |
| `\brief text`, `\details`, `@description:` | the text, as its own paragraph |
| `\param[in] x text`, `\param [out] x text` (LLVM's spacing) | `- x: text`; `[out]` gives `- x: (output) text`, `[in,out]` `(input and output)` |
| `\param x,y text`, `\param x, y text` | `- x, y: text` |
| a comment after a parameter: `int v /**< [in] text */`, `int v, ///< text` | the same list item, with the other parameter lines and before `Returns` |
| `@name: text` (kernel-doc), `name : text` indented (the name may be up to three capitalized words, as `Mac OS X :`), `name :: text` under `@input:` | `- name: text` |
| `\return`, `\returns`, `@return:`, `return :` | `Returns text` |
| `\retval V text` | `- Returns `V`: text` |
| `\sa A`, `\see B C` | one line `See also: [A], [B], [C]`; a name the output does not bind is `` `A` `` |
| `\note`, `\remark`, `\warning`, `\attention`, `\deprecated`, `\since`, `\threadsafety`, `\todo`, `\bug`, `\pre`, `\post` | a paragraph that starts `**Note:**`, `**Warning:**`, ..., `**Since:**`, `**Thread safety:**` |
| `Note : text`, `Warning: text`, `Note 2 :` | the same labelled paragraph |
| `\par Title` | `**Title**`, then the text as a paragraph |
| `\li text`, `\arg text`, `* text` | `- text` |
| `\code ... \endcode`, `\code{.cpp}` | a fence with the language (`c` by default); the indentation the lines share is dropped |
| `\startuml`, `\dot`, `\msc`, `\mermaid` and their `\end` | a fence named `plantuml`, `dot`, `msc` or `mermaid` |
| `\htmlonly`, `\latexonly`, `\manonly`, `\rtfonly`, `\xmlonly`, `\docbookonly` up to their `\end` | dropped with the lines inside: they are for one output format |
| a line that ends in a colon, then lines indented three or more spaces further (Google's example style) | a fence (`c` or `text`), when the lines read as code; sentences stay a paragraph |
| `\verbatim`, a block indented four spaces after an empty line, `<pre>` | a fence: `c` when the lines end like C, otherwise `text`; an indented block of sentences is a paragraph |
| `<table>` | a `text` fence with one line per row, the cells apart by ` | ` |
| `<ul>`, `<ol>`, `<li>` | `- item` lines, a list inside a list indented two spaces |
| `[text](Page#anchor)`, `[text](#anchor)` (a wiki's page or anchor) | the text alone; `[text](https://...)` stays a link |
| `<a href="https://...">text</a>` | `[text](https://...)`; a relative address keeps the text only |
| `{@link #NAME}`, `{@code x}`, `&lt;`, `&amp;` | `[NAME]` or `` `NAME` ``, `` `x` ``, `<`, `&` |
| `@abstract`, `@discussion`, `@result` (HeaderDoc) | the same as `\brief`, `\details`, `\return` |
| `@return` or `@ref` in the middle of a sentence | the word |
| `` `name' `` (GNU quotes) | `` `name` `` |
| `\c x`, `\p x`, `\a x`, `\cite x` | `` `x` `` |
| `\f$ x \f$`, `\f[ x \f]`, `\f( x \f)` | `` `x` `` |
| `\emoji smile` | `:smile:` |
| `\n` | a space |
| `\$`, `\|`, `\@`, `\#`, `\<`, `\>`, `\&`, `\%`, `\"`, `\\` | the character |
| `\image html file "caption"` | the caption as a paragraph; no caption, nothing (the file is not part of the output) |
| `\xrefitem key "Heading" "List" text` | `**Heading:** text` |
| `\e x`, `<i>`, `<em>` | `*x*`; `<b>`, `\b` give `**x**`; `<tt>`, `<code>` give code |
| `\ref X`, `@ref X`, `@FT_Name`, `\copydoc X` | `[X]` when bound, else `` `X` ``; `\copydoc` writes `See [X].` |
| `\ref X "title"` | `title ([X])`, or the title alone when `X` is not bound |
| an identifier with an underscore or `()` in prose (`SDL_GetError()`, `VK_X`) | `[Name]` when the output binds a type, procedure or macro of that name, else code (an enum value is always code) |
| a CamelCase name that the output binds (`ImGuiContext`) | `[Name]`; it is left as it is otherwise |
| `TODO(name): text`, `TODO: text`, `FIXME: text`, `Deprecated: text` | `**To do (name):** text`, `**To do:** text`, `**Fix:** text`, `**Deprecated:** text` |
| `| a | b |` rows, `# Heading` lines, `<h1>` to `<h6>` | the rows and the heading each on a line of their own, `<h2>` as `## Title` |
| `&copy;`, `&reg;`, `&trade;`, `&hellip;`, `&ndash;`, `&mdash;` | the character |
| `[Internal]`, `[BETA API]`, `[[stage_in]]` | `` `[Internal]` `` and `` `[[stage_in]]` `` (not links) |
| `@mystery text` | kept as written, as a paragraph |
| `\defgroup`, `\ingroup`, `\name` and `@name Title`, `\file`, `\author`, `\fn`, `\struct`, `@section:`, `@order:` and the like | dropped, with the paragraph of the tag that names a place or a declaration |
| a line only of `name() :` | dropped: it names the declaration below |
| a banner, a separator (`////`, `----`, `****`), a box's edge, the `*` column | dropped |
| a run of three or more `-`, `=`, `_`, `~`, `#`, `+`, `/` or `*` that is the first or last word of a line, with spaces or tabs around it (`*******<tab>Title<tab>*******`) | dropped; a shorter run (`--`, `==`, `**argv`), a run inside the text or in a word (`AddFont***`, `---->`) and a table's `\| --- \|` row stay |
| tabs between words | one space |
| empty lines in a row | one, code fences included; none at the start or end of a comment |
| a license or copyright notice, including LLVM's file header (`Part of the LLVM Project, under the Apache License`, `SPDX-License-Identifier`) | the whole comment is dropped |
| an empty comment | no comment |

Text is joined by Markdown rules and wrapped at `[format].max-width` of the nearest `jacket.toml`. A trailing member comment is one line; its `<` marker (`///<`, `//!<`, `/**<`, `/*!<`) is not part of the text. libclang attaches no comment to a parameter, so the generator reads the `/**<`, `/*!<`, `///<` or `//!<` comment after a parameter (and after its comma) from the source.

### Examples

SDL3, as written in `SDL_video.h` and as the generator writes it (the test in `stdlib/Bindings_Generator/tests/generator-comment-markdown.jai` holds the exact output; `SDL_GetError` is a link because the module binds it):

```c
 * \param title the title of the window, in UTF-8 encoding.
 * \returns the window that was created or NULL on failure; call
 *          SDL_GetError() for more information.
 *
 * \threadsafety This function should only be called on the main thread.
 *
 * \since This function is available since SDL 3.2.0.
 *
 * \sa SDL_CreateWindowAndRenderer
 * \sa SDL_DestroyWindow
```

```jai
// - title: the title of the window, in UTF-8 encoding.
//
// Returns the window that was created or NULL on failure; call [SDL_GetError] for more information.
//
// **Thread safety:** This function should only be called on the main thread.
//
// **Since:** This function is available since SDL 3.2.0.
//
// See also: [SDL_CreateWindowAndRenderer], [SDL_DestroyWindow]
```

## Limits

- Only types, procedures and macros that the output binds become links (`[SDL_Window]`, `[VK_X]`). A macro named in an enum value's comment, and an enum value anywhere, is code, since a file written for one system names values that another system's file lacks. The declaration a comment sits above is code too, as is any name the output doesn't bind, such as a macro whose value the generator can't express.
- A comment that isn't about a declaration, such as a banner between two, can't be told apart, because libclang attaches each comment to the declaration after it.
- A list written in running text without markers stays a paragraph, as in `destination must contain enough space ...`.
- Other languages, ASCII tables and diagrams outside an indented block are kept and wrapped like prose.

## Doxygen commands

This covers every command in Doxygen's command reference. `@` works like `\`, and a command in the middle of a sentence is just a word of it (`will @return a pointer`).

| Commands | Result |
| --- | --- |
| `\brief`, `\short`, `\abstract`, `\details`, `\description`, `\discussion` | the text, a paragraph |
| `\param`, `\tparam` (with `[in]`, `[out]`, `[in,out]`) | `- name: text` |
| `\return`, `\returns`, `\result` | `Returns text` |
| `\retval V` | `- Returns `V`: text` |
| `\throw`, `\throws`, `\exception X` | ``- Throws `X`: text`` |
| `\sa`, `\see`, `\relates` | `See also: ...` |
| `\note`, `\remark`, `\remarks`, `\attention`, `\important`, `\warning`, `\deprecated`, `\since`, `\threadsafety`, `\todo`, `\bug`, `\test`, `\pre`, `\post`, `\invariant` | `**Label:** text` (`Note`, `Attention`, `Important`, `Warning`, ...) |
| `\par Title` | `**Title**` and a paragraph |
| `\li`, `\arg` | `- text` |
| `\code`, `\verbatim` and their `\end` | a fence |
| `\c`, `\p` | code; `\a`, `\e`, `\em` italic; `\b` bold |
| `\ref`, `\copydoc`, `\copybrief`, `\copydetails`, `\link X text \endlink` | `[X]` when bound, else code; a `\copydoc` alone in a line is `See [X].` |
| `\defgroup`, `\addtogroup`, `\weakgroup`, `\ingroup`, `\name`, `\cond`, `\endcond`, `\internal`, `\endinternal`, `\if`-family ends, `\parblock`, `\anchor`, `\overload`, `\noop`, `\hideinitializer`, `\public`, `\private`, `\protected`, `\static`, `\pure`, the `\...section` and `\show...`/`\hide...` switches, the `\...graph` switches | the line is dropped |
| `\include`, `\snippet`, `\dontinclude`, `\skip`, `\until`, `\line`, `\htmlinclude`, `\verbinclude`, `\dotfile` and the other commands that pull in a file | the line is dropped: the file is not part of the output |
| `\startuml`, `\dot`, `\msc`, `\mermaid`, `\htmlonly` and the other `\...only` blocks, `\image`, `\xrefitem`, `\f$`, `\emoji`, `\cite`, `\n` | as in the table above |
| `\file`, `\author`, `\authors`, `\date`, `\version`, `\copyright`, `\fn`, `\var`, `\typedef`, `\def`, `\struct`, `\union`, `\enum`, `\class`, `\namespace`, `\interface`, `\protocol`, `\category`, `\concept`, `\package`, `\property`, `\page`, `\mainpage`, `\section`, `\subsection`, `\example` | the paragraph is dropped |

The bound headers use none of the include, diagram, format-only, `\image`, `\xrefitem`, formula, `\emoji` or `\cite` commands. They're handled because a header following Doxygen's reference might, and an unknown command keeps its words.

## Style guides

The rules were checked against Doxygen's "Documenting the code" chapter and command reference, the comment section of Google's C++ style guide and LLVM's coding standards.

- **Doxygen.** `/** */`, `/*! */`, `///` and `//!` open a comment block. `///<`, `//!<`, `/**<` and `/*!<` document the member before them, and so does a comment after a parameter (`int v /**< [in] text */`). A `///@{` group and `\name` are dropped. The commands are in the tables above; the ones that include a file, draw a graph or write for one output format have no place in a Jai doc and are dropped.
- **Google C++.** Comments are `//` or `/* */`. An example is written under a line that ends in a colon, indented, with no empty line before it: that is a fence. `TODO(name): text` and `Deprecated: text` are labelled paragraphs. Argument names in backticks stay as they are.
- **LLVM.** The `//===---===//` file header carries the license and is dropped, as is the `llvm-c` `|*` box. `\p` is code, `\param [out] name` and `\returns` are list items and `Returns`, and a `\code` example indented three spaces is a fence with no indentation.

## Regeneration

`lz4`, `xxHash`, `stb_image`, `stb_image_write`, `stb_image_resize`, `stb_vorbis`, `WebGPU` and `Linux` have been regenerated with these rules. The other bindings read headers that couldn't be downloaded at the time, so they keep the comments of their last run until `generate.py` runs again.
