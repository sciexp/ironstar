# datastar-pin

`datastar-pin` keeps the vendored browser file of Datastar at one release. The project's `datastar.json` pins the version and the hash of the built file, and says where the copies, the license and the pages are. `nix run .#datastar-pin -- fetch` writes the copies, `fetch latest` moves the pin first. The check `datastar-pin` needs no network. It fails when a copy is not the pinned file, when the license is gone, when the Rust crate is made for a newer release or another minor version, and when a page gives a request an option that the pinned file does not know, since Datastar ignores such a name in silence.

A project switches it on by importing `flakeModules.datastar-pin` and setting `datastar-pin.root`, the directory with its `datastar.json`, and `datastar-pin.cargoLock`.
`datastar.json` has five entries:

```json
{
  "version": "1.0.5",
  "hash": "sha256-c4DgNEt/k32ArXDt7aHChXgXMVfuR0i+GFCZFJHZEf0=",
  "copies": ["assets/datastar.js"],
  "license": "THIRD-PARTY.md",
  "pages": ["src/**/*.rs"]
}
```
