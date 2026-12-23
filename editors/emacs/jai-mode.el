;;; jai-mode.el --- Major mode for Jai with jailsp support  -*- lexical-binding: t; -*-

;; Copyright (C) Matthew Polak
;; License: MIT OR Apache-2.0
;; Version: 0.1.0
;; Package-Requires: ((emacs "29.1"))
;; Keywords: languages
;; URL: https://github.com/matteopolak/jacket

;;; Commentary:

;; A major mode for the Jai programming language: syntax highlighting,
;; comments, indentation and `imenu'.  It also registers the `jailsp'
;; language server with Eglot (built into Emacs 29 and later) and, when it is
;; installed, with lsp-mode, so `M-x eglot' works with no configuration.
;;
;; The word lists between the GENERATED markers are written by
;; editors/vscode/scripts/build-grammar.ts from editors/lexicon.json.  Do not
;; edit them by hand.

;;; Code:

(require 'cl-lib)
(require 'rx)
(require 'imenu)

(defgroup jai nil
  "Editing Jai source."
  :group 'languages
  :prefix "jai-")

(defcustom jai-indent-offset 4
  "Number of columns of indentation for each level of nesting."
  :type 'integer
  :safe #'integerp)

(defcustom jai-server-program "jailsp"
  "The language server executable, looked up on `exec-path'."
  :type 'string)

(defcustom jai-server-arguments nil
  "Extra command-line arguments passed to `jai-server-program'."
  :type '(repeat string))

;;;###autoload
(defun jai-server-command ()
  "Return the command list that starts the language server."
  (cons jai-server-program jai-server-arguments))

;;;; Words

;; BEGIN GENERATED (editors/vscode/scripts/build-grammar.ts, from editors/lexicon.json)
(defconst jai--control-words
  '("if" "ifx" "then" "else" "case" "for" "while" "break" "continue" "return" "remove" "defer" "push_context" "using")
  "Control flow and statement keywords.")

(defconst jai--declaration-words
  '("struct" "union" "enum" "enum_flags" "operator" "inline" "no_inline" "interface")
  "Keywords that start a type or procedure modifier.")

(defconst jai--operator-words
  '("cast" "xx")
  "Operators written as words.")

(defconst jai--constant-words
  '("true" "false" "null")
  "Literal constants.")

(defconst jai--variable-words
  '("it" "it_index" "context")
  "Names the compiler gives to the implicit variables.")

(defconst jai--type-words
  '("bool" "int" "float" "float16" "float32" "float64" "float128" "string" "void" "s8" "s16" "s32" "s64" "s128" "u8" "u16" "u32" "u64" "u128" "Type" "Any" "Code")
  "Built-in types.")

(defconst jai--intrinsic-words
  '("size_of" "type_of" "code_of" "type_info" "initializer_of" "is_constant" "align_of" "offset_of")
  "Built-in procedures.")

(defconst jai--cast-flags
  '("no_check" "trunc" "truncate" "force")
  "Flags after `cast,` and `xx,`.")
;; END GENERATED

(defun jai--words-regexp (words)
  "Return a regexp matching any of WORDS as a whole symbol."
  (regexp-opt words 'symbols))

;;;; Syntax table

(defvar jai-mode-syntax-table
  (let ((table (make-syntax-table)))
    ;; `//' to end of line, and nesting `/* */'.
    (modify-syntax-entry ?/ ". 124b" table)
    (modify-syntax-entry ?* ". 23n" table)
    (modify-syntax-entry ?\n "> b" table)
    (modify-syntax-entry ?\" "\"" table)
    (modify-syntax-entry ?\\ "\\" table)
    (modify-syntax-entry ?_ "_" table)
    (dolist (c '(?+ ?- ?= ?< ?> ?! ?& ?| ?^ ?~ ?% ?: ?, ?\; ?. ?? ?@ ?# ?$))
      (modify-syntax-entry c "." table))
    table)
  "Syntax table for `jai-mode'.")

(defun jai--here-string (end-tag-group)
  "Mark a here-string body as a string.
The match at point is `#string TAG'; END-TAG-GROUP is the group that holds
TAG.  The string runs from the end of that line to the line before the
terminating TAG."
  (let ((tag (match-string end-tag-group))
        (body-start (match-end 0)))
    (save-excursion
      (goto-char body-start)
      (when (re-search-forward
             (concat "^[ \t]*" (regexp-quote tag) "\\_>") nil t)
        (let ((body-end (1- (match-beginning 0))))
          (when (> body-end body-start)
            ;; The generic string fence (15) opens at the newline that ends the
            ;; `#string' line and closes at the one before the terminator.
            (put-text-property body-start (1+ body-start)
                               'syntax-table (string-to-syntax "|"))
            (put-text-property body-end (1+ body-end)
                               'syntax-table (string-to-syntax "|"))))))))

(defconst jai--syntax-propertize
  (syntax-propertize-rules
   ("#string\\(?:,[A-Za-z_][A-Za-z0-9_]*\\)*[ \t]+\\([A-Za-z_][A-Za-z0-9_]*\\)[ \t]*$"
    (0 (ignore (jai--here-string 1)))))
  "`syntax-propertize-function' for here-strings.")

;;;; Font lock

(defface jai-escape-face '((t :inherit font-lock-constant-face))
  "Face for escape sequences in strings."
  :group 'jai)

(defconst jai--identifier "[A-Za-z_][A-Za-z0-9_]*")

(defconst jai--number-regexp
  (concat "\\_<\\(?:"
          "0[xX][0-9A-Fa-f_]+"
          "\\|0[bB][01_]+"
          "\\|0[hH][0-9A-Fa-f_]+"
          "\\|[0-9][0-9_]*\\(?:\\.\\(?:[0-9][0-9_]*\\)?\\)?\\(?:[eE][+-]?[0-9_]+\\)?"
          "\\)\\_>")
  "Numeric literals, including separators, floats and exponents.")

(defvar jai-font-lock-keywords
  `(;; `name :: (' and `name :: inline (' declare procedures.
    (,(concat "\\(" jai--identifier "\\)[ \t]*::[ \t]*\\(?:\\(?:inline\\|no_inline\\)[ \t]+\\)?(")
     1 font-lock-function-name-face)
    ;; `Name :: struct' and friends declare types.
    (,(concat "\\(" jai--identifier "\\)[ \t]*::[ \t]*\\(?:struct\\|union\\|enum_flags\\|enum\\)\\_>")
     1 font-lock-type-face)
    ;; Constants and variables being declared.
    (,(concat "^[ \t]*\\(" jai--identifier "\\)[ \t]*::")
     1 font-lock-constant-face)
    (,(concat "^[ \t]*\\(" jai--identifier "\\)[ \t]*:[ \t]*=")
     1 font-lock-variable-name-face)
    (,(concat "\\(?:\\_<\\(?:cast\\|xx\\)\\_>[ \t]*\\)\\(,\\)[ \t]*\\("
              (regexp-opt jai--cast-flags) "\\)\\_>")
     (2 font-lock-builtin-face))
    (">>=?[ \t]*,[ \t]*\\(logical\\)\\_>" 1 font-lock-builtin-face)
    (,(jai--words-regexp jai--control-words) . font-lock-keyword-face)
    (,(jai--words-regexp jai--declaration-words) . font-lock-keyword-face)
    (,(jai--words-regexp jai--operator-words) . font-lock-keyword-face)
    (,(jai--words-regexp jai--constant-words) . font-lock-constant-face)
    (,(jai--words-regexp jai--variable-words) . font-lock-builtin-face)
    (,(jai--words-regexp jai--type-words) . font-lock-type-face)
    (,(concat (jai--words-regexp jai--intrinsic-words) "[ \t]*(")
     1 font-lock-builtin-face)
    ;; Any `#name' is a directive, known or not.
    ("#[A-Za-z_][A-Za-z0-9_]*" . font-lock-preprocessor-face)
    ;; Notes: `@foo' and `@"foo bar"'.
    ("@\\(?:[A-Za-z_][A-Za-z0-9_]*\\|\"\\(?:[^\"\\\\]\\|\\\\.\\)*\"\\)"
     . font-lock-doc-markup-face)
    ;; Polymorphic names: `$T' and `$$x'.
    ("\\$\\$?[A-Za-z_][A-Za-z0-9_]*" . font-lock-type-face)
    (,jai--number-regexp . font-lock-constant-face)
    ;; Escapes inside strings.
    ("\\\\\\(?:[nrt0eabfv%\\\\\"']\\|x[0-9A-Fa-f]\\{2\\}\\|d[0-9]\\{3\\}\\|u[0-9A-Fa-f]\\{4\\}\\|U[0-9A-Fa-f]\\{8\\}\\)"
     0 (when (nth 3 (syntax-ppss)) 'jai-escape-face) prepend))
  "Font-lock keywords for `jai-mode'.")

;;;; Indentation

(defun jai--line-starts-with-closer-p ()
  "Non-nil if the current line starts with a closing bracket."
  (save-excursion
    (back-to-indentation)
    (looking-at "[]})]")))

(defun jai-indent-line ()
  "Indent the current line by bracket nesting.
A line inside brackets is indented one level past the line that opened them;
a line that starts with a closing bracket lines up with that line.  Strings
and comments keep the indentation they have."
  (interactive)
  (let ((ppss (save-excursion (syntax-ppss (line-beginning-position))))
        (closer (jai--line-starts-with-closer-p))
        (savep (> (current-column) (current-indentation)))
        indent)
    (if (or (nth 3 ppss) (nth 4 ppss))
        ;; Inside a string or a comment: leave the line alone.
        nil
      (setq indent
            (if (nth 1 ppss)
                (save-excursion
                  (goto-char (nth 1 ppss))
                  (+ (current-indentation)
                     (if closer 0 jai-indent-offset)))
              0))
      (if savep
          (save-excursion (indent-line-to indent))
        (indent-line-to indent)))))

;;;; Imenu

(defconst jai-imenu-generic-expression
  `(("Types"
     ,(concat "^[ \t]*\\(" jai--identifier
              "\\)[ \t]*::[ \t]*\\(?:struct\\|union\\|enum_flags\\|enum\\)\\_>")
     1)
    ("Procedures"
     ,(concat "^[ \t]*\\(" jai--identifier
              "\\)[ \t]*::[ \t]*\\(?:\\(?:inline\\|no_inline\\)[ \t]+\\)?(")
     1)
    ("Imports"
     ,(concat "^[ \t]*\\(" jai--identifier "\\)[ \t]*::?=?[ \t]*#import\\_>")
     1))
  "Value of `imenu-generic-expression' for `jai-mode'.")

;;;; Projects

(defun jai-project-find (dir)
  "Return the project that holds DIR when a `jacket.toml' encloses it.
Added to `project-find-functions' in `jai-mode' buffers, so Eglot starts
the server at the nearest `jacket.toml', as the other editor plugins do."
  (when-let* ((root (locate-dominating-file dir "jacket.toml")))
    (cons 'transient root)))

;;;; Mode

;;;###autoload
(define-derived-mode jai-mode prog-mode "Jai"
  "Major mode for editing Jai source."
  :syntax-table jai-mode-syntax-table
  (setq-local comment-start "// ")
  (setq-local comment-end "")
  (setq-local comment-start-skip "\\(?://+\\|/\\*+\\)\\s *")
  (setq-local comment-end-skip nil)
  (setq-local comment-multi-line t)
  (setq-local indent-line-function #'jai-indent-line)
  (setq-local indent-tabs-mode nil)
  (setq-local electric-indent-chars (append "{}()[]" electric-indent-chars))
  (setq-local font-lock-defaults '(jai-font-lock-keywords nil nil))
  (setq-local syntax-propertize-function jai--syntax-propertize)
  (setq-local imenu-generic-expression jai-imenu-generic-expression)
  (setq-local imenu-case-fold-search nil)
  (add-hook 'project-find-functions #'jai-project-find -10 t))

;;;###autoload
(add-to-list 'auto-mode-alist '("\\.jai\\'" . jai-mode))

;;;; Eglot

;;;###autoload
(defun jai--eglot-contact (&optional _interactive)
  "Return the Eglot contact for `jailsp'."
  (jai-server-command))

;;;###autoload
(with-eval-after-load 'eglot
  (defvar eglot-server-programs)
  (add-to-list 'eglot-server-programs '(jai-mode . jai--eglot-contact)))

;;;; lsp-mode

;; lsp-mode is optional: nothing here runs unless the user loads it.
(declare-function lsp-register-client "lsp-mode")
(declare-function lsp-stdio-connection "lsp-mode")
(declare-function lsp-activate-on "lsp-mode")
(declare-function make-lsp-client "lsp-mode")
(defvar lsp-language-id-configuration)

;;;###autoload
(with-eval-after-load 'lsp-mode
  (add-to-list 'lsp-language-id-configuration '(jai-mode . "jai"))
  (lsp-register-client
   (make-lsp-client
    :new-connection (lsp-stdio-connection #'jai-server-command)
    :activation-fn (lsp-activate-on "jai")
    :major-modes '(jai-mode)
    :priority 0
    :server-id 'jailsp)))

(provide 'jai-mode)

;;; jai-mode.el ends here
