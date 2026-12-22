# Bundled fixtures

`open-fixture-library.zip` is an unchanged copy of the fixtures in the
[Open Fixture Library](https://github.com/OpenLightingProject/open-fixture-library), commit
`29c17862a6572738d5a20de0560517cb5e73fc64` from 2026-12-22. It is under the MIT licence, which is in the
archive. Every fixture names its authors, and Hertz keeps those names in the profile.

To update it, run this in a clone of the Open Fixture Library, then change the commit above and run `cargo test`:

```
git archive --format=zip -9 -o <hertz>/crates/hertz-fixtures/data/open-fixture-library.zip HEAD LICENSE fixtures
```
