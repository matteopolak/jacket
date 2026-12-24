/* ------------------------------------------------------------------
   Fenced block
   ------------------------------------------------------------------ */
int fenced_dashes;

/*
 * ====================
 * Heading
 * ====================
 */
int fenced_equals;

/*********************************************************
 * Stars
 *********************************************************/
int fenced_stars;

/***
 * Three stars
 ***/
int fenced_short;

/*-************************************
*  Simple Functions
**************************************/
int fenced_title;

/*-********************* Streaming Functions *********************/
int fenced_title_line;

/* *====================================================================** */
int fence_only;

/* Mentions char * at the end of a line, *
 * and *** inside the text. */
int kept_stars;

/**
 * A list item - with a dash and ---- inside the sentence.
 */
int kept_inline;

/*****************************************************************************
 *                                                                           *
 *                              Boxed Title                                  *
 *                                                                           *
 *****************************************************************************/
int boxed_title;

/*****************************************************************************
 * Text wrapped inside a box ends with the box's edge,                       *
 * which is not part of it.                                                  *
 *****************************************************************************/
int boxed_text;

/* ************************************************************
 *
 *
 * Blank lines
 *
 *
 *
 * stay single.
 *
 *
 ************************************************************ */
int blank_runs;

/*
 * Example:
 *
 *     first();
 *
 *
 *
 *     second();
 */
int blank_runs_in_code;

/*
 *
 *
 * Only the text.
 *
 *
 */
int blank_edges;

/* ******* Creation and destruction ***********/
int title_one_line;

//	*******	Creation and destruction	***********
int title_tabs;

/* ===== Rule then text ===== */
int rule_both_sides;

/*
 * ----------
 * Words	separated	by tabs.
 * ----------
 */
int tab_words;

/* A pointer char **argv, a == b, and a -- b are text. */
int short_runs;

/*
 * Run `char ***names` and list ----> arrows.
 *
 * ```c
 * char **argv = 0;
 * ```
 */
int code_stars;

/*
 * | Name | Meaning |
 * | ---- | ------- |
 * | a    | first   |
 */
int table_rule;

/*
 * **Bold text** and ****
 * AddFont*** functions.
 */
int stars_in_words;
