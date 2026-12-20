#!/usr/bin/env bash
# Sourced by the CI scripts that run `jacket test`: the capabilities this runner has, as the value of `--needs`.
# `display` is always listed (CI runs a real or virtual one); `test_font` when JAIC_TEST_FONT_PATH names the pinned
# font, so the tests that draw text run instead of being skipped. GPU comes from JACKET_NEEDS, which jacket reads itself.
# Example: jacket test -q --needs "$(ci_test_needs)"
ci_test_needs() {
  local needs=display
  [[ -n "${JAIC_TEST_FONT_PATH:-}" ]] && needs+=,test_font
  echo "$needs"
}
