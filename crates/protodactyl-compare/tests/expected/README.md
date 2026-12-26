# Report goldens

`report.md` is the expected Markdown for the sample report built by `sample_report()` in `tests/report_files.rs`.

It was written by hand from the format in the Task 7 brief (summary line, findings grouped by severity, notes, images, files) and then confirmed against the writer output line by line. It was not produced by blessing.

To regenerate after an intentional format change:

    BLESS=1 cargo test -p protodactyl-compare --locked --test report_files markdown_matches_golden

Review the resulting diff by eye before keeping it. Without `BLESS=1` the test only compares.

The report timestamp is part of the `Report`, so the golden does not depend on the clock.
