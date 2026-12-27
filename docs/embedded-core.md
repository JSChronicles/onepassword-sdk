# Embedded service accounts

## Decision and evidence

The [official SDK catalog](https://developer.1password.com/docs/sdks/) does
not document a native Rust interface. The Go binding embeds a single
Extism module and serializes calls. See [the pinned implementation](https://github.com/1Password/onepassword-sdk-go/tree/1908ee1d1b4f9ccc30a44efde7f3f5ba1d3bb410/internal)
and the generated methods in the repository root. This ABI is internal and
can change between releases.

A local Rust probe with wasmi 2.0.6 validated and instantiated the release
module, linked all 20 function imports by signature, and called all three
exports as () -> i32. Each reached the deliberately trapping input_length
stub. This establishes interpreter compatibility at entry. Test actual
requests separately. Extism supplies the kernel and uses Wasmtime, adding
a compiler and general plugin facilities. Direct Wasmtime retains the
compiler and requires a custom host too. Choose wasmi with validation,
without WAT or memory64, for a smaller interpreter and no JIT. The tradeoff
is CPU cost and responsibility for the limited Extism ABI.

Run on Tokio's blocking facility with isolated stores, finite fuel and
bounded memory. Reuse idle sessions, including across clones. Keep HTTP
on reqwest with production host checks. Never implement authentication
or cryptography outside the official module.

## Provenance and permission

The latest stable Go tag observed was v0.5.0, commit
1908ee1d1b4f9ccc30a44efde7f3f5ba1d3bb410. The file
`internal/wasm/core.wasm` is 13,410,917 bytes with SHA-256
`63e47f361fd31c35fd702db07d957e8b43ab3efd9fd0d84b9b6afbc2c16cfc87`.
Upstream main at 8ae1c33 has different bytes.

The [repository MIT license](https://github.com/1Password/onepassword-sdk-go/blob/v0.5.0/LICENSE)
requires retaining the copyright and permission notice. See the adjacent
[upstream notice](1password-MIT.txt). The [API and SDK terms](https://1password.com/legal/api-sdk-terms-of-service)
(June 16, 2026, sections 1 and 2) defer to open source licenses for covered
code and describe limited integrated object-code distribution. API use
remains subject to those terms. No separate artifact license or complete
third-party notice inventory was found alongside the module. Confirm with
1Password that MIT covers this compiled core and that redistribution in a
Rust library is permitted, including any additional notices, before shipping
it. Keep the binary out of Git and Cargo packages. Changing its encoding
or compression would not change these obligations.
