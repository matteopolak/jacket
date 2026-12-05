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

(provide 'jai-eglot-tests)
;;; jai-eglot-tests.el ends here
