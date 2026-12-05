# Architecture records

The round-one tests in `architecture/` scan the sources and compare the result
with the records here. Keep the tab-separated files sorted with one record per
line. Each converted-store row gives the store name and its store, page,
and live-port files. Multiple paths in a column are comma-separated and
`-` represents an empty file set. A shell static row also carries the
reason for keeping it.

Run the architecture checks to see what changed. To update existing
shrink-only counts and remove stale records, run the same test harness with
`IPTV_ARCHITECTURE_BLESS=1`, then inspect the diff and rerun without the
flag so the binary reads the updated data. The updater refuses new
records and count increases. Edit reviewed ownership, exceptions, and
new records explicitly.

```sh
IPTV_ARCHITECTURE_BLESS=1 cargo test --locked -p iptv-app --features test-support --test app -- architecture::
cargo test --locked -p iptv-app --features test-support --test app -- architecture:: catalog_lint::
report_directory=$(mktemp -d)
python3 tools/ci/coupling-report.py --head HEAD --base origin/master --scan-output "$report_directory"
```

The round-two scanner records and metrics are generated for the PR head and
merge base and retained in the `coupling-report` CI artifact. Scanner fixtures
run in the app test binary. Gate 0 will add the audited record lists and
comparison against them.

The playback-to-chooser table shows the operations called from `playback/`
and from its feature modules in `root/`. It gives both the sum of the two
counts and the distinct operations across them. The artifact lists each
operation's caller files.
