;;; jai-eglot-tests.el --- Eglot against a real jailsp  -*- lexical-binding: t; -*-

;; Run (JAILSP is the built server):
;;   JAILSP=target/debug/jailsp emacs --batch -Q -L editors/emacs \
;;     -l editors/emacs/tests/jai-eglot-tests.el -f ert-run-tests-batch-and-exit
;; Needs Emacs 29 or newer.  Fails, naming the problem, when JAILSP is unset.

(require 'ert)
(require 'cl-lib)
(require 'eglot)
(require 'jai-mode)

(defconst jai-eglot-tests--dir
  (file-name-directory (or load-file-name buffer-file-name)))

(defvar jai-eglot-tests--published nil
  "Diagnostics from the last textDocument/publishDiagnostics.")

(cl-defmethod eglot-handle-notification :after
  (_server (_method (eql textDocument/publishDiagnostics))
           &key diagnostics &allow-other-keys)
  (setq jai-eglot-tests--published diagnostics))

;; A project with a folder makes jailsp ask what to check in the background; nobody answers in
;; a batch run, which keeps only the open files checked.
(cl-defmethod eglot-handle-request
  (_server (_method (eql window/showMessageRequest)) &rest _)
  nil)

(defun jai-eglot-tests--wait (what predicate)
  "Wait up to 60 seconds for PREDICATE to return non-nil, naming WHAT on failure."
  (let ((deadline (+ (float-time) 60)))
    (while (and (not (funcall predicate)) (< (float-time) deadline))
      (accept-process-output nil 0.1))
    (or (funcall predicate) (error "Timed out waiting for %s" what))))

(defun jai-eglot-tests--open ()
  "Copy the fixture project to a temporary directory and open main.jai with Eglot."
  (let* ((jailsp (or (getenv "JAILSP")
                     (error "JAILSP is not set: build jailsp and point JAILSP at it")))
         (source (expand-file-name "fixtures/project" jai-eglot-tests--dir))
         (dir (make-temp-file "jai-eglot" t))
         (jai-server-program (expand-file-name jailsp))
         (eglot-sync-connect t)
         (eglot-autoshutdown t))
    (copy-directory source dir nil t t)
    ;; Stored as main.jai.in so the repository's own lint does not read its deliberate error.
    (rename-file (expand-file-name "main.jai.in" dir) (expand-file-name "main.jai" dir))
    (let ((buffer (find-file-noselect (expand-file-name "main.jai" dir))))
      (with-current-buffer buffer
        (unless (eq major-mode 'jai-mode) (error "main.jai is in %s" major-mode))
        (call-interactively #'eglot)
        (jai-eglot-tests--wait "jailsp to connect" #'eglot-current-server))
      buffer)))

(ert-deftest jai-eglot-hover-and-diagnostics ()
  (let ((buffer (jai-eglot-tests--open)))
    (with-current-buffer buffer
      (let ((server (eglot-current-server)))
        (should (equal (plist-get (eglot--server-info server) :name)
                       "jai-language-server"))
        ;; Hover on `add' in `add(1, 2)' returns the doc comment.
        (goto-char (point-min))
        (search-forward "add(1, 2)")
        (goto-char (match-beginning 0))
        (let* ((hover (jsonrpc-request server :textDocument/hover
                                       (eglot--TextDocumentPositionParams)))
               (contents (format "%S" (plist-get hover :contents))))
          (should (string-match-p "Adds two numbers" contents)))
        ;; `missing_name;' on line 10 is reported.
        (jai-eglot-tests--wait
         "diagnostics"
         (lambda ()
           ;; Newer Eglot pulls diagnostics through Flymake; older Eglot receives a push.
           (when (and (bound-and-true-p flymake-mode)
                      (null (flymake-running-backends))
                      (null (flymake-diagnostics)))
             (flymake-start))
           (or (> (length jai-eglot-tests--published) 0)
               (flymake-diagnostics))))
        (should (cl-some #'jai-eglot-tests--on-line-10 (jai-eglot-tests--lines)))))))

(defun jai-eglot-tests--lines ()
  "Zero-based lines of the diagnostics seen, from the push or from Flymake."
  (or (mapcar (lambda (d)
                (plist-get (plist-get (plist-get d :range) :start) :line))
              (append jai-eglot-tests--published nil))
      (mapcar (lambda (d) (1- (line-number-at-pos (flymake-diagnostic-beg d))))
              (flymake-diagnostics))))

(defun jai-eglot-tests--on-line-10 (line)
  "Non-nil when LINE is the zero-based line of `missing_name;'."
  (= line 9))

(defun jai-eglot-tests--project (files main)
  "Open FILES, an alist of names and texts, with Eglot on the one named MAIN.
All of them are visited before the server starts, so it manages each.  Returns an alist
of names and buffers."
  (let* ((jailsp (or (getenv "JAILSP")
                     (error "JAILSP is not set: build jailsp and point JAILSP at it")))
         (dir (make-temp-file "jai-eglot" t))
         (jai-server-program (expand-file-name jailsp))
         (eglot-sync-connect t)
         (eglot-autoshutdown t)
         buffers)
    (with-temp-file (expand-file-name "jacket.toml" dir)
      (insert (format "[project]\nentry = [\"%s\"]\n" main)))
    (dolist (file files)
      (with-temp-file (expand-file-name (car file) dir) (insert (cdr file)))
      (push (cons (car file) (find-file-noselect (expand-file-name (car file) dir)))
            buffers))
    (with-current-buffer (cdr (assoc main buffers))
      (call-interactively #'eglot)
      (jai-eglot-tests--wait "jailsp to connect" #'eglot-current-server))
    buffers))

(defun jai-eglot-tests--messages (buffer)
  "The messages of the Flymake errors of BUFFER (lints are warnings)."
  (with-current-buffer buffer
    (mapcar #'flymake-diagnostic-text
            (cl-remove-if-not
             (lambda (d) (>= (flymake--severity (flymake-diagnostic-type d)) 3))
             (flymake-diagnostics)))))

(defun jai-eglot-tests--hints (buffer)
  "The labels of the inlay hints the server gives for all of BUFFER, joined."
  (with-current-buffer buffer
    (let ((hints (jsonrpc-request
                  (eglot-current-server) :textDocument/inlayHint
                  (list :textDocument (eglot--TextDocumentIdentifier)
                        :range (list :start (list :line 0 :character 0)
                                     :end (list :line 1000 :character 0))))))
      (mapconcat (lambda (hint)
                   (let ((label (plist-get hint :label)))
                     (if (stringp label)
                         label
                       (mapconcat (lambda (part) (plist-get part :value)) label ""))))
                 hints " "))))

;; Eglot sends an edit, and Flymake checks a buffer again, only once the editor is idle, which
;; never happens in a batch run (there is no command loop to be idle in).  Eglot also does not
;; offer to refresh pulled diagnostics, so a file that did not change is checked again only when
;; asked.  The tests do what idling or asking would: send the edit, then check the buffer.
(defun jai-eglot-tests--recheck (buffer)
  "Send the edits made in BUFFER to the server and ask Flymake to check BUFFER again."
  (with-current-buffer buffer
    (eglot--signal-textDocument/didChange)
    (flymake-start nil t)))

(defun jai-eglot-tests--replace-buffer (buffer text)
  "Replace everything in BUFFER with TEXT, without saving, and send the edit."
  (with-current-buffer buffer
    (let ((inhibit-modification-hooks nil))
      (erase-buffer)
      (insert text))
    (should (buffer-modified-p)))
  (with-current-buffer buffer (eglot--signal-textDocument/didChange)))

(ert-deftest jai-eglot-unsaved-edit-reports-and-clears-an-unknown-name ()
  (let* ((text "add :: (a: int, b: int) -> int {\n    return a + b;\n}\n\nmain :: () {\n    total := add(1, 2);\n    again := total;\n}\n")
         (buffer (cdar (jai-eglot-tests--project (list (cons "main.jai" text)) "main.jai"))))
    (with-current-buffer buffer
      (goto-char (point-min))
      ;; `again := total;' loses its `l'.
      (search-forward "again := tota")
      (delete-char 1)
      (should (buffer-modified-p))
      (jai-eglot-tests--recheck buffer)
      (jai-eglot-tests--wait
       "the unknown identifier error"
       (lambda ()
         (cl-some (lambda (m) (string-match-p "unknown identifier" m))
                  (jai-eglot-tests--messages buffer))))
      (insert "l")
      (should (buffer-modified-p))
      (jai-eglot-tests--recheck buffer)
      (jai-eglot-tests--wait
       "the error to clear"
       (lambda ()
         (not (cl-some (lambda (m) (string-match-p "unknown identifier" m))
                       (jai-eglot-tests--messages buffer)))))
      (should (equal (buffer-string) text)))))

(ert-deftest jai-eglot-unsaved-change-in-a-loaded-file-reaches-the-loader ()
  (let* ((lib "value :: () -> int {\n    return 1;\n}\n")
         (changed "value :: () -> string {\n    return \"a\";\n}\n")
         (main "#load \"lib.jai\";\n\nmain :: () {\n    got := value();\n    n: int = value();\n}\n")
         (buffers (jai-eglot-tests--project
                   (list (cons "lib.jai" lib) (cons "main.jai" main)) "main.jai"))
         (lib-buffer (cdr (assoc "lib.jai" buffers)))
         (main-buffer (cdr (assoc "main.jai" buffers))))
    (jai-eglot-tests--wait
     "the s64 hint on `got'"
     (lambda () (string-match-p "s64" (jai-eglot-tests--hints main-buffer))))
    (should (null (jai-eglot-tests--messages main-buffer)))
    (jai-eglot-tests--replace-buffer lib-buffer changed)
    (jai-eglot-tests--wait
     "the string hint on `got'"
     (lambda () (string-match-p "string" (jai-eglot-tests--hints main-buffer))))
    (jai-eglot-tests--recheck main-buffer)
    (jai-eglot-tests--wait
     "the type error on `n'"
     (lambda () (jai-eglot-tests--messages main-buffer)))
    (jai-eglot-tests--replace-buffer lib-buffer lib)
    (jai-eglot-tests--wait
     "the hint to go back to s64"
     (lambda () (not (string-match-p "string" (jai-eglot-tests--hints main-buffer)))))
    (jai-eglot-tests--recheck main-buffer)
    (jai-eglot-tests--wait
     "the type error to clear"
     (lambda () (null (jai-eglot-tests--messages main-buffer))))))

(provide 'jai-eglot-tests)
;;; jai-eglot-tests.el ends here
