# Embedded market dashboard

The Rust binary includes the browser assets and the optional live scanner in `rust/demo`. To rebuild after changing the UI, the scanner, the rules or the calendar, use Node 24+ from this directory.

```sh
npm ci --ignore-scripts
npm test
node --test ../*.test.mjs
npm run build
cargo test --locked --test demo
```

Commit the generated assets with their sources. The installed offline demo runs without Node. The browser evaluates the simulated bars using the same rules that the scanner uses for real quotes.

The optional maintainer script `record.mjs` replaces `notes.json` using a locally running model and simulated inputs. Review the wording against the evidence before rebuilding. The replay test compares the saved observations against every alert through the full loop. It cannot check the quality of the prose.
