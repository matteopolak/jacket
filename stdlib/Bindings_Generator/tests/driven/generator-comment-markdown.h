/* Snippets of real headers: SDL3 and SDL2 (Doxygen), WebGPU, FreeType (docmaker), LZ4, Curl, Vulkan and ImGui. */

typedef struct SDL_Window SDL_Window;
typedef struct SDL_Renderer SDL_Renderer;

/**
 * Create a window and default renderer.
 *
 * \since This function is available since SDL 3.2.0.
 */
extern SDL_Window *SDL_CreateWindowAndRenderer(int width, int height);

/**
 * Destroy a window.
 *
 * \param window the window to destroy.
 */
extern void SDL_DestroyWindow(SDL_Window *window);

/**
 * Create a window with the specified dimensions and flags.
 *
 * If you intend to use this window with an SDL_Renderer, you should use
 * SDL_CreateWindowAndRenderer() instead of this function, to avoid window
 * flicker.
 *
 * `flags` may be any of the following OR'd together:
 *
 * - `SDL_WINDOW_HIGH_PIXEL_DENSITY`: window uses high pixel density back
 *   buffer if possible
 * - `SDL_WINDOW_MOUSE_CAPTURE`: window has mouse captured (unrelated to
 *   MOUSE_GRABBED)
 *
 * \param title the title of the window, in UTF-8 encoding.
 * \param w the width of the window.
 * \param h the height of the window.
 * \returns the window that was created or NULL on failure; call
 *          SDL_GetError() for more information.
 *
 * \threadsafety This function should only be called on the main thread.
 *
 * \since This function is available since SDL 3.2.0.
 *
 * \sa SDL_CreateWindowAndRenderer
 * \sa SDL_CreatePopupWindow
 * \sa SDL_DestroyWindow
 */
extern SDL_Window *SDL_CreateWindow(const char *title, int w, int h);

/**
 * Set the SDL error message for the current thread.
 *
 * Calling this function will replace any previous error message that was set.
 *
 * \param fmt a printf()-style message format string.
 * \param ... additional parameters matching % tokens in the `fmt` string, if
 *            any.
 * \returns always -1.
 *
 * \since This function is available since SDL 2.0.0.
 *
 * \sa SDL_ClearError
 * \sa SDL_GetError
 */
extern int SDL_SetError(const char *fmt);

/**
 * \brief Query the size of a window.
 *
 * Doxygen style, as in older SDL: \c w and \c h are set only when not
 * NULL. See \ref SDL_Window.
 *
 * \param[in] window the window to query.
 * \param[out] w a pointer filled in with the width, may be NULL.
 * \return 0 on success.
 * \note The size is in screen coordinates.
 * \warning Do not call this from a signal handler.
 * \deprecated Use SDL_GetWindowSizeInPixels() instead.
 */
extern int SDL_GetWindowSize(SDL_Window *window, int *w);

/**
 * This is an \ref OutputString.
 *
 * The `INIT` macro sets this to @ref WGPU_STRING_VIEW_INIT.
 */
extern int wgpu_string_view;

/**
 * Proc pointer type for @ref SDL_GetWindowSize:
 * > @copydoc SDL_GetWindowSize
 */
typedef int (*SDL_ProcGetWindowSize)(SDL_Window *window, int *w);

/**************************************************************************
 *
 * @function:
 *   FT_Init_FreeType
 *
 * @description:
 *   Initialize a new FreeType library object.  The set of modules that are
 *   registered by this function is determined at build time.
 *
 * @output:
 *   alibrary ::
 *     A handle to a new library object.
 *
 * @return:
 *   FreeType error code.  0~means success.
 *
 * @note:
 *   In case you want to provide your own memory allocating routines, use
 *   @SDL_DestroyWindow instead, followed by a call to @SDL_CreateWindow
 *   and
 *   @SDL_GetWindowSize.
 */
extern int FT_Init_FreeType(int *alibrary);

/*! LZ4_compress_default() :
 *  Compresses 'srcSize' bytes from buffer 'src'
 *  into already allocated 'dst' buffer of size 'dstCapacity'.
 *     @return  : the number of bytes written into buffer 'dst' (necessarily <= dstCapacity)
 *                or 0 if compression fails
 *
 * Note : This function is protected against buffer overflow scenarios.
 */
extern int LZ4_compress_default(const char *src, char *dst, int srcSize, int dstCapacity);

/*
 * NAME curl_easy_ssls_export()
 *
 * DESCRIPTION
 *
 * The curl_easy_ssls_export function iterates over all SSL sessions stored
 * in the easy handle (or underlying share) and invokes the passed
 * callback. Compare SDL_GetWindowSize() for a bound name.
 *
 */
extern int curl_easy_ssls_export(int *curl);

// VK_VERSION_1_0 is a preprocessor guard. Do not pass it to API calls.
#define VK_VERSION_1_0 1

/*
  Simple DirectMedia Layer
  Copyright (C) 1997-2025 Sam Lantinga <slouken@libsdl.org>

  This software is provided 'as-is', without any express or implied
  warranty.  In no event will the authors be held liable for any damages
  arising from the use of this software.

  Permission is granted to anyone to use this software for any purpose,
  including commercial applications, and to alter it and redistribute it
  freely, subject to the following restrictions:

  1. The origin of this software must not be misrepresented; you must not
     claim that you wrote the original software. If you use this software
     in a product, an acknowledgment in the product documentation would be
     appreciated but is not required.
  2. Altered source versions must be plainly marked as such, and must not be
     misrepresented as being the original software.
  3. This notice may not be removed or altered from any source distribution.
*/
extern int after_license(void);

/**
 * Query data.
 *
 * \code
 * SDL_Window *window = SDL_CreateWindow("x", 1, 2);
 * \endcode
 *
 * \verbatim
 * +-----+
 * | box |
 * +-----+
 * \endverbatim
 *
 * <b>Bold</b> and <i>italic</i> and <tt>code</tt><br>next line.
 */
extern int doxygen_blocks(void);

struct fields {
    int a; ///< The \c a value.
    int b; //!< The width of the \p window.
};

/* [Internal] use only; the shader's output can include a float with the [[point_size]] decorator, and
   [[buffer(14)]]. See [the manual](https://example.org/manual) for a[i] and [0]. */
extern int bracketed(void);

/**
 * Doxygen lists and paragraphs.
 *
 * \par Example
 * Call it twice.
 * \li first item
 * \li second item
 *
 * \retval 0 on success.
 * \retval -1 when the window is gone.
 *
 * \sa SDL_Window for the type
 */
extern int doxygen_more(void);

/*
 * Notes:
 *
 *     int x = 1;
 *     x += 2;
 *
 * 1. First step
 * 2. Second step, which has enough words in it that it wraps past the width of the line it is written on and goes on
 * * a star bullet
 */
extern int markdown_more(void);

/*! LZ4_decompress_safe() :
 * @compressedSize : is the exact complete size of the compressed block.
 * @dstCapacity : is the size of destination buffer (which must be already allocated),
 *                presumed an upper bound of decompressed size.
 * @return : the number of bytes decompressed into destination buffer (necessarily <= dstCapacity)
 *           If destination buffer is not large enough, decoding will stop and output an error code (negative value).
 * Note 1 : This function is protected against malicious data packets :
 *          it will never writes outside 'dst' buffer, nor read outside 'source' buffer.
 */
extern int LZ4_decompress_safe(const char *src, char *dst, int compressedSize, int dstCapacity);

/*! LZ4_compressBound() :
    Provides the maximum size that LZ4 compression may output in a "worst case" scenario.
        inputSize  : max supported value is LZ4_MAX_INPUT_SIZE
        return : maximum output size in a "worst case" scenario
              or 0, if input size is incorrect (too large or negative)
*/
extern int LZ4_compressBound(int inputSize);

/**
 * struct acrn_mmio_request - Info of a MMIO I/O request
 * @direction:	Access direction of this request (ACRN_IOREQ_DIR_*)
 * @reserved:	Reserved for alignment and should be 0
 */
struct acrn_mmio_request {
    int direction;
    int reserved;
};

/* The numeric version number is also available "in parts" by using these
   defines: */
#define PARTS_MAJOR 8

/* If set to Undefined, [defaults](@ref LZ4_compressBound) to one. Succeeds if
 * dstCapacity >= LZ4_compressBound(srcSize). */
extern int ref_link_decl(void);

#define LINK_LIMIT 12

enum link_mode {
    LINK_MODE_FAST,
    LINK_MODE_SLOW
};

/* Holds at most LINK_LIMIT items, in LINK_MODE_SLOW or LINK_MODE_FAST; LINK_UNKNOWN is not bound. */
extern int link_use(void);

/* LINK_OTHER is the name of the macro this comment is above; LINK_LIMIT is another one. */
#define LINK_OTHER 1

/**
 * Compute stuff with a {@link #LINK_LIMIT} or {@code buf[0]}, see
 * {@link
 * link_use} and <a href="https://example.org/doc">the
 * docs</a> or <a href="/reference/x">a page</a>. Use &lt;stdio.h&gt; &amp; more.
 *
 * Example:
 * <pre><code>
 * int x = 1 &lt; 2;
 * </code></pre>
 *
 * The following is true: <ul> <li>First<ul> <li>nested</li> </ul> </li> <li>Second</li> </ul> Afterwards
 * the call will @return a value, with the @ref
 * LINK_LIMIT cap and the ISO_IEC_23008-3 name.
 */
extern int html_blocks(void);

/**
 * \name Group title
 *
 * [BETA API] Headline.
 *
 * @abstract Atomic OR of two values.
 *
 * @discussion The cast (\ref link_mode)0 is plain.
 *
 * @result Returns the original value.
 */
extern int headerdoc(void);

/**************************************************************************
 *
 * @function:
 *   docmaker_entries
 *
 * @input:
 *   mode ::
 *     The mode.
 *
 *     More about the mode.
 *
 * @return:
 *   Whether it worked.
 *
 */
extern int docmaker_entries(int mode);

/*
 *  Availability:
 *    Mac OS X:         in version 10.6 and later
 *    CarbonLib:        not available
 *    Non-Carbon CFM:   not available
 */
extern int availability(void);

// /////////////////
// Slash banner
extern int slash_banner(void);

/**
 * Takes the `name' of a thing, which `float power=1.0f' is not.
 *
 * <table> <tr><th colspan="2">Target</th> <th>Use</th></tr> <tr> <td><code>PRIV</code></td><td
 * colspan="2"></td> <td>Preview &amp; record.</td> </tr> </table>
 *
 * @return
 *   Returns true on success.
 */
extern int tables_and_quotes(void);

/**
 * \brief Throws things.
 * \throws link_error when it fails
 * \important Mind this.
 * \invariant Always true.
 * \anchor spot
 * \internal
 * See \link link_use the call\endlink and \copybrief link_use.
 */
extern int doxygen_rest(void);

/* Does not compile "[ __restrict]" by itself. */
extern int spaced_bracket(void);

/**
 * Holds when <code>== </code>LINK_LIMIT is true.
 *
 * @return
 *   The given value, or <code>0</code>.
 */
extern int article_and_code(void);

/**
 * Pick a layout (see [the channels of
 * audio](CategoryAudio#channel-layouts)), a [`link_use`](link_use#examples) call, the [Remarks](#remarks),
 * and the [manual](https://example.org/manual).
 */
extern int wiki_links(void);

enum enum_scope {
    /* Below LINK_LIMIT, which is a macro. */
    ENUM_SCOPE_FIRST,
    ENUM_SCOPE_SECOND
};
