;;; jai-mode-tests.el --- ERT tests for jai-mode  -*- lexical-binding: t; -*-

;; Run: emacs --batch -Q -L editors/emacs -l editors/emacs/tests/jai-mode-tests.el -f ert-run-tests-batch-and-exit

(require 'ert)
(require 'jai-mode)

(defconst jai-tests-dir
  (file-name-directory (or load-file-name buffer-file-name)))

(defun jai-tests--sample ()
  "Return a buffer visiting the sample file, in `jai-mode'."
  (let ((buffer (generate-new-buffer "sample.jai")))
    (with-current-buffer buffer
      (insert-file-contents (expand-file-name "fixtures/sample.jai" jai-tests-dir))
      (jai-mode)
      (font-lock-ensure))
    buffer))

(defun jai-tests--face-at (text &optional occurrence)
  "Return the face of the first character of TEXT in the current buffer.
With OCCURRENCE, use that match (1-based)."
  (save-excursion
    (goto-char (point-min))
    (search-forward text nil nil (or occurrence 1))
    (let ((face (get-text-property (match-beginning 0) 'face)))
      (if (consp face) (car face) face))))

(defun jai-tests--faces (text)
  "Return the list of faces on the first character of TEXT."
  (save-excursion
    (goto-char (point-min))
    (search-forward text)
    (let ((face (get-text-property (match-beginning 0) 'face)))
      (if (listp face) face (list face)))))

(ert-deftest jai-mode-claims-jai-files ()
  (should (eq (cdr (assoc "x.jai" auto-mode-alist #'string-match-p)) 'jai-mode))
  (with-temp-buffer
    (setq buffer-file-name "/tmp/x.jai")
    (set-auto-mode)
    (should (eq major-mode 'jai-mode))
    (set-buffer-modified-p nil)))

(ert-deftest jai-mode-comment-syntax ()
  (with-current-buffer (jai-tests--sample)
    (should (equal comment-start "// "))
    (should (eq (jai-tests--face-at "A line comment") 'font-lock-comment-face))
    (should (eq (jai-tests--face-at "A block comment") 'font-lock-comment-face))
    ;; The nested comment closes only at the second `*/'.
    (should (eq (jai-tests--face-at "still a comment") 'font-lock-comment-face))
    (should-not (eq (jai-tests--face-at "Basic") 'font-lock-comment-face))))

(ert-deftest jai-mode-highlights-constructs ()
  (with-current-buffer (jai-tests--sample)
    (should (eq (jai-tests--face-at "#import") 'font-lock-preprocessor-face))
    (should (eq (jai-tests--face-at "struct") 'font-lock-keyword-face))
    (should (eq (jai-tests--face-at "Vec") 'font-lock-type-face))
    (should (eq (jai-tests--face-at "$T") 'font-lock-type-face))
    (should (eq (jai-tests--face-at "add ::") 'font-lock-function-name-face))
    (should (eq (jai-tests--face-at "int" 1) 'font-lock-type-face))
    (should (eq (jai-tests--face-at "return" 1) 'font-lock-keyword-face))
    (should (eq (jai-tests--face-at "cast") 'font-lock-keyword-face))
    (should (eq (jai-tests--face-at "trunc") 'font-lock-builtin-face))
    (should (eq (jai-tests--face-at "0xFF") 'font-lock-constant-face))
    (should (eq (jai-tests--face-at "1.5e3") 'font-lock-constant-face))
    (should (eq (jai-tests--face-at "@note") 'font-lock-doc-markup-face))
    (should (eq (jai-tests--face-at "\"tab") 'font-lock-string-face))
    (should (memq 'jai-escape-face (jai-tests--faces "\\t%")))))

(ert-deftest jai-mode-here-string-is-a-string ()
  (with-current-buffer (jai-tests--sample)
    ;; `if' inside the here-string body is text, not a keyword.
    (should (eq (jai-tests--face-at "if inside") 'font-lock-string-face))))

(ert-deftest jai-mode-indents-by-brackets ()
  (with-temp-buffer
    (jai-mode)
    (insert "main :: () {\nif x {\ny();\n}\n}\n")
    (indent-region (point-min) (point-max))
    (should (equal (buffer-string)
                   "main :: () {\n    if x {\n        y();\n    }\n}\n"))))

(ert-deftest jai-mode-leaves-comments-and-strings-alone ()
  (with-temp-buffer
    (jai-mode)
    (insert "x :: () {\n/*\n  keep\n*/\n}\n")
    (indent-region (point-min) (point-max))
    (should (string-match-p "\n  keep\n" (buffer-string)))))

(ert-deftest jai-mode-imenu ()
  (with-current-buffer (jai-tests--sample)
    (let* ((index (imenu--make-index-alist t))
           (names (lambda (title)
                    (mapcar #'car (cdr (assoc title index))))))
      (should (member "add" (funcall names "Procedures")))
      (should (member "main" (funcall names "Procedures")))
      (should (member "Vec" (funcall names "Types"))))))

(ert-deftest jai-mode-registers-eglot ()
  (require 'eglot)
  (should (assq 'jai-mode eglot-server-programs))
  (let ((contact (cdr (assq 'jai-mode eglot-server-programs))))
    (should (equal (funcall contact) '("jailsp")))))

(ert-deftest jai-mode-server-command ()
  (let ((jai-server-program "/x/jailsp") (jai-server-arguments '("--a")))
    (should (equal (jai-server-command) '("/x/jailsp" "--a")))))

(ert-deftest jai-mode-finds-jacket-toml-project ()
  (let* ((dir (expand-file-name "fixtures/project/" jai-tests-dir))
         (project (jai-project-find dir)))
    (should (equal (expand-file-name (cdr project)) dir))))

(provide 'jai-mode-tests)
;;; jai-mode-tests.el ends here
