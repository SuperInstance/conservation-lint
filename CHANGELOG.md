# Changelog

## 0.2.0

- Sum check: only `X_TOTAL` / `X_SUM` are totals, and their parts are `X` or `X_...` in the same file. Unrelated names that merely share a substring (and `*_WEIGHT` values) are no longer reported.
- `--json` exits non-zero when there are errors.
- `// N tests` is compared with the tests in that file, not the whole crate.
- A directory with no readable source is an error, not "No issues found". Unreadable files are reported.
- Only arrays named like a distribution are summed. A NaN tolerance no longer passes. Line numbers are those of the match.
- New `ExtractedData` fields `test_functions_by_file` and `unreadable`.
