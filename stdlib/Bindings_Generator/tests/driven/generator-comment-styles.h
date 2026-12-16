/* Comment conventions from Doxygen's documenting-the-code chapter, the Google C++ style guide and LLVM's coding standards. */

/* Trailing markers after a member. */
struct Trail {
    int a; /**< after a */
    int b; /*!< after b */
    int c; //!< after c
    int d; ///< after d
};

enum Mode {
    MODE_A, /**< mode a */
    MODE_B /*!< mode b */
};

/* A comment after a parameter documents it; Doxygen reads a direction in brackets at its start. */

/**
 * Inline parameter docs.
 *
 * @return the sum
 */
int inline_params(int v /**< [in] the first value. */, int *out /**< [out] the result. */, int plain ///< the plain one.
);

/** Both kinds: the function's own tags and a parameter comment. */
int both_params(int one /**< [in,out] the state. */, int two);

/*===-- llvm-c/Header.h - C Interface ----------------------------*- C -*-===*\
|*                                                                            *|
|* Part of the LLVM Project, under the Apache License v2.0 with LLVM          *|
|* Exceptions.                                                                *|
|* See https://llvm.org/LICENSE.txt for license information.                  *|
|* SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception                    *|
|*                                                                            *|
\*===----------------------------------------------------------------------===*/
int llvm_after_boxed_banner(void);

//===----------------------------------------------------------------------===//
//
// Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
// See https://llvm.org/LICENSE.txt for license information.
// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//
//===----------------------------------------------------------------------===//
int llvm_after_slash_banner(void);

/** @name Group A
 *  @{ */
/** Member in a group. */
int in_name_group(void);
/** @} */

/** Visibility and display switches.
 *  \public
 *  \static
 *  \pure
 *  \privatesection
 *  \showinitializer
 *  \callgraph
 *  \hidecallergraph
 *  \snippet foo.c block
 *  \include example.c
 *  \dontinclude example.c
 *  \skip x
 *  \until y
 *  \htmlinclude page.html
 *  \verbinclude out.txt
 *  \dotfile graph.dot
 *  \sa
 *  After the switches.
 */
int switches(void);

/** Blocks for other formats.
 *  \htmlonly
 *  <b>html</b> text
 *
 *  after a blank line
 *  \endhtmlonly
 *  \latexonly
 *  \alpha
 *  \endlatexonly
 *  Kept after them.
 */
int format_blocks(void);

/** Diagrams.
 *  \startuml
 *  A -> B
 *  \enduml
 *  \dot
 *  digraph { a -> b }
 *  \enddot
 *  \msc
 *  a,b;
 *  \endmsc
 */
int diagrams(void);

/** Cross-reference lists.
 *  \xrefitem mytodo "Todo" "Todo List" Handle the error.
 *  \image html pic.png "A caption."
 *  \image latex plain.png
 */
int xref(void);

/** Inline commands.
 *
 *  \param x,y the coordinates.
 *
 *  A formula \f$ x^2 \f$ and \f[ y = x \f], a cost of \$5, a reference \ref in_name_group "the group member",
 *  \emoji smile, a citation \cite knuth, first \n second.
 */
int inline_cmds(int x, int y);

/// Does foo and bar.
///
/// Typical usage:
/// \code
///   fooBar(false, "quux", Res);
///     indented more
/// \endcode
///
/// \param [out] Result filled with bar sequence on foo success.
///
/// \returns true on success.
int llvm_style(int *Result);

// Returns an iterator, positioned at the first entry
// lexically greater than or equal to `start_word`.
//
// This method is equivalent to:
//    std::unique_ptr<Iterator> iter = table->NewIterator();
//    iter->Seek(start_word);
//    return iter;
//
// Names in sentences: Called with:
//    a word or two
// TODO(user@example.com): Use a cache here.
// TODO: later.
// Deprecated: use google_fn() instead.
// FIXME: broken on empty tables.
int google_fn(int start_word);

/** Markdown blocks.
 *
 * | a | b |
 * |---|---|
 * | 1 | 2 |
 *
 * # Heading
 * Text under the heading.
 *
 * <h2>Html heading</h2>
 * Copyright &copy; 2020 and a&nbsp;space &mdash; and a dash.
 */
int markdown_blocks(void);
