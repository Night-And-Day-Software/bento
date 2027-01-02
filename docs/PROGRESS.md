# Parcel progress

## Compiler baseline

- Added modules, bundled standard library functions, error propagation, fixed arrays, tuples, and editor support for imports.
- Verified the native MVP prints `35` and ran `git diff --check`.

## §18 native tests

- Implemented named and anonymous `declare test` blocks, implicit assertions in tests, and `parcel test <source.parcel>`. Each suite compiles once and runs one process per test. Production builds exclude test bodies.
- Added CLI and editor diagnostics, a [runnable suite](../examples/tests.parcel), and [testing rules](SPEC.md#18-testing).
- Passed all 87 compiler workspace tests, 7 LSP tests, formatting and Clippy checks, and both tests in the example. The MVP printed `35`. The independent model matched 522 native traces and rejected 207 invalid sequences. A production executable contained no test-only panic message.
- Discovery covers the entry file. Project-wide discovery remains open alongside package support.

## §19 Box and List

- Added [heap owners](SPEC.md#bootstrap-boxes-and-lists) to the prelude, checked their method signatures in MIR and emitted native operations for allocation, growth, indexing, borrowing, cloning and destruction. Existing user-defined Box and List records can shadow the built-ins.
- Added a [runnable example](../examples/heap.parcel), [Parcel tests](../examples/heap_tests.parcel) and compiler tests for invalid moves, conflicting loans, rejected element types, bounds failures, module imports and malformed MIR.
- Passed workspace formatting, runtime formatting, Clippy with warnings denied, 92 compiler tests and 7 LSP tests. Ran the two Parcel suites separately with 5 and 2 passes. The native MVP printed `35`. Checked documentation links and anchors, ran the new spec example and passed `git diff --check` including staged files.
- On x86-64 Linux, Valgrind found no errors or leaks running the five heap test bodies together as a native program. The independent ownership model matched 522 native traces under Valgrind and rejected 207 invalid sequences.
- Stored references and custom destructors in heap elements remain unsupported. Use an element reference for compound updates and further projections. The native layout remains private. Other targets were not tested.

## String interpolation, std.fmt and VS Code

- Added [expression interpolation and scalar formatting](SPEC.md#string-interpolation-and-formatting), escapes, positional fields, width, precision and number bases. The compiler checks formats and tracks temporary strings through MIR cleanup. Added a [native example](../examples/format.parcel) and [tests](../examples/format_tests.parcel).
- Added the [VS Code extension](../editors/vscode/README.md) with a TextMate grammar, snippets, language configuration, stdio language client and server restart. Added LSP support for native formatting imports and UTF-16 diagnostic tests.
- Passed compiler and runtime formatting, Clippy, 94 workspace tests, 8 LSP tests, the three separate Parcel suites (4 formatting, 5 heap, 2 original), and the native MVP printing `35`. Valgrind reported no leaks or errors in the combined formatting test bodies or the independent ownership model (522 matched, 207 rejected).
- Passed the grammar and isolated VS Code extension host tests. Installed the Linux x64 VSIX in a temporary profile and verified its bundled server against the local build. Checked documentation links, the spec example and staged whitespace.
- Formatting covers scalar values and literal templates. Custom formatters and dynamic templates remain open. The local package uses this machine's Nix runtime. Other platforms need a compatible language server build.

## §17 module example coverage

- Kept the simplified dotted import in [main.parcel](../examples/modules/main.parcel) and preserved the original folder, alias and selective imports in [imports.parcel](../examples/modules/imports.parcel). The CLI test checks both outputs.
- Passed the focused `shipped_programs` test, all 94 workspace tests, all 11 Parcel tests across three files, formatting and `git diff --check`. The native MVP printed `35`. The ownership model matched 522 traces and rejected 207 invalid sequences.
- No remaining issues for this test.

## Projects, packages and separate implementations

- Added the shared package resolver, application and library scaffolding, manifest editing, local path and directory registry dependencies, version locks, package imports, dev and release outputs, cleaning and recursive project tests. Editor diagnostics read the graph without writing it.
- Added field-only structs, multiple inherent blocks and explicit trait implementations. Generic blocks reuse the record parameters. Updated the counter, generics, editor and specification examples. Existing classes and value types still compile.
- Verified project creation, nested imports, registry pins, cycles, trait membership and negative cases. The README project printed `42` in both profiles. The native MVP printed `35`. All three Parcel files passed separately (2 original, 5 heap, 4 formatting). The independent ownership model matched 522 native traces and rejected 207 invalid sequences.
- The registry uses a local directory. Remote distribution, content verification and debug metadata remain open. Impls require a same-file target, matching generic parameter names and unique method names across blocks. Specialization and cross-module impls remain open.
- Passed 98 compiler workspace tests, 8 language server tests, formatting in both workspaces, compiler workspace Clippy with warnings denied, local documentation link and anchor checks, and staged whitespace checks.

## Method receiver shorthand

- Added `self`, `ref self` and `ref mut self` for the first method parameter, including trait signatures and inline methods. The parser supplies the existing Self annotation. Explicit forms remain available for named lifetimes. Updated editor completion, examples and the specification.
- Passed workspace formatting and 99 tests, 9 language server tests, all 11 Parcel tests across three separate files, local documentation links and anchors and staged whitespace checks. The MVP printed `35`. The README project printed `42` in both profiles. Ran generic, destructor, counter and trait examples. The ownership model matched 522 native traces and rejected 207 invalid accesses.
- No remaining issues identified for this shorthand.

## TypeScript editor, reusable compiler shell and static contracts

- Bundled a TypeScript client and server in the [VS Code extension](../editors/vscode/README.md). Added local import navigation, completion, declaration hover, outline, signature help, incremental diagnostics, folding, F5 configuration, watch builds and Yeoman scaffolding. The optional native server still provides full compiler diagnostics. The TypeScript index approximates scope and receiver types and covers direct file imports only.
- Added `nix develop ./nix#parcel` for repeated use of the packaged compiler. Verified the same store path across shell entries and program builds. Compiler or test fixture changes can still trigger a rebuild on the next shell entry.
- Added [std.compile](SPEC.md#compile-time-checks) and a [runnable example](../examples/compile.parcel). A leading proof with only `compile.prevent()` in its handler must pass statically. Standalone `compile.assert` reports a literal message. The first version supports constant boolean and checked integer expressions. Runtime inputs and local constant propagation remain outside this subset.
- Passed 100 compiler workspace tests, compiler Clippy with warnings denied, both Rust formatting checks and 9 native LSP tests. The packaged compiler printed `Checks passed` and the MVP printed `35`. Ran all three Parcel suites separately (2 original, 4 formatting, 5 heap). The independent ownership model matched 522 native traces and rejected 207 invalid accesses.
- Verified a clean npm install, TypeScript compilation, TextMate and IPC tests, isolated VS Code host, VSIX installation and bundled files, and Yeoman TypeScript generation in a temporary folder. Checked local documentation links, anchors and staged whitespace. Only Linux x64 was tested.

## Static proof arguments

- Retained [static preconditions](SPEC.md#compile-time-checks) that use owned integer or boolean parameters and checked them at each typed call. Constant-only proofs and standalone assertions still run at declaration time. Updated the [example](../examples/compile.parcel) and verified that the failing call stops the entire build and the passing call alone prints `5`.
- Passed formatting, 101 compiler tests, Clippy with warnings denied, 10 native LSP tests including clearing a call-site diagnostic, documentation links and staged whitespace. Tested a method with a borrowed receiver. The packaged Nix compiler printed `35` for the native MVP and passed all three Parcel suites separately (2 original, 4 formatting, 5 heap). The independent ownership model matched 522 native traces and rejected 207 invalid accesses.
- Referenced arguments must be constant expressions. Propagating local constants or reasoning about runtime values remains open.

## Hybrid proof checking

- Changed [compile.prevent](SPEC.md#compile-time-checks) to reject known failures, skip proven preconditions and panic on failed runtime checks. Calls share function bodies with the same unresolved conditions. Each argument runs once. Simple immutable integer and boolean expressions can supply static arguments. Ordinary handlers and strict compile.assert checks retain their behavior.
- Updated the [example](../examples/compile.parcel), editor hover text and LSP diagnostics test. Added native tests for mixed proofs, short-circuiting, early returns, side effects and runtime failures. A MIR test counts branches at each target and checks reuse.
- Passed formatting, compiler Clippy with warnings denied, 105 workspace tests, 10 native LSP tests, TypeScript and TextMate tests, VSIX packaging, local links, spec examples and whitespace checks. Ran recursive calls and a method moving an owned record. The Nix package printed `35` for the MVP, rejected a literal zero and panicked on a dynamically computed zero. All three Parcel suites passed separately (2 original, 4 formatting, 5 heap). The ownership model matched 522 traces and rejected 207 invalid accesses.
- Static evaluation is limited to the documented integer and boolean subset. Mutable inputs, function results, floating-point checks and postconditions use runtime checks. Distinct sets of unresolved preconditions can increase generated code size.

## Compiler layout, C imports and Parcel output

- Consolidated ten compiler packages into one Rust package with a library, CLI and integration tests. Moved the editor and its separate native language server under `editor/` (now `editors/vscode/`). Grouped the prelude, standard modules and runtime in `libraries/std` (now `std/`). Updated Cargo, Nix, editor tooling and documentation paths.
- Kept `declare` and added [arrow returns and public declarations](SPEC.md#7-functions). Added [C imports](SPEC.md#20-ffi), grouped declarations, lexical unsafe blocks, static C strings, scalar ABI lowering and repeatable library flags. Tests cover rejected calls, return widths, module imports and a separately compiled C archive.
- Rewrote integer, boolean and Unicode character output in [Parcel](../std/io.parcel). Native code still handles heap and string operations, floating-point output, formatting, numeric helpers, panic and tracing. C imports currently exclude variadics, callbacks, general raw memory operations and aggregates. Only x86-64 Linux was exercised.
- Verified the staged tree separately from local proof experiments. An unstaged module example calls a proof requiring 42 with 24 and fails the shipped-program test as expected. Existing local README and arithmetic edits also have whitespace warnings. The staged diff passed whitespace checks.
- Passed compiler and runtime formatting, Clippy with warnings denied, 107 compiler tests including native cleanup, 10 language server tests and the editor TypeScript, grammar and IPC checks. The three individual Parcel suites passed 2, 5 and 4 tests. The independent ownership model matched 522 native traces and rejected 207 invalid sequences. Verified 112 local links and anchors. Both Nix packages built before the final parser lint cleanup. The packaged compiler printed `35` and `Hello from Parcel`.

## Typed raw pointers and Parcel runtime

- Added [raw pointers](SPEC.md#raw-pointers) to numeric scalars, typed loads and stores, element offsets, address casts and FFI signatures. HIR requires lexical unsafe blocks. MIR verifies operand types and write permissions. Added a [native example](../examples/pointers.parcel), editor entries and tests for invalid accesses, signed loads and element strides.
- Ported the remaining production [runtime](SPEC.md#runtime) to Parcel, including heap growth, deep copies, cleanup, strings, panic, formatting, checked wide arithmetic and decimal conversion. Removed the Rust build script and runtime object. The bootstrap compiler and test-only allocation observer remain Rust. Native programs still use host C functions. The compiler currently rebuilds the embedded runtime with each program.
- Tested the staged tree separately from the local module proof experiment. All 111 compiler tests passed including native cleanup and invalid programs. The MVP printed `35`, the pointer example printed `42` and the C example printed `Hello from Parcel`. Ran the original, heap and formatting suites separately with 2, 5 and 4 passes. Valgrind checked all suite bodies, the pointer example and the ownership model with no reported leaks or errors. The model matched 522 native traces and rejected 207 invalid sequences.
- Compared 2,680 finite decimal formatting cases with libc, including subnormal values, ties and 64-digit precision. A further 2,144 public formatting cases matched in each of debug and release. Native symbol inspection found no Rust dependency in the formatting example.
- Only x86-64 Linux was exercised. Pointer alignment, validity, bounds and lifetime remain caller responsibilities. Pointer elements exclude aggregates, owners, references and nested pointers. The staged diff passed whitespace checks. The existing local README and arithmetic edits have whitespace warnings.
- Passed Cargo and trace fixture formatting, Clippy with warnings denied, 10 language server tests, TypeScript, grammar and IPC checks, and 120 documentation links and anchors. Compared 300 additional wide integer results with arbitrary-precision integer calculations in both profiles. Both Nix packages built. The packaged compiler passed the MVP, release pointer example, heap example and four formatting tests.

## C interoperability, list slices, iterators and closures

- Extended [raw pointers and FFI](SPEC.md#20-ffi) to two levels of indirection, narrow C integers, scalar callbacks, typed variadic calls and flat public records by value. The [output parameter example](../examples/ffi_out.parcel) uses strtol. A separately compiled archive tests mixed-width records and callbacks. Variadic and record calls use the host C compiler for promotions and layout.
- Added [shared and exclusive list views](SPEC.md#slices-and-iterators), iterators with next and for loops, and [typed expression closures](SPEC.md#local-closures) that capture by value. Added [native suites](../examples/view_tests.parcel) and rejection tests for invalid loans, moves, bounds, signatures and unsafe operations.
- Tested a clean export of the staged tree to keep the existing local proof experiment separate. All 115 workspace tests passed, including native cleanup. The four Parcel files passed separately with 2 original, 5 heap, 4 formatting and 4 view tests. The MVP printed 35. Ran all three new spec examples. Valgrind reported no errors or leaks for the C output parameter example, an owned-string view and closure program, and the independent sequence model (522 native traces matched, 207 invalid accesses rejected).
- Only x86-64 Linux was exercised. Variadic calls require a declared call shape. The bridge needs GNU-compatible C and relocatable linking. Callback addresses are untyped integers. Pointer validity, matching signatures and allocation lifetimes remain caller responsibilities. Pointers to records, deeper indirection, packed and nested C aggregates, array slices, mutable captures and erased closure types remain open.
- Passed workspace formatting, Clippy with warnings denied, 10 language server tests, 82 local links and anchors in the spec and progress log, and staged whitespace checks. The unstaged README and arithmetic example still have pre-existing whitespace warnings.

## Fixed array slices and iterators

- Extended [std.slice](SPEC.md#slices-and-iterators) to fixed arrays. The compiler specializes the library helpers for the array length and element type. Views borrow the flattened array slots and use checked indexing. No intermediate list is allocated.
- Added [native tests](../examples/view_tests.parcel) for empty and nonempty ranges, exhaustion, early exit, mutation and owned strings. Compiler tests cover nested arrays, partial moves, conflicting loans through derived cursors and invalid bounds on lists and arrays.
- Passed all 116 workspace tests including native cleanup, formatting and the updated spec example. Valgrind found no errors or leaks in an owned-string replacement and iteration program.
- Passed Clippy with warnings denied, all four Parcel suites separately (2, 5, 4 and 7 tests), 85 documentation links and anchors, and staged whitespace checks. The native MVP printed `35`. The ownership model matched 522 native traces and rejected 207 invalid sequences.
- Array view and iterator types are inferred and retain the array length. A length-independent slice ABI and iteration by mutable reference remain open.

## Mutable iterators

- Added [mutable iteration](SPEC.md#slices-and-iterators) over lists, arrays and exclusive ranges. The compiler lowers each iteration to a cursor advance and a checked mutable reborrow. Named cursors resume after an early exit.
- Extended the [view suite](../examples/view_tests.parcel) with in-place updates, empty ranges, string replacement, continue, break and exhaustion. Added compiler checks for conflicting access, escaping references, shared arguments and invalid cursor positions.
- Ran all four Parcel suites separately (2 original, 5 heap, 4 formatting and 10 view tests), the new spec example and the native MVP (35). Valgrind reported no errors or leaks for list and array string replacement or the independent ownership model (522 traces matched, 207 rejected).
- Mutable cursors use advance and current. A reference-bearing Option and a length-independent array slice ABI remain open.
- Passed all 117 workspace tests including native cleanup, workspace formatting, Clippy with warnings denied, 87 local links and anchors, and staged whitespace checks.

## Mutable closure captures

- Added [mutable closures](SPEC.md#local-closures) with expression and block bodies. A var closure gets an exclusive receiver. Unlisted captures keep their value semantics. Explicit shared and exclusive captures use ordinary reference fields and lifetime checks.
- Added [native closure tests](../examples/closure_tests.parcel) for persistent state, shared and mutable borrows, indexed updates across branches and loops, owned lists, void calls and string replacement. Added compiler rejection cases for moves, conflicting loans, invalid capture lists and immutable writes.
- Nested closure declarations and erased function types remain unsupported.
- Passed 118 workspace tests including native cleanup, formatting, Clippy with warnings denied, 90 local links and anchors, and staged whitespace checks. Ran the new spec example, the native MVP (35) and all five Parcel suites separately (2 original, 5 heap, 4 formatting, 10 view and 6 closure tests).
- Valgrind found no errors or leaks in the captured list and borrowed string program or the independent ownership model (522 native traces matched, 207 invalid sequences rejected).

## First-class functions and nested closures

- Added [function values](SPEC.md#function-values) for named Parcel functions and shared closures. Each signature dispatches through a private enum with inline environments. Nested declarations lift inside out so captures follow lexical scope.
- Added [native tests](../examples/function_tests.parcel) for runtime selection, higher-order calls, returned nested closures, shadowing, mutable reborrows, owned strings, multiple arguments and void results. CLI tests cover mismatched signatures, arity, moved values, invalid captures and conflicting borrows.
- Passed formatting, Clippy with warnings denied, 93 local links and anchors, staged whitespace checks, 119 workspace tests, all six Parcel suites separately (34 tests), the new §7 example and the §27 MVP (35). The independent ownership model matched 522 native traces and rejected 207 invalid sequences.
- Function values require owned inputs and owned or void results. Mutable and borrowed closures remain local. Recursive inline environments and captures with custom destructors remain unsupported.

## First-class mutable closures

- Added `fn mut` to §7 and the compiler. Calls borrow the inline environment exclusively. Named functions and shared closures can also initialize mutable function values.
- Extended the function suite with independent returned counters, higher-order calls, reassignment and moving an owned string environment. CLI tests reject immutable calls, overlapping loans, borrowed captures, signature mismatches and use after move.
- Passed formatting, Clippy with warnings denied, 119 workspace tests, all six Parcel suites separately (37 tests), the §7 counter example, 93 documentation links and anchors, and whitespace checks. The native MVP printed 35. The ownership model matched 522 traces and rejected 207 invalid sequences. Valgrind reported no errors or leaks for a returned, moved and replaced string environment.
- Borrowed captures, custom destructors in captures and recursive inline environments remain unsupported for both function types. Owned callable parameters require a mutable local binding to invoke an exclusive receiver.

## §19 Files and paths

- Added [std.fs and std.path](SPEC.md#files-and-paths) in Parcel with private compiler support for borrowing string bytes and adopting validated allocations. Added a [read example](../examples/files.parcel), [path and error tests](../examples/files_tests.parcel) and native integration tests for temporary directories, file operations, invalid text, ownership and private helpers.
- Passed formatting, Clippy with warnings denied, 122 workspace tests, all seven Parcel suites separately (40 tests), the §19 snippet, spec links and anchors, and staged whitespace checks. The MVP printed 35. Valgrind found no errors or leaks in the filesystem exercise or the ownership model (522 traces matched, 207 invalid sequences rejected).
- Verified on x86-64 Linux. Paths use POSIX rules. Reads require NUL-free UTF-8. Binary streams, directory listing and Windows support remain open.

## §19 Maps, sets and system APIs

- Added [Map and Set](SPEC.md#maps-and-sets) backed by lists, with owned insertion, borrowed queries, replacement, removal and cleanup. Added [environment, process and time APIs](SPEC.md#system-apis) and shared UTF-8 validation with file reads.
- Passed workspace formatting, Clippy with warnings denied, 125 Rust tests and nine separate Parcel suites (47 tests). The §19 example printed 42 and the native MVP printed 35. The ownership model matched 522 native traces under Valgrind with no errors or leaks and rejected 207 invalid sequences. Checked local links and staged whitespace.
- Lookups are linear. Hash indexing and iteration remain open. System support targets Linux LP64 with glibc. Child output capture and distinguishing exec failure from exit status 127 remain open.

## §19 Indexed collections and native host support

- Added chained hash buckets, resizing, collision-safe removal, key and value iterators, owned entries and mutable value iteration to [Map and Set](SPEC.md#maps-and-sets). Added a [benchmark](../examples/collections_bench.parcel), growth and collision tests, signed zero and wide integer cases, and diagnostics for mutation during iteration.
- Added a [host adapter](../std/runtime/host.c) for clocks, processes, environment variables and UTF-8 filesystem paths on POSIX and Windows. Updated Apple C symbol handling, checked x86-64 ELF, Mach-O and COFF generation, and added [native smoke tests](../.github/workflows/native.yml) for Linux, macOS and Windows.
- On Linux x86-64, formatting, Clippy with warnings denied, 128 Rust tests, all nine separate Parcel suites (50 tests), both collection snippets and whitespace checks passed. The native MVP printed 35. Valgrind found no errors or leaks across seven collection tests and the ownership model (522 traces matched, 207 rejected). The release benchmark took 8, 9 and 27 ms for 100,000 paired lookups at 1,000, 10,000 and 100,000 entries per collection on this machine.
- MinGW-w64 compiled the Windows adapter and linked the collection test executable. All seven Windows collection tests passed under Wine. A temporary Windows-targeting compiler build also ran the collection, file and system test bodies as three standalone Windows programs under Wine. Checked 115 documentation links and anchors. Native Windows and macOS execution remains unverified locally. The CLI targets the current host and requires a GCC-compatible driver. MSVC, special UNC root handling, custom key hashing and randomized collision resistance remain open.

## §19 Networking and §24 CLI tooling

- Added [blocking sockets and DNS](SPEC.md#networking) with TCP listeners and streams, UDP datagrams, host lookup, UTF-8 checks and automatic close. The compiler rejects socket clones, including nested owners. Added [loopback tests](../examples/net_tests.parcel) to the native smoke workflow.
- Implemented [CLI tooling](SPEC.md#24-packages-and-cli) for formatting and checking files or packages, generating HTML from declarations and comments, inspecting AST, HIR, MIR and Cranelift IR, and timing repeated native program runs. Added [CLI and ownership tests](../tests/tooling_net.rs).
- On x86-64 Linux, workspace formatting, Clippy with warnings denied, 132 Rust tests, ten separate Parcel suites (55 tests), the networking snippet, documentation links and whitespace checks passed. The native MVP printed 35. Rechecked formatting on temporary copies of 31 examples and ran the release collection benchmark twice. The ownership model matched 522 native traces and rejected 207 invalid sequences. Valgrind found no memory errors or leaks in the model or five combined socket tests, and only inherited descriptors remained open.
- MinGW-w64 compiled the socket adapter. Native Windows and macOS runs remain unverified locally. Socket I/O is blocking and text-only. Timeouts, binary payloads and UDP sender addresses remain open. Formatting preserves statement layout, documentation covers one module, and benchmark timings include process startup.

## §19 Binary I/O and byte buffers

- Added [byte buffers](SPEC.md#byte-buffers-and-binary-io) using List<u8> and existing borrowed slices, checked UTF-8 conversion, unsigned 16/32/64-bit endian helpers, binary file operations and length-aware TCP and UDP. Added [native tests](../examples/bytes_tests.parcel) to the smoke workflow and a compiler diagnostic test for writes during a live slice borrow.
- On Linux x86-64, workspace formatting, Clippy with warnings denied, 133 Rust tests, 59 Parcel tests in 11 separate suites, the spec snippet and whitespace checks passed. The MVP printed 35. The ownership model matched 522 native traces and rejected 207 invalid sequences.
- Binary writes copy list storage into temporary native buffers. Sockets remain blocking. Native macOS and Windows runs remain unverified locally.

## §19 Socket timeouts, partial reads and datagram senders

- Added [networking APIs](SPEC.md#networking) for per-call read and write timeouts, timed listener acceptance, partial TCP byte reads with explicit EOF, and UDP datagrams with numeric sender addresses and ports. Expanded [loopback tests](../examples/net_tests.parcel) to cover timeouts, replies, short reads and EOF.
- On Linux x86-64, formatting, Clippy with warnings denied, 133 Rust tests, all 62 Parcel tests across 11 separate suites, the networking snippet, a binary echo variant and whitespace checks passed. The MVP printed 35. The ownership model matched 522 native traces and rejected 207 invalid sequences. Valgrind found no errors or leaks across eight combined network tests and only inherited descriptors remained open.
- MinGW-w64 compiled the adapter. Native Windows and macOS execution remains unverified locally. DNS and connection establishment still use system defaults. A timeout on one socket call does not impose an overall transfer deadline.

## §19 JSON parsing and serialization

- Added [std.json](SPEC.md#json) in Parcel with owned recursive values, strict parsing, compact serialization, checked signed integer conversion, lossless number text, Unicode escape decoding and ordered object members. Added [native tests](../examples/json_tests.parcel) to CI and a compiler test for reuse after insertion.
- On Linux x86-64, formatting, Clippy with warnings denied, 134 Rust tests, 70 Parcel tests in 12 separate suites, the spec example and whitespace checks passed. The MVP printed 35. The ownership model matched 522 traces and rejected 207 invalid sequences. Valgrind found no leaks or errors across eight combined JSON tests. A Python comparison matched 500 generated values with both ASCII escapes and literal Unicode.
- The parser buffers the document and accepts up to 128 nested containers. Lookups copy owned values. Automatic record mapping and streaming remain open. Native macOS and Windows runs were not performed locally.

## §24 Incremental builds and source debugging

- Added [incremental builds and DWARF debugging](SPEC.md#24-packages-and-cli). Build and package run check the loaded source graph and executable, then skip semantic analysis and linking on a fresh build. Edited programs reuse native functions through Cranelift. Added profile debug settings, `-g`, `-v`, `--no-incremental`, package cache cleanup and [CLI regression tests](../tests/incremental.rs).
- On Linux x86-64, GDB stopped at `mvp.parcel:3` in `add` and showed the caller. The program printed 35. Editing an imported arithmetic function changed the result from 5 to 6, compiled one function and reused 68. GDB stopped in the edited module. The resulting executable matched the uncached build byte for byte.
- Passed workspace formatting, Clippy with warnings denied, all 135 Rust tests, 10 LSP tests and 70 Parcel tests across 12 separate suites. The ownership model matched 522 native traces and rejected 207 invalid sequences. Checked the new documentation links and staged whitespace.
- Source loading and parsing still run on cache hits. Edits repeat semantic analysis. Explicit native library flags bypass caching. Local variable inspection, eviction and native macOS and Windows verification remain open.

## §26 Lexer in Parcel

- Added the [Parcel lexer](../compiler/syntax/lexer.parcel), a [token dumper](../compiler/drivers/main.parcel), [native tests](../compiler/tests/lexer_tests.parcel) and [Rust comparison tests](../tests/bootstrap_lexer.rs). Added both test commands to native CI.
- On Linux x86-64, token kinds and byte spans matched Logos across 66 Parcel files in the examples, std and compiler directories plus focused valid and malformed inputs. Passed formatting, Clippy with warnings denied, 136 workspace tests and 73 Parcel tests in 13 separate suites. The native MVP printed 35. The ownership model matched 522 traces and rejected 207 invalid sequences.
- The compiler still uses Logos. The standalone lexer accepts NUL-free UTF-8 strings and leaves literal decoding to a future Parcel parser. Native macOS and Windows execution remains unverified locally.

## §26 Parser in Parcel

- Added a [recursive descent parser](../compiler/syntax/parser.parcel) using the Parcel lexer, a [tree dumper](../compiler/drivers/parse.parcel), [native tests](../compiler/tests/parser_tests.parcel) and a [comparison with Rust](../tests/bootstrap_parser.rs). Added both suites to native CI and documented the [postorder tree](SPEC.md#standalone-parser).
- On Linux x86-64 both parsers accepted all 69 files under examples, std and compiler and rejected 17 malformed inputs. Checked subtree boundaries, precedence, interpolation diagnostics and EOF spans. The standalone parser also handled 633 truncated inputs without crashing.
- Passed workspace formatting, Clippy with warnings denied, 137 Rust tests and 77 Parcel tests across 14 separate suites. The MVP printed 35. The independent ownership model matched 522 traces and rejected 207 invalid sequences. Checked the documented dumper command, links and staged whitespace.
- The Rust compiler still uses Chumsky. The standalone parser keeps source spans for literal spellings and modifiers. Lowering to the compiler AST, complete grammar equivalence and native macOS and Windows verification remain open.

## §26 AST lowering, name resolution and type checking in Parcel

- Added [AST lowering](../compiler/syntax/ast.parcel), [semantic analysis](../compiler/semantic/semantic.parcel), a [driver](../compiler/drivers/check.parcel) and [usage notes](SPEC.md#standalone-semantic-analysis). Distinguished record declarations and mutable borrows in the parser. Added native and Rust comparison tests to CI.
- On Linux x86-64, verified AST structure across 73 files. The standalone checker and Rust agreed on 11 shipped examples, seven additional valid programs and 29 invalid inputs. Native tests inspected operand order, declaration links, inferred types and UTF-8 diagnostics.
- Passed formatting, Clippy with warnings denied, 138 workspace tests and 81 Parcel tests across 15 separate suites. Both documented driver modes ran. The MVP printed 35. The ownership model matched 522 traces and rejected 207 invalid sequences. Checked documentation links and staged whitespace.
- The checker is standalone and single-module. General imports, user generics, traits, closures, FFI, wider library support, ownership analysis and backend integration remain open. macOS and Windows were not run locally.

## §26 MIR lowering and ownership in Parcel

- Added [MIR lowering](../compiler/mir/mir.parcel), [ownership checks](../compiler/mir/ownership.parcel) and a [driver mode](SPEC.md#standalone-mir-and-ownership). The graph preserves declaration links, projections, evaluation order and control flow. The checker follows moves, restoration and live loans across branches and loop back edges. Fixed shared reference rebinding in the semantic pass.
- Added [native graph and diagnostic tests](../compiler/tests/mir_tests.parcel) to CI, extended the [Rust comparison](../tests/bootstrap_semantic.rs) and added an optional standalone driver to the [independent sequence model](../tests/ownership_sequences.py).
- Linux x86-64 checks passed for workspace formatting, 138 Rust tests, 84 Parcel tests in 16 separate suites and the native MVP (35). The standalone checker agreed with the model on 522 accepted and 207 rejected sequences. The native output matched all 522 valid traces. Checked new documentation links and staged whitespace.
- Named lifetime bounds, precise propagation of borrowed aggregate fields, full destruction on early exits and backend integration remain open. Reference-returning calls conservatively retain all borrowed arguments. macOS and Windows were not run locally.

## §26 Named lifetime bounds and borrowed fields in Parcel

- Preserved lifetime names and bounds in the parser and AST. Added [signature analysis](../compiler/mir/lifetime.parcel) for directed, transitive outlives checks and positional lifetime substitution. The [ownership checker](../compiler/mir/ownership.parcel) follows nested field origins through calls, transfers, clones and overwrites. See [standalone MIR](SPEC.md#standalone-mir-and-ownership).
- Added [native tests](../compiler/tests/mir_tests.parcel) and [Rust comparisons](../tests/bootstrap_semantic.rs) for shortening, mismatched returns, undeclared bounds, independent nested loans and record replacement.
- Linux x86-64 checks passed for formatting, 138 Rust workspace tests, 87 Parcel tests across 16 suites, the native MVP (35), documentation links and whitespace. Both checkers agreed with the sequence model on 522 valid and 207 invalid cases. Native output matched all valid traces.
- Whole-record references remain conservative. Generic containers with borrowed elements, full receiver lifetime inference, executable cleanup and native backend integration remain open. macOS and Windows were not run locally.

## §26 Borrowed generic containers in Parcel

- Added [container type handling](../compiler/semantic/container.parcel), type parameter inference for simple functions and records, and [standalone borrowed payloads](SPEC.md#borrowed-containers-in-the-standalone-checker) in Option, Result, Box and List. MIR now distinguishes match arms and propagation paths. Ownership tracks loans through extraction, forwarding, replacement and clearing.
- Extended the [Rust comparison](../tests/bootstrap_semantic.rs) with the heap example, element borrows and generic views. Added [Parcel tests](../compiler/tests/mir_tests.parcel) for nested payloads, local escapes, named lifetimes, access modes and surviving aliases. Verified the documented example and its rejected variant.
- Linux x86-64 checks passed for workspace formatting, 138 Rust tests, 92 Parcel tests across 16 suites, the native MVP (35), links and whitespace. Both checkers matched 522 valid and 207 invalid model sequences. Native output matched all valid traces.
- Stored references inside heap and enum payloads are a standalone extension. The Rust backend retains its existing restrictions. List loans remain conservative across individual replacements and pops. Full generic specialization, trait bounds and native execution of the extension remain open. macOS and Windows were not run locally.

## §26 Generic specialization and trait bounds in Parcel

- Added [nominal trait checks](../compiler/semantic/traits.parcel), [type inference](../compiler/semantic/container.parcel) for nested applications, arrays and tuples, and [cached specialization](../compiler/semantic/semantic.parcel) for functions, records, classes, enums and methods. Recursive calls share an instance. MIR checks moves and receiver loans against the concrete types. See [standalone specialization](SPEC.md#standalone-specialization-and-trait-bounds).
- Added [declaration-link tests](../compiler/tests/semantic_tests.parcel) and [comparisons with Rust](../tests/bootstrap_semantic.rs) covering the shipped generics example, nested inference, explicit arguments, recursive calls, trait implementations, bounds, enum ownership and borrowed method results. Verified that unbounded expansion produces a diagnostic.
- Linux x86-64 checks passed for workspace formatting, 138 Rust tests, 94 Parcel tests across 16 suites, the native MVP (35), documentation links and whitespace. Both checkers agreed with 522 valid and 207 invalid sequences. Native output matched all valid traces.
- The standalone pipeline still checks one module at a time and ends at MIR. Native generation and cross-module specialization remain in Rust. macOS and Windows were not run locally.

## §26 Bootstrap folder layout

- Grouped the [bootstrap sources](../compiler/) into syntax, semantic analysis, MIR, drivers and tests. Updated imports, CI, comparison tests, ownership model help and [documented commands](SPEC.md#26-self-hosting).
- On Linux x86-64, formatting, 138 Rust tests, 94 Parcel tests across 16 suites and whitespace checks passed. Verified all documented bootstrap paths and confirmed that only imports changed inside the moved files. The native MVP printed 35. The ownership model matched 522 valid traces and rejected 207 invalid sequences.
- No layout work remains. macOS and Windows were not run locally.

## §26 Module resolution in Parcel

- Added [file-based module resolution](SPEC.md#standalone-module-resolution) to the standalone semantic and MIR driver. The [loader](../compiler/semantic/modules.parcel) resolves local files, sorted folders, aliases and selective imports. It keeps file-local scopes and source spans, shares dependencies and links imported declarations before specialization.
- Added filesystem primitives and [Rust comparison cases](../tests/bootstrap_semantic.rs) for both shipped module programs, shared dependencies, generic calls, records, visibility, missing modules, cycles, ambiguous exports and duplicate bindings.
- On Linux x86-64, workspace formatting, 138 Rust tests, 94 Parcel tests in 16 separate suites and the native MVP (35) passed. The ownership model matched 522 native traces and rejected 207 invalid sequences. Checked the documented driver examples, local links and whitespace.
- Package resolution, full bundled library support and compile-time proof evaluation remain in Rust. Windows path normalization does not resolve junctions. macOS and Windows were not tested locally.

## §26 Self-hosting roadmap

- Added the [self-hosting roadmap](SELF_HOSTING.md) and linked it from [§26](SPEC.md#26-self-hosting). Local module resolution is complete. Checking the compiler's own source tree is the next milestone.
- Verified links, section references, formatting and whitespace. On Linux x86-64, 138 workspace tests and 94 Parcel tests in 16 separate suites passed. The native MVP printed 35.
- The remaining steps are proposed work. No compiler behavior changed.

## §26 Closures and function values in Parcel

- Implemented [roadmap step 2](SPEC.md#standalone-closures-and-function-values) through checked MIR. Capture slots link nested receivers to their sources. Construction copies, moves or borrows each source. Separate body entries check captured state and prevent moves out of a receiver.
- Added callable signature checking, named and imported function values, contextual conversions, a dispatch table and shared or exclusive calls. The [checker driver](../compiler/drivers/check.parcel) exposes targets with `PARCEL_DISPATCH=1`. Converted environments reject borrowed fields, custom destructors and recursive inline layouts.
- On Linux x86-64, formatting, 138 workspace tests and 99 Parcel tests across 16 separate suites passed. The [comparison suite](../tests/bootstrap_semantic.rs) checks both shipped suites and accepted and rejected programs against Rust. The independent model matched 522 native traces and both checkers rejected 207 invalid sequences. The native MVP printed 35. Checked local documentation links, dispatch output and whitespace.
- Local closures returning references conservatively retain their receiver and borrowed inputs. A generic function containing `const f = (y:T):T => y` specialized successfully in Parcel while Rust reported an unknown type T. Native dispatch and code generation still use Rust. All three drivers and four bootstrap suites stop at the unsupported `std.bytes` import when checked by the standalone frontend. Step 3 covers FFI, pointers and unsafe blocks. Bundled library integration follows in step 4. macOS and Windows were not run locally.

## §26 FFI, pointers and unsafe blocks in Parcel

- Implemented [step 3](SPEC.md#standalone-ffi-and-raw-pointers) through checked MIR. Grouped and standalone imports retain their C symbols. The [Parcel checker](../compiler/semantic/semantic.parcel) validates scalar and flat record signatures, variadic counts, callbacks, two pointer levels and lexical unsafe scopes. Field visibility now comes from the parser for both in-memory and imported modules.
- Added distinct MIR operations for foreign calls, callbacks, C strings, casts, offsets, loads and stores. Ordinary move and loan analysis runs inside unsafe blocks. The [driver](../compiler/drivers/check.parcel) lists original symbols and signatures with `PARCEL_FFI=1`.
- Linux x86-64 verification passed in the Nix development shell. Ran formatting, 138 workspace tests including [Rust comparisons](../tests/bootstrap_semantic.rs), 104 Parcel tests across 16 separate suites, the native MVP (35), local documentation link checks and whitespace checks. The independent ownership model matched 522 native traces and both checkers rejected 207 invalid sequences.
- Standalone checking of all three drivers and four bootstrap suites still stops at the `std.bytes` import. Step 4 covers bundled standard library integration. C wrappers, native emission and linking still use Rust. Raw pointer validity remains the caller's responsibility. Both lexers can treat unmatched braces in separate C literals on one line as a single string. macOS and Windows were not tested locally.

## §26 Standard library integration in Parcel

- Implemented [step 4](SPEC.md#standalone-standard-library-integration). The file loader checks twelve bundled modules from source, including the compiler's byte, environment, filesystem and path dependencies. Private helpers retain their own spans. Only designated modules receive native string intrinsics. Verified default lookup from both repository and workspace roots and an explicit `PARCEL_STDLIB` from outside the checkout.
- Fixed local receiver shadowing, non-fallthrough loops, borrowed enum matches and spurious loan propagation through scalar copies, string clones and interpolation. Added [Rust comparisons](../tests/bootstrap_semantic.rs) for the drivers, bootstrap suites, shipped examples, module visibility, aliases, invalid helper bodies and ownership failures.
- On Linux x86-64, the Parcel-written checker accepted all 18 bootstrap source files individually through MIR. Formatting, 138 workspace tests, 107 Parcel tests across 16 separate suites, documentation links and whitespace passed in the Nix development workflow. The native MVP printed 35. The independent model matched 522 native traces and both checkers rejected 207 invalid sequences.
- Rust still builds the checker and generates native executables. Package resolution, collections, formatting, JSON and slice modules remain outside this standalone integration. Step 5 adds destructors and automatic cleanup. macOS and Windows were not tested locally.

## Step 4.5 — Parcel migration

- Started feature/parcel-identity from remote main eef013e. Reconfirmed 138 Rust tests, 107 native tests in 16 suites, 522 matching ownership traces, 207 rejected sequences, exact MVP output and all 18 standalone MIR checks before migration.
- Migrated the workspace, runtime symbols, manifests, tooling, editor, scripts and CI. Retained the original short source extension at that stage for import compatibility (later replaced by `.parcel`) and preserved the external repository URL. See [selection notes](NAME.md).
- From the repository root run `nix develop ./nix`, then run `cargo fmt --all -- --check`, `cargo build --locked`, `cargo test --workspace` and `bash tools/bootstrap/verify.sh`. The shell now provides Python for the model.
- Linux x86-64 clean build and formatting passed. The shipped_programs regression caught an obsolete byte count for the new 13-byte greeting. Corrected the example and reran that case and all 138 Rust tests, including native destruction traces and frontend comparisons. All passed.
- The verification script passed 107 tests across 16 suites, exact MVP stdout, 522 matching traces, 207 invalid sequences and 18 source checks. npm test and 10 Rust LSP tests passed. Reviewed workflow paths, links, anchors, whitespace and residual names. Hosted CI, macOS and Windows remain unverified.
- Next, preserve class identity in AST lowering and validate private drop methods before generating guarded cleanup edges in step 5. Rust still generates all native code.

## Step 5 — guarded cleanup, in progress

- Branch feature/bootstrap-cleanup starts at 335588c, the verified remote main and feature/parcel-identity tip. Retained the unstaged proof edit under examples/test.parcel and left hi/ alone.
- Preserved class identity, collected destructor methods, checked receivers, field ownership and explicit calls, and rejected partial moves directly from classes with custom cleanup. The driver and in-memory checker now run a cleanup pass after ownership verification. Existing control-flow edges enter guarded replacement, scope and return cleanup. Added Reserve for empty storage and DropTemp for discarded expression results.
- The MIR suite now finds Entry independently of appended cleanup rows. Its original move assertions still run. The independent Python model checks overwrite and scope order and explores break, continue, loop back edges and early returns.
- Before Reserve and DropTemp, 138 Rust tests, 110 native tests across 16 suites, the exact native MVP, 522 matching sequences, 207 rejections and 18 standalone source checks passed. With those operations the focused MIR suite passed 23 tests. The loop model passed on the earlier guarded graph.
- Next, implement typed projection cleanup for nested aggregates, active enum payloads and closure environments. Check partial initialization at joins, nested destructor boundaries, temporary operands and error transfers. Compare exact cleanup traces with Rust and verify the graph independently before merging. The guards currently describe intended liveness semantics. No runtime execution of this graph or self-compilation has been demonstrated. Steps 6–10 remain open.

### Step 5 checkpoint after 878a435

- On feature/bootstrap-cleanup added typed, one-level destruction plans for record fields, active enum payloads, arrays, tuples, closures, containers and strings. The checker exposes static plans with PARCEL_CLEANUP. The new [path comparison](../tests/cleanup_paths.py) replayed move, reassignment, early return and normal exit against native destructor output. Both paths matched. The existing class fixture emitted second, group, nested, local, result, loop, loop, first and third in order.
- Linux checks passed with 138 Rust tests, 112 native tests in 16 suites, 522 matched traces, 207 rejections, exact MVP output and 19 bootstrap files. After adding array and tuple handling, the focused MIR suite passed 25 tests and the rebuilt checker accepted the changed plan, suite and driver. Local links and whitespace passed.
- Still unmerged. The plan query needs independent path evidence for nested moves, conditional field initialization, closure captures, dynamic tags and propagation. Start by testing a field assignment into a reserved record against both checkers. The standalone semantic checker currently tracks initialization per binding. The static plan listing omits dynamic tags. No independent native backend exists yet.

### Step 5 checkpoint after a0c310c

- Fixed the confirmed field-initialization mismatch for direct named record fields. Track writes by declaration and field, intersect continuing branch and match paths, and restore incoming state after loops and proof handlers. Added accepted and rejected tests and four Rust comparisons.
- Linux Nix verification passed formatting, 138 Rust tests including cleanup traces, 114 native tests across 16 suites, exact MVP stdout, 522 matching sequences and 207 rejections. The first new comparison expected Rust to say uninitialized on a one-sided join. Rust instead reports a dead slot. After correcting that expectation the comparison passed separately, as did the two destructor traces. Checked all 19 sources individually with the updated checker, documentation links and whitespace.
- Still on feature/bootstrap-cleanup. Next, extend the direct-field state to nested projections and test whole versus partial writes across opposite branch arms. Add projection-sensitive trace verification, propagation and closure environment coverage. Steps 6–10 remain unstarted. Do not merge this checkpoint as a completed milestone.

### Step 5 — guarded cleanup through MIR

- On feature/bootstrap-cleanup after 9c50365, added nested initialization and subtree joins, nested destructor boundaries, explicit match-payload lifetimes, projection dumps and capture tests. The Python trace comparison now follows projected moves and replacement, and both edges of error propagation. It compares destructor order with native execution.
- Linux x86-64 under nix develop ./nix passed cargo fmt --all -- --check, cargo test --workspace (138), bash tools/bootstrap/verify.sh (118 tests across 16 separate suites, exact MVP stdout, 522 matching sequences, 207 rejections, cleanup comparisons and 19 source checks), local links and whitespace.
- This evidence covers the tested paths at MIR level. Dynamic destruction plans require runtime selectors. The Rust compiler still executes native traces. Native lowering must implement guard state and payload selection and repeat the comparisons. macOS and Windows remain unverified.
- Next, expose host Cranelift 0.121.2 through an isolated C ABI on feature/bootstrap-cranelift-bridge.

## Step 6 — host object bridge

- feature/bootstrap-cranelift-bridge starts at verified main 2441eb2. Added a standalone cdylib crate, C header, Parcel FFI bindings and Parcel smoke driver. The bridge reads CLIF using cranelift-reader 0.121.2 and verifies and emits native PIC objects. No compiler crate dependency. Existing dependencies retained their versions. Updated Nix sources and kept the editor workspace separate.
- In nix develop ./nix on Linux x86-64, cargo fmt --all -- --check and cargo test --workspace passed (140 tests). bash tools/bootstrap/bridge.sh linked and executed a fresh object with a data relocation, puts import, arithmetic, stack operations, block arguments and branches. It printed bridge and exited 35. Invalid IR, mismatched signatures, missing definitions and stale handles were tested. C syntax, editor Cargo metadata, links and whitespace passed.
- bash tools/bootstrap/verify.sh passed 118 tests across 16 suites, 522 matching sequences and 207 rejections, native cleanup comparisons, the exact MVP and all 21 bootstrap sources. Other targets and Nix package builds remain unverified.
- Next, lower checked MIR into CLIF on feature/bootstrap-native-codegen. Start with integer functions, calls and control flow and reject unsupported instructions explicitly. This smoke driver supplies CLIF directly and does not compile Parcel source.

## Step 7 — scalar native lowering in progress

- Branch feature/bootstrap-native-codegen from verified main 3d718e8. The Parcel object driver checks source and ownership, inserts cleanup and emits CLIF through the standalone bridge. Reachable MIR vertices become blocks with eight-byte stack slots. Added integer arithmetic with overflow traps, calls and recursion, branches, loops, short-circuit joins, shared and mutable scalar parameters, plain strings, moves, clone, content comparisons and guarded release. The driver reports unsupported operations before emission.
- Linux x86-64 under nix develop ./nix passed formatting, 140 workspace tests, 118 native tests across 16 suites, 522 matching sequences and 207 rejected programs, cleanup trace comparisons and 23 source checks. bash tools/bootstrap/native.sh matched seven Rust-built references including the exact MVP and ownership.parcel, with Valgrind on each independent executable. An unsupported array produced no object. Local links and whitespace passed.
- This is a partial backend. The test harness still invokes cc. No self-compilation. Next implement width-aware numeric operations and conversions, then aggregate layouts, projections and native destructor dispatch. Further work includes string escaping and interpolation, collections, enums, closures, FFI, contracts, generics, standard library and compiler-scale resource use. Steps 8–10 remain open.

### Step 7 numeric checkpoint after 6dfa240

- On feature/bootstrap-native-codegen implemented width-aware signed and unsigned operations through 64 bits, bitwise operations, checked shifts, integer and floating casts, f32 and number arithmetic, Unicode scalar validation and UTF-8 character and boolean output.
- Linux x86-64 Nix checks passed formatting, 140 Rust workspace tests, 118 native tests across 16 suites, exact MVP output, 522 matching sequences, 207 rejections, cleanup comparisons and 23 source checks. Rechecked the updated emitter and object driver separately after the character changes. All 11 native fixtures matched and passed Valgrind. Five invalid operations trapped with matching signals. Documentation links and whitespace passed.
- Literals use host strtod and strtof. Float formatting, float remainder and 128-bit operations remain open. Next implement value layouts and checked projection addresses for records, tuples and arrays. This is a partial backend and remains unmerged.

### Step 7 aggregate work after 384e92b

- On feature/bootstrap-native-codegen added flat record, tuple and array storage, aggregate returns through caller storage, checked array projections, string field transfers and range loop MIR. The parser preserves inclusive endpoints. The native harness matched 14 programs including a range ending at the maximum signed integer and a partial move with replacement.
- Full verification pending. Next check the bootstrap tree and add projected access and destruction regressions. Nested layouts, custom destructor calls and compiler self-compilation remain open.

- Expanded storage recursively to nested records, tuples and fixed arrays. Implemented method receivers, omitted scalar defaults, custom destructor live flags and projected replacement. The reference compiler aborts on bounds failure. Replaced the initial mismatching trap with the same diagnostic and abort. The comparison now checks stdout, stderr and signals on six invalid programs.
- Under nix develop ./nix, bash tools/bootstrap/native.sh matched 17 successful programs with Valgrind and all six failures. Formatting, 140 workspace tests, 118 Parcel tests across 16 suites, exact MVP, 522 matching and 207 rejected sequences, cleanup comparisons and all 24 bootstrap sources passed during aggregate development. Rerunning after method/default support. Links and whitespace passed. Next implement runtime contract checks and discarded-result cleanup.

### Step 7 contracts and C interoperability after 05c2041

- Added explicit Candidate and Contract MIR, fallback cleanup, panic output, scalar C calls, C strings, pointer casts, scaled offsets, loads, stores and callback wrappers. The driver now reuses compatible host imports. Variadic declarations remain unsupported.
- In the Nix shell, bash tools/bootstrap/native.sh matched 22 successful programs under Valgrind and seven failure cases including panic. The focused MIR suite passed 31 tests, including discard before fallback. The full verification run is in progress. Next implement escaped strings and interpolation, then collections and tagged layouts. Step 7 remains partial and unmerged.

### Step 7 text after f171631

- Implemented string escape decoding, doubled braces, string snapshots and default boolean and decimal integer interpolation with checked output sizing. Both 64-bit integer limits and UTF-8 matched the reference. Native harness passed 23 successful programs with Valgrind and seven failure cases. Independent frontend accepted text.parcel, native.parcel and object.parcel. The contracts and C changes passed 140 workspace and 119 Parcel tests, 522 matching and 207 rejected ownership sequences, cleanup comparisons and exact MVP.
- Next implement List and Box descriptors. Character and floating interpolation, explicit format specifiers, and positional formatting remain unsupported.

### Step 7 heap storage after 75d1bd9

- Added List and Box descriptors, checked capacity growth and indexing, scalar reads, loans, replacement, transfer and reverse release of owned strings. Valgrind exposed an indexed string alias surviving replacement. CopyElement now distinguishes taking an independent element from a short read. Both fixtures pass under Valgrind.
- Remaining work includes tagged layouts and propagation, aggregate elements, clone, pop, closures, specialization, libraries and scaling. Next lower enum construction and match dispatch. Full bootstrap checks must be repeated with heap.parcel.

### Step 7 tagged values after fb19da2

- The heap checkpoint passed 25 successful native programs under Valgrind and eight failure comparisons. Added tagged user enums, Option, Result, match bindings, wildcard cleanup, propagation with distinct success layouts and List.pop. Focused native runs for tags.parcel, pop.parcel and examples/generics.parcel matched Rust under Valgrind. The generics example exercises concrete trait dispatch, generic records and enums and two identity specializations.
- Current full verification began during tagged-value work. Next extend heap element storage to arbitrary aggregates and test destruction, replacement and cloning. Borrowed enum payloads, function values and closures remain open.

### Step 7 aggregate containers after 1aee076

- Extended heap descriptors with type-specific strides, recursive release and deep clone of records and containers. Focused Valgrind runs matched heap_aggregates.parcel, deep_clone.parcel, pop.parcel, heap_strings.parcel, containers.parcel and strings.parcel. Full verification during tagged-value work passed formatting, 140 Rust tests, 119 Parcel tests in 16 suites, 522 matching and 207 rejected sequences, cleanup comparisons, MVP and all 27 sources then present.
- Heap code generation limits recursive expansion to 32 levels. Next implement function values and inline capture storage, then run full verification again. Compiler-scale code generation, libraries, linking and independent bootstrap remain open.

### Step 7 callable and compiler-source work after 9729420

- Added concrete and erased callable environments, mutable and borrowed capture access, dispatch, owned string replacement, per-function stack slot numbering, module-qualified entry points and standard string intrinsics on feature/bootstrap-native-codegen. Checked 33 successful fixtures under Valgrind plus eight failures. The earlier aggregate container checkpoint matched 30 native programs.
- The Rust-built Parcel object driver emitted main.parcel and parse.parcel objects. Linking with std/runtime/host.c produced working lexer and parser drivers. Their full output matched Rust-built drivers on examples/mvp.parcel, examples/generics.parcel and compiler/codegen/native.parcel. Both passed Valgrind on the MVP. The repeatable comparison is tools/bootstrap/frontend.sh.
- The first attempts at check.parcel and object.parcel reported unsupported layout u128 in semantic.fits. Added two-word wide slots and checked unsigned multiplication. Next verify wide.parcel and repeat those two independent native builds. Wide signed multiplication, division and formatting are still unsupported. No A/B/C bootstrap yet.

- Corrected wide unsigned right shift (sign extension had trapped on narrowing 2^127 >> 64). The wide fixture and overflow case pass. Added returned loan addresses, per-body constant imports and chunked instruction assembly. Native comparisons now pass 36 programs with Valgrind and ten failure cases. bash tools/bootstrap/frontend.sh matched all lexer, parser and checked-MIR comparisons and passed Valgrind. Formatting, 140 Rust tests, 119 Parcel tests across 16 suites, 522 matching sequences and 207 rejections, cleanup traces and all 29 bootstrap sources passed during this work. Repeating on the final emitter.
- Object driver compilation is running. Use bash tools/bootstrap/object.sh from the repository root to repeat the independent object test. Only merge after the object emitter is exercised and the final checks pass. The host linker is still external to the driver.

### Step 7 compiler dependency gate passed

- On feature/bootstrap-native-codegen at bee86db, the Rust-built object driver compiled the Parcel object emitter. Linked with cc, std/runtime/host.c and parcel_clif, the second emitter produced objects byte-identical to the first for mvp.parcel, generics.parcel and destructors.parcel. Outputs matched Rust including exactly 35 and LF. Ran the build and comparison portions of tools/bootstrap/object.sh separately with the retained drivers.
- Final workspace run passed 140 Rust tests, 119 Parcel tests in 16 suites, ownership and cleanup comparisons and 29 source checks. The supported subset covers the object compiler itself. Limitations in wide arithmetic, formatting, ABI, recursive layouts and variadic calls remain as documented. Next implement the host linker on feature/bootstrap-linker. No CLI bootstrap claim.

## Step 8 — host linker

- Started feature/bootstrap-linker from remote main c90b363. Parcel now owns checking, object emission, host invocation, temporary files and installation. Added compiler/drivers/build.parcel and tools/bootstrap/linker.sh. The MVP printed 35 with a newline and generics and destructor outputs matched the reference.
- Running full verification and compiling the build driver with itself, including bridge linkage. Next verify the second driver on the MVP and confirm all checks before merging. Linux x86-64 only. Driver configuration still uses environment variables pending step 9.

- bash tools/bootstrap/linker.sh passed three successful program comparisons, source protection, failed spawn, missing symbol, existing output preservation and cleanup. Two MVP builds compared byte-for-byte with SHA-256 31dd36fefa793ae39f3631d17db2007f89ec65d127eb1195dd04723d43228cd8. Native comparison passed 36 programs with Valgrind and ten matching failures.

- The Rust-built target/link-driver compiled target/second-link, which compiled target/third-link. The latter two matched byte for byte, SHA-256 2dac898ae4a373dda5d3527c2d0d9ffe642e208cec0b48db87ae51ec0af00215. Their MVP executables matched and printed exactly 35 and LF. Recorded the sequence in tools/bootstrap/linker_self.sh. This preliminary run used the normal Nix shell, with no isolation claim.
- Step 8 passed formatting, 140 workspace tests, 119 Parcel tests in 16 suites, 522 matching and 207 rejected sequences, cleanup and exact MVP comparisons, all 31 source checks, local documentation links and whitespace. Next implement the CLI on feature/bootstrap-cli.

## Step 9 — command-line compiler in progress

- Branch feature/bootstrap-cli starts from verified remote main 5d7ec10. Added a Linux /proc/self/cmdline argument reader, command selection, native flags, diagnostic offsets and line/column, temporary run directories, test selection and native assertions. Split checked module creation from object generation in the linker.
- Next verify the CLI on itself, run the MVP and individual suites and resolve backend failures. The test driver selects one test per executable. A/B/C verification is still open.

- CLI smoke checks passed help, version, check, explicit output, run, diagnostics and independent pass/fail tests. Switched to one compiled suite and a fresh process per test. Fixed typed closure environment placement, linked net.c for network modules, added wide assertions and generated recursive clone and release functions. Heap and JSON suites now pass, as do the four bootstrap suites. The first CLI self-build produced target/cli-independent, which ran the MVP and examples/tests.parcel. This was an intermediate source revision.
- Still investigating slice-dependent bytes, collections and view suites, and std.fmt. The first three encounter generic lifetime and iterator handling. Do not count them as passing. Repeat the CLI self-build after frontend changes.

- Added ordinary iterator expansion, single-input lifetime elision and generic
  record layouts with indirect borrowed fields. Both compilers passed the
  cursor resume regression. All four bytes tests now pass through the CLI.
  A workspace run exposed overlapping synthesized nodes in the AST dump.
  Split executable lowering from raw source-tree construction and reran
  bootstrap_semantic. Linker checks, 522 valid and 207 rejected sequences and
  cleanup comparisons passed. Three CLI suites remain open (mutable iterators,
  array slices and formatting). Next resolve mutable iteration and rerun all
  checks before merging. Step 10 has not been verified.

- Checkpoint 6ce5f57 pushed on feature/bootstrap-cli. The AST order regression
  passed the Rust bootstrap_semantic comparison after separating source and
  executable lowering. Added mutable cursor reborrows, fixed readiness storage
  after branch restoration, selected array slice helpers, supported nested
  list references and matched scalar collection hashing. Collections passed
  7 tests and view passed 10. Added positional format expansion, validation,
  UTF-8 padding, two-word radix conversion, signed minimum negation and
  Linux strfromd formatting. All four format tests passed. Converted the old
  unsupported 04X probe into a native comparison and reject invalid 04Q.
  Native comparison passed with Valgrind and ten matching traps. Full repeated
  suite, workspace and source checks in progress. Next verify those results
  and merge only when passing, then isolate CLI generations with Bubblewrap.

- 403b5a8 pushed. From the Nix shell, cargo fmt --all -- --check and
  cargo test --workspace passed (140 tests). Both compilers passed 120
  Parcel tests in 17 separately invoked suites. The CLI also passed the
  full compiler source check, default output in another directory, isolated
  test failure, diagnostic and invalid format tests. Added suites.sh and
  expanded cli_check.sh. frontend.sh matched ten comparisons, native.sh
  matched 37 programs with Valgrind and ten traps, linker.sh passed.
  A Bubblewrap run produced an MVP printing 35 without mounting Cargo target
  or Rust compiler sources. Separate source sweep and self-build still running.

- Step 9 passed all 33 individual bootstrap checks, the independent 522/207
  ownership model and cleanup paths. The current Rust-built CLI compiled
  target/cli9-independent (SHA-256 605f97b01eee17b0f37a75b8bb0f21d1aabcf1c68ceef07358a15dec60fc92ba).
  It passed cli_check.sh and built the MVP inside Bubblewrap. Local links and
  git diff --check passed. Next build fresh isolated generations on
  feature/bootstrap-self-compilation and compare their artifacts.

## Step 10 — isolated self-compilation

- Branch feature/bootstrap-self-compilation from remote main f13ee5c.
  Added Linux Bubblewrap to the Nix shell, a source snapshot, one output
  directory per generation, toolchain and input manifests and a separate
  behavioral comparison. No compiler source changes since step 9.
- Running bash tools/bootstrap/bootstrap.sh target/abc-01 under nix develop
  ./nix from the repository root. Seed built A, SHA-256
  eebdf15ad0120c36d259cddde927b5901df102287e4a7af9f44b8af399a3548d.
  A is building B. A dry run of the comparison matched 522 ownership traces,
  207 move rejections and 33 ordinary programs. The resolver test exposed
  missing localhost resolution in the namespace. Added a deterministic
  hosts file to comparisons. Next check B, C and D hashes and both full
  comparisons. No isolated fixed point claimed yet.

- Checkpoint 5095c5b pushed. Isolated A passed the comparison after the
  localhost fix, including 120 tests and exit status 23. A built B with
  SHA-256 d45fc2b7ff3fee1bc8f9b1b9238727057b3b3046957126762f26aa04ae1ee58c.
  B ran the MVP and all four bytes tests, then began the self-build of C.
  Added check_tree.sh for separate B and C checks of all 33 roots. The
  previous unisolated step 9 binary has a different ELF RUNPATH and host C
  compilation environment. Only generations built with the same isolated
  flags are used for the byte comparison. Repeat native.sh and frontend.sh
  passed 37 Valgrind comparisons, ten traps and ten frontend comparisons.

- B compiled C. Both have SHA-256
  d45fc2b7ff3fee1bc8f9b1b9238727057b3b3046957126762f26aa04ae1ee58c
  and cmp passed. B checked all 33 bootstrap roots. C is building D while
  a separate invocation of C checks all roots. Await the D comparison and
  both behavioral reports before marking step 10 complete.

- Step 10 passed. C built D with the identical B/C hash. The isolated
  comparison.LXYRNB report in target/abc-01 matched every file for B and C.
  Each checked 33 roots, passed 120 tests across 17 suites, matched 522
  valid traces, rejected 207 moves plus borrow and type errors and produced
  33 identical ordinary executables including an MVP printing 35 and LF.
  The repeated workspace run passed 140 Rust tests, fmt, linker checks,
  cleanup, ownership, all source checks, documentation links and whitespace.
  Direct launches outside the sandbox currently need LD_LIBRARY_PATH.
  Next package bridge discovery for direct execution.

## Direct compiler startup

- Step 10 merged at 157d124. On feature/compiler-bridge-discovery, fixed
  startup outside the verification shell by adding relative ELF search
  paths for the bridge during Linux packaging. Preserved original A through D
  and their manifest in target/abc-01/raw. The packaged A hash is
  00d6271345e5b75f7ae134f3717a1866488d822ce822618f44f9972749b72777.
  Packaged B, C and D compare equal and hash to
  d5d9e4e9c55943a1f5ea8a2c7913789077866f0f00eb06b318db842e54392f14.
- Rebuilt target/bootstrap/parcel and checked it and all four packaged
  generations with env -i from the repository root. Version and check
  passed and the no-argument command printed usage. The rebuilt compiler
  ran the MVP with PARCEL_CC and no LD_LIBRARY_PATH. The CLI test now
  clears LD_LIBRARY_PATH to catch regressions.
- Packaged B and C passed the complete comparison again (comparison.sEzWBV).
  All 140 workspace tests, formatting, CLI isolation, raw hash checks, local
  documentation links and whitespace passed. No bootstrap failures remain.

## Linux distribution

- feature/compiler-distribution from 18ea067 adds a portable Cranelift
  build option for generating the distributed compiler, a self-hosted
  Linux archive, per-user installation, upgrade and removal, and a GitHub
  Actions build and tag release. The repository remains private. Local
  formatting passed. Package and workspace checks are in progress.
- GitHub Actions run 52927171870 built the Ubuntu 22.04 artifact, exercised
  installation and upgrade and uploaded the package. Downloaded the 4.2 MB
  archive and verified its checksum. The Nix-built archive passed the same
  tools/distribution/test.sh including overwrite protection, paths with spaces,
  check, run, build, exact MVP output, byte/network tests and removal.
  Workspace tests passed (140), as did the 17 separate Parcel suites (120).
  Main pushes and manual dispatches publish Actions artifacts. Version tags
  additionally publish GitHub releases. Access follows repository visibility.

## Parcel rename, repository layout and package.parcel

- feature/parcel-rename-restructure from 0b88d72 renames the language,
  compiler, CLI, environment variables, runtime symbols, editor extension and
  CI artifacts to Parcel, and source files to `.parcel`. There is no fallback
  for the old names, extension or manifest.
- The layout follows [anomalyco/blood](https://github.com/anomalyco/blood):
  the self-hosted compiler is in [compiler/](../compiler/), the Rust seed in
  [bootstrap/](../bootstrap/), the library in [std/](../std/), editors in
  [editors/](../editors/) and scripts in [tools/](../tools/).
- [package.parcel](SPEC.md#24-packages-and-cli) replaces the TOML manifest,
  with `--entry` on `new` and `init`. Local path and directory registry
  dependencies and the lock format are unchanged.
- The self-hosted compiler gained `new`, `init`, `add`, `remove`, `clean`,
  package mode, `--release` and `pkg.` imports in
  [compiler/project/](../compiler/project/). It adds `std.fs.is_symlink`.
- Passed on x86-64 Linux: formatting, clippy without warnings, workspace tests,
  the eight bootstrap harnesses, the isolated bootstrap (B, C and D identical,
  120 tests in 17 suites), editor and language server tests, both Nix packages
  and the installer archive test. One package scenario gave the same output,
  manifests and lock files from the seed and the self-hosted compiler.
- Open: `fmt`, `doc`, `emit`, `bench`, debug information and incremental
  builds remain seed only. The profile `debug` flag has no effect in the
  self-hosted compiler. The self-hosted test runner still quotes test labels
  and error text differs in places. Neither parser accepts the `else if` shown
  in §14. The [name collides](NAME.md) with the Parcel web bundler.

## Windows package resolution (§24)

- Canonicalized the Rust seed's package root before resolving entries and
  dependencies so Windows verbatim prefixes match. The Linux self-hosted
  compiler needs no change.
- Reproduced the failure with a noncanonical root. The regression test now
  accepts the in-package entry and rejects an existing file outside the root.
  Formatting, the seed build, the Linux package smoke test (`42`), ownership
  traces and `git diff --check` passed.
- At push time, workspace tests, bootstrap verification and a fresh bootstrap
  were running. Windows confirmation remains with native CI.

## Windows package debug linking (§24)

- Windows CI reached the package link after the root fix. MinGW reported
  overflowing absolute 32-bit references to DWARF abbreviation and line
  sections. The seed now uses COFF section offsets for these references
  and keeps function addresses absolute. Debug emission is seed-only.
- The previous workspace run passed. Formatting, the build and all five
  project tests passed after this change on Linux. Workspace retest and
  bootstrap checks are in progress. The Windows package smoke test exercises
  the affected linker path in CI.

## Rust dependency caching in CI

- Added Swatinem/rust-cache v2.9.3, pinned to its commit, before the native
  matrix and Linux distribution builds. Default job keys keep packaging
  separate. Parcel still builds from the checkout.
- Both workflows passed actionlint. Formatting, the locked seed build and
  `git diff --check` passed. Workspace tests and all three native jobs passed
  on the preceding compiler revision. Bootstrap source verification passed
  and the fresh bootstrap reached stage D with identical B and C binaries.
- Confirm cache reuse on subsequent GitHub Actions runs. Packaging runs on
  main, version tags or manual dispatch.

## Pinned Linux bootstrap compiler

- Published [bootstrap-0.1.0](https://github.com/Night-And-Day-Software/bento/releases/tag/bootstrap-0.1.0)
  from the tested Ubuntu package at 729f641. The [release bootstrap](../tools/bootstrap/from-release.sh)
  verifies SHA-256 before extraction and builds the current compiler with
  the bundled bridge. The README covers online and offline use.
- Verified the public download digest, rejection of an invalid archive, an
  offline compiler rebuild and the resulting compiler's MVP output (`35`).
  ShellCheck, formatting, the locked Rust build, workspace tests and
  `git diff --check` passed. Independent source verification and fresh
  Rust bootstrap were started separately.
- Only x86-64 Linux is covered. CI still uses the Rust seed. Rebuild from
  Rust when changes require a new parser or incompatible bridge ABI.

## Linux packaging CI with the pinned compiler

- Relevant PRs and main builds use the verified bootstrap release when
  the bridge and workspace Cargo inputs match. Changes to those inputs,
  version tags and manual builds use the Rust seed. PR packages run the
  installer tests without publishing artifacts. Native checks are unchanged.
- Passed actionlint, ShellCheck, formatting, locked seed build, workspace
  tests, git diff checks and selection tests for matching and changed trees.
  The online release build and distribution tests passed, including the MVP,
  upgrades, dependency removal and uninstall. Independent multi-generation
  bootstrap and source verification were not rerun for this CI change.
- Confirm the selected job in Actions. Timing improvements remain unmeasured.

## Parallel native semantic comparisons

- The semantic integration test took 55–69 seconds across the native matrix
  on PR #3. Schedule the eleven independent MIR comparisons with up to four
  workers, starting the largest import graphs first. Share the built checker
  and keep all writes to temporary fixtures sequential.
- Formatting, the locked seed build, `git diff --check` and two focused runs
  passed. Locally the original took 65.39 seconds and the final test took
  27.23 seconds. The original overlapped an intermediate run, so use CI
  for platform comparisons. Workspace and bootstrap checks started locally.

## Windows Rust seed build cache

- The Windows build on PR #4 took 58.23 seconds despite a dependency cache
  hit. Added pinned sccache to the Windows native job to cache eligible
  Rust compilations, including the seed library, across fresh runners.
  Cargo still links executables and the full test suite runs.
- Actionlint, formatting, locked build, workspace tests and diff checks
  passed locally on Linux. No compiler changes or new bootstrap run.
  Check Windows cache statistics and build time after the cache warms.

## Self-hosted formatter (§24)

- Implemented single-file and package `fmt` and `fmt --check` in Parcel.
  The formatter preserves token spelling and comment gaps, verifies output
  before writing and uses read-only package resolution. The Rust seed
  already implements these commands and remains the reference.
- Added [shared formatter checks](../tools/bootstrap/formatter.sh) to seed,
  CLI and installer verification. Both compilers passed the checks. Formatted
  copies of 96 example, library and compiler files matched byte for byte
  and passed a second check. CLI isolation, Cargo formatting, workflow and
  shell lint, ownership traces and diff checks passed.
- Workspace tests, bootstrap source checks and a fresh multi-generation
  bootstrap were launched separately. The installed package is tested by CI.
  The earlier bootstrap prerelease predates this command.
- Reproduced the installer failure on compiler B when adding a final
  newline. Explicitly bind each trailing token before reading its span.
  A B-built formatter probe passed both missing-newline fixtures.

## CLI compiler diagnostics

- Carried source paths and related ownership spans through the self-hosted
  checker. Diagnostics show the source line and caret range, including
  errors in imported modules and at EOF. Kept the comparison drivers'
  one-line protocol. Added shared codes and help for type mismatches,
  moved values and conflicting borrows to Parcel and the Rust seed.
- Passed Cargo formatting, workspace tests, CLI isolation, the focused
  [diagnostic checks](../tools/bootstrap/diagnostics.sh), ownership traces,
  ShellCheck, actionlint and diff checks. Source verification and a fresh
  bootstrap started before incorporating the merged formatter.
- Excerpts cover the first line of a span. Columns count Unicode scalars,
  so combining marks and wide characters can affect terminal alignment.
  Secondary ownership excerpts are self-hosted only. Other errors remain
  uncoded. The Rust CLI selects codes from existing diagnostic text.

## §24 Self-hosted incremental compilation

- Persistent Linux builds fingerprint the loaded sources, compiler, bridge,
  runtime files, target and linker settings. A matching executable skips
  semantic checks and linking. Edited builds reuse Cranelift functions via
  the seed's cache implementation and recreate relocations.
- Added `-v`, `--verbose` and `--no-incremental`. The pinned compiler now
  links against a Cargo-built portable bridge because the released bridge
  predates the cache interface. Installed packages still need no Rust.
- Passed Cargo formatting, 146 workspace tests, CLI isolation, the
  [incremental checks](../tools/bootstrap/incremental.sh), ownership and
  cleanup traces, ShellCheck, actionlint and diff checks. Changing one
  imported function recompiled one function and reused 13. Started full
  source verification, a fresh isolated bootstrap and installed-package tests.
- Import resolution and parsing still run on each invocation. Explicit
  native library options bypass reuse. Use `--no-incremental` after
  replacing a system library or linker in place.

## Parcel coding skill

- Expanded the [Parcel skill](../skills/parcel/SKILL.md) with a runnable
  counter, ownership diagnostics, package commands and native build guidance.
- Validated the skill metadata, links, section references and whitespace.
  The Rust seed and self-hosted compiler both passed the counter test and
  printed `35`. The seed rejected a mutable borrow of an immutable counter.
- Cargo formatting and all 146 workspace tests passed. The Parcel suites,
  native MVP, ownership model, cleanup traces and compiler source checks
  passed. A fresh bootstrap produced identical B, C and D binaries and
  matching B/C test results. No skill work remains open.

## Reuse the previous Parcel compiler

- Local and Linux package builds share a single compiler invocation. Use
  the saved Parcel binary when available and Rust on a cold start. Record
  versions, revisions and checksums with the compiler and bridge.
- Added a lint dependency to both CI workflows. Linux packaging restores
  the tested main branch compiler and saves a new one after testing.
  The isolated multi-generation bootstrap remains a separate audit.
- Passed formatting, ShellCheck, actionlint, skill validation, diff checks
  and 146 workspace tests. Ran a cold build followed by a warm package
  build and matched the recorded seed hash to the cold executable.
  The new compiler passed the native MVP, CLI checks and 120 tests in 17
  suites. Verified installation, upgrade, checksums and removal. In a
  scratch copy, a failed build preserved the seed and modified metadata
  failed verification.
- Hosted cache restoration and the optional pinned release download
  remain unverified locally.

## Compiler profiling and verified MIR reuse

- Added [phase and self-build benchmarks](SELF_HOSTING.md#profiling-the-compiler).
  Indexed global declarations with the standard map and kept locals in
  scope order. Unqualified variant lookup now scans only registered variants.
  MIR ownership queries visit layout candidates in their original node order.
- The Parcel CLI carries checked MIR into cleanup and compilation. It lowers
  again when a production build removes tests. The test runner collects
  labels and IDs before moving the module into compilation, avoiding a full
  clone. The Rust seed already uses hashed global lookup and passes checked
  MIR to code generation. Language rules and the bridge ABI are unchanged.
- Three runs per revision of the Rust-built phase driver on the same
  pre-change CLI source gave median MIR lowering times of 17,199 ms before
  and 698 ms after. Median semantic analysis went from 31,971 to 30,204 ms.
  In three interleaved checks per CLI on the updated compiler source,
  median wall time fell from 17.343 s to 8.129 s.
  One uncached self-build each took 321.821 s before and 203.349 s after.
  Both resulting compilers ran the MVP and printed 35.
  Other checks were running concurrently, so small differences are uncertain.
- Passed lint, 146 workspace tests, bootstrap source verification, the §27
  output check, 522 native ownership traces, 207 rejected sequences, cleanup
  traces, CLI isolation and incremental checks, 122 self-hosted tests in
  17 suites, and artifact checksums.
  Added coverage for forward references, local shadowing, duplicate globals,
  and a source with both a production entry point and failing tests.
- Open work includes profiling native code generation and excluding unused
  test literals from the data section. Both the previous and current CLI
  retain those strings even though production skips test execution.

## README and source build instructions

- Reorganized the [README](../README.md) around a borrowing example, source
  build, quickstart, self-hosted commands and implementation status. Moved
  installation, package and distribution details to the [guide](GUIDE.md).
- Passed lint, 146 workspace tests, the local bootstrap build, artifact
  checksums, CLI checks and 122 Parcel tests across 17 individual suites.
  Verified local links, section anchors and whitespace with git diff --check.
- The MVP printed `35`. The ownership excerpt printed `Hello` three times.
  Both running and building the quickstart produced `Hello, Parcel!` with
  `PARCEL_CC` set to the Nix shell compiler. The default /usr/bin/cc was absent.
- The build reused a local compiler. A fresh clone build and an isolated
  reproducibility audit were outside this documentation check.

## §24 Native debugging in the self-hosted compiler

- Added [DWARF 4 function names and source lines](SPEC.md#native-debugging)
  for package builds and runs in dev mode, profile overrides and explicit
  `-g` or `--debug`. The bridge shares the seed's writer and maps cached
  machine code to current MIR source locations.
- Added [debug checks](../tools/bootstrap/debug.sh) for both compilers and
  the package workflow. Moving an imported function down one line reused
  all 14 self-hosted functions and updated the line table. The isolated
  comparison now checks debug output and expects the current 122 tests.
- GDB stopped in `add` at `mvp.parcel:3`, showed `main` at line 9 and
  continued to print `35`. Passed lint, Cargo formatting, 146
  workspace tests, the CLI build and checksums, CLI isolation, 122 tests
  across 17 individual Parcel suites, 522 ownership traces, 207 rejected
  sequences, cleanup traces, documentation links and whitespace checks.
- Passed the installed-package and upgrade checks, all 40 compiler source
  checks and a fresh isolated bootstrap. Generations B, C and D matched
  byte for byte. B and C passed independent comparisons including DWARF
  output, and the GDB breakpoint and backtrace also passed with B.
- Local variable inspection remains open. An additional build of
  `examples/stdlib.parcel` rejected the print type `number` with and
  without debug information.

## Floating-point output and scalar debugger inspection

- Shared the self-hosted interpolation formatter with `io.println` for
  `number` and `f32`. Added CLI checks for both precisions and the exact
  output of `examples/stdlib.parcel`, including `1.41421356237309`.
- Both compilers now emit DWARF types and stack locations for owned scalar
  locals and parameters on x86-64 Linux. Added readelf coverage. In GDB
  both MVP builds showed x = 10 and y = 25 on line 9 and a = 10 and b = 25
  on line 3. The MVP printed 35.
- Passed bootstrap lint, 146 workspace tests, CLI build, checksums, CLI
  checks and 122 Parcel tests across 17 suites. The sequence model matched
  522 native traces and rejected 207 invalid sequences. Cleanup paths,
  spec file links and git diff whitespace checks passed.
- Locations cover whole functions. Precise scope ranges, shadowing,
  references, aggregates, strings, wide integers and other architectures
  remain open. The isolated multi-generation bootstrap was not rerun.

## Reuse MIR traversal marks

- Reuse one generation-stamped vertex table per move analysis and one per native emission. Clear all marks before reusing generation one at the signed integer limit. Keep the outer ownership walk independent.
- Added rollover and overlapping move-walk regressions. Lint, Cargo workspace tests, all 33 MIR tests with the self-hosted seed, and `git diff --check` passed.
- A synthetic benchmark of 2,000 walks visiting 100 of 10,000 vertices measured median times of 239 ms with fresh flags and 9 ms with reusable marks over three trials on a busy host. End-to-end speedup remains unmeasured. The rebuilt compiler passed the checks below.

## Self-hosted build instructions

- Documented local and read-only cross-worktree compiler selection, isolated output and Rust fallback in `AGENTS.md`. Verified the example with a checksummed external Parcel seed at revision `4dfd9a43` and the current worktree bridge.
- The rebuilt compiler passed the MVP smoke test, all 33 MIR tests, CLI checks and every Parcel suite. Both seed and output checksums passed. Checked the example with `bash -n` and ran `git diff --check`. No build issues remain open.

## Index visited loan states by MIR instruction

- Replaced the self-hosted checker's full queue scan with a sparse map from
  PC to a chain of distinct FIFO queue entries. Holder, path, site and
  conflict presence still determine equality at each PC. Graph resets and
  the Rust seed are unchanged.
- Added loop back-edge acceptance and rejection cases and checked the first
  conflict and origin spans at a join. Bootstrap lint, whitespace checks
  and 33 MIR tests passed using an existing self-hosted compiler.
  Built the current CLI with a self-hosted seed. The rebuilt CLI passed
  all 33 MIR tests, printed 35 for the MVP and matched the seed diagnostic
  byte for byte on the two-conflict join.
- A temporary benchmark checked one live loan across 1,500 assignments.
  Three paired runs of ownership.check in one executable took 739/197,
  650/180 and 735/236 ms before/after under shared machine load.
- Stopped the workspace build during dependency compilation under memory
  pressure. Full workspace, CLI and language suite coverage remains for
  combined integration.

## §24 Validate incremental inputs before parsing

- The self-hosted linker checks the entry, package mappings and debug mode before loading modules. The bridge replays the loader's file reads, path kinds, canonical paths and folder listings. The atomic stamp binds the manifest to the configuration and executable digest. A miss uses the existing parser, checker and function cache.
- Added regression cases for local math shadowing, symlink retargeting, ambiguous paths, new folder members, corrupted stamps and package entry changes.
- Passed bootstrap lint, ShellCheck for the incremental script, a self-hosted compiler source check and both portable bridge tests. Interrupted the workspace test run when switching to a self-hosted seed. The Rust seed retains its existing post-parse cache.
- Built with the existing Parcel seed at 4dfd9a4. Passed the MVP output check (35), CLI checks including incremental regressions, all 122 Parcel tests, bootstrap checksum verification and `git diff --check`.
- Median fresh build time for a synthetic file with 500 functions plus main fell from 76.0 ms to 47.7 ms across 11 alternating runs per compiler on a shared machine. Both binaries printed 35.

## Native CLIF declarations by first use

- Generated native bodies now pass module IDs to the bridge. It emits only referenced functions and data, assigns dense local indices by first use, and caches parsed prototypes per module. Complete CLIF callers keep the existing interface. Graph traversal is unchanged.
- Added a regression that shifts module IDs from 0 to 11, checks a Cranelift cache hit, and verifies current function and data relocation targets. It also covers repeated call/address operands and invalid IDs.
- A synthetic 160-function ring with one call per body took 708 ms with all declarations and 250 ms with local declarations (median process CPU time over three runs per format on the same debug bridge, excluding module setup and linking). End-to-end speedup remains unmeasured.
- Passed bootstrap lint, all 147 workspace tests, the focused bridge regression, self-hosted CLI build with a verified seed from cornetfish, MVP output `35`, CLI checks, 17 Parcel suites (122 tests), and `git diff --check`. Checked the bridge documentation against the C header and Parcel bindings.

## Integrate four self-hosted compiler optimizations

- Combined reusable MIR traversal marks, indexed loan states, pre-parse
  dependency validation and first-use CLIF declarations. Native lowering
  passes the reusable marks and no longer takes a shared import string.
- Workspace semantic comparison exposed private method calls from
  `load_tracked`. Made `kind` and `resolve` callable on the private
  `Loader` type, matching `load`.
- After the visibility fix, bootstrap lint and all 147 workspace tests
  passed with two Cargo jobs, including semantic comparison and native
  relocation rebinding. Verified seed checksums, both bridge exports,
  branch ancestry and whitespace. The remaining release checks are the
  self-hosted build, output checksums, native MVP, CLI and Parcel suites.

## Native console output on x86-64 Linux

- Routed scalar `io.println` and diagnostic writes through one private Linux
  syscall helper shared by the seed and the self-hosted compiler's bridge.
  It retries interrupted and short writes. Explicit C imports stay separate.
- Added output and symbol checks for UTF-8, empty strings, booleans, signed
  numbers and floats. Checked the fallback in Windows and macOS objects.
  C stdio callers must flush buffered output before switching to Parcel.
- Bootstrap lint and 147 workspace tests passed. The independent model
  matched 522 native traces and rejected 207 invalid sequences. Branch,
  projection and propagation cleanup matched native destructor output.
- Verified the local seed and rebuilt compiler checksums, CLI checks and
  126 Parcel tests across 17 suites. Both compilers printed 35 for §27,
  passed mixed C output, long UTF-8 and /dev/full checks, and emitted
  scalar programs without puts, putchar or write imports. Spec file links,
  ShellCheck and staged whitespace checks passed.
- Other targets still use host write and were not run natively. File I/O,
  memory allocation, some formatting and startup still use host libraries.
  No isolated multi-generation bootstrap audit was run.

## Native file I/O on x86-64 Linux

- Replaced std.fs stream imports with private handles in the runtime shared
  by both compilers. Linux x86-64 now calls the kernel for opening, reading,
  writing, closing, metadata, directory enumeration and path mutations.
  Other targets retain host I/O. Canonical paths still use realpath.
- Added a CLI check for missing C file imports, descriptor zero, Unicode
  append, symlink metadata, multiple directory batches, failed reads and
  /dev/full. Bootstrap lint, ShellCheck and strict compilation of native
  and fallback POSIX C paths passed. A temporary pipe harness transferred
  1 MiB through interrupted reads and writes without losing bytes.
- The full workspace and CLI suite checks are planned on the combined branch.

## Native heap on x86-64 Linux

- Added a shared allocator for owned strings, boxes and lists in both
  compilers. It recycles 16-byte-aligned blocks, unmaps empty slabs and
  gives large allocations their own mapping. Other platforms use libc.
- Preserved explicit C allocator imports and isolated C-owned buffers.
  Taking UTF-8 from an adapter now copies the bytes to the Parcel heap
  before freeing the adapter's pointer. Added the allocator to the
  standalone object links, isolated bootstrap inputs and cache fingerprint.
- Bootstrap lint, ShellCheck and whitespace checks passed. The allocation
  fixture passed an optimized build and Valgrind. A four-thread stress
  run passed UBSan. The allocator object only imported abort, memcpy
  and strlen. The Parcel heap suite now grows to 5,000 owned strings.
- Focused compiler checks and combined release verification are pending.
  Non-Linux fallbacks were not exercised. Valgrind sees whole mappings
  and cannot detect every invalid access within a live slab.

## Standard command-line arguments

- Added std.cli in both compilers, including owned argv and args, exact flags,
  repeated values, positional arguments and the end-of-options marker.
  Both run commands forward program arguments after --.
- Added a greeting example, parser tests and subprocess checks for UTF-8,
  empty strings, malformed input and compiler flags passed literally.
- Bootstrap lint, self-hosted source checking and initial parser and native
  example probes passed using the existing compiler with a staging library.
  Combined validation follows in the integration branch.
- Process argument capture currently supports glibc and macOS. Other hosts
  return an error from capture and can still parse explicit argument lists.

## Native process entry and decimal output

- Added a shared Linux x86-64 process entry for programs without foreign
  declarations or explicit library flags. Kept the platform CRT for C
  interop. The self-hosted linker drops unused runtime sections.
- Both compilers now use std/decimal.parcel for floating-point output.
  The self-hosted compiler checks and emits the formatter in a private
  scope and tracks the source for incremental builds. Added checks for
  native entry, C stdio flushing, rounding and signed zero.
- Bootstrap lint, ShellCheck, git diff --check, the Rust CLI tests for
  linked MVP and extreme decimal values, and a direct argv and exit status
  check passed. The self-hosted CLI was built from a verified seed and
  staged manually with the current bridge and checksums. CLI checks and
  decimal source cache invalidation passed.
- Both compilers passed four formatting tests, printed 35 for §27,
  flushed C stdio, and matched the expected output for ties, signed zero,
  64 places, extreme exponents and infinities without strfromd or
  __libc_start_main imports in the decimal executable. Combined workspace
  verification is tracked separately. Self-hosted literal parsing still
  uses strtof and strtod. Other platforms have not been exercised.

## CLI parser validation

Moved parsing into Parsed to keep construction of private fields inside
its implementation. Fixed Rust generic expansion when a type argument's
method instantiates the same result record during expansion. The six
collections and system integration tests now pass, including both CLI tests
and program argument forwarding. The self-hosted CLI accepts UTF-8 arguments.

## Integrate native runtime and CLI

- Combined the filesystem, allocator, decimal output, startup and CLI branches.
  The formatting wrapper releases its temporary buffer with the Parcel
  allocator. Bootstrap inputs include both heap.c and start.S.
- The first combined self-hosted run exposed duplicate C imports across
  modules after the heap split. The Cranelift bridge now shares an import
  ID only for matching signatures. A new regression test checks ID stability,
  incompatible prototypes and collisions with definitions.
- Bootstrap lint, both initial 150-test workspace runs, four focused bridge
  tests, the native file checks, ShellCheck and documentation links passed.
  All six Rust heap tests passed. The independent ownership model matched
  522 native traces and rejected 207 invalid sequences. Branch, projection
  and propagation cleanup matched native destructor output.
- The combined compiler was built with cli.sh from the verified local seed.
  Only its dynamically loaded bridge changed after that build. Rebuilt
  the bridge, recorded its revision in BUILD and verified SHA256SUMS.
- Final bootstrap lint, 151 workspace tests, CLI checks and 128 Parcel tests
  across 18 suites passed. Both compilers printed 35 for §27 and passed a
  Unicode round trip with 180,224 bytes written and another 180,224 appended.
  The argument probes covered empty strings, Unicode, literal compiler flags
  and changed arguments on package cache hits. Whitespace checks passed.
- Tested on x86-64 Linux. Canonicalization, C-owned buffers, float literal
  parsing and programs requiring platform startup retain host dependencies.
  Other platforms and the isolated multi-generation audit were not tested.

## Standalone runtime on x86-64 GNU/Linux

- Both linkers now build static PIE executables without a dynamic loader or
  system libraries when there are no foreign declarations or library flags.
  The entry assembly supplies the byte, string, test dispatch and remainder
  helpers. Foreign programs retain platform initialization and shutdown.
- Moved literal conversion to compile time through the Cranelift bridge,
  rounding at the requested precision. Standard library adapter buffers now
  use the Parcel heap. Older seeds use a temporary compiler for the allocator
  transition. Linux canonicalization uses O_PATH and procfs.
- Bootstrap lint and CLI checks passed. The ownership model matched 522
  native traces and rejected 207 invalid cases. Native cleanup paths matched.
  Updated the isolated comparison to expect the current 128 tests in 18 suites.
- Passed 152 workspace tests, all 128 Parcel tests in 18 separate suites
  and the source audit of 40 compiler files. Both compilers printed 35
  with no unresolved symbols or shared library dependencies in the MVP.
  The native filesystem checks passed with both compilers. GitHub native
  jobs passed on Linux, macOS and Windows for the runtime change.
- An older packaged seed rejected repeated heap imports. For seeds preceding
  the native bridge, the temporary compiler now builds against a private
  standard library copy using the original allocator names. The upgrade
  from 7b4a097 passed, including artifact checksums, CLI checks and all
  128 tests. GitHub Linux packaging and all three native jobs passed.
- The isolated bootstrap produced byte-identical B, C and D executables.
  B and C each ran 33 programs, passed the 18 suites and matched the
  independent ownership and rejection cases. Checked local documentation
  links, anchors and whitespace. The compiler bridge, build tools, host
  services and explicit foreign calls remain external dependencies.

## Direct LLVM compiler on x86-64 Linux

- Added a Parcel implementation of the compiler backend that calls LLVM-C
  directly. It builds verified SSA, lowers checked arithmetic and block
  arguments, emits scalar DWARF records and uses the O2 pipeline for release
  builds. The two backends share MIR lowering and a typed compilation unit.
- Added `bash tools/bootstrap/cli.sh --llvm` and a separate artifact directory.
  The Nix shell selects libLLVM 23.1.7. LLVM builds contain no Rust bridge.
  Whole-module builds do not use the Cranelift incremental cache. The Rust
  seed, distribution and default compiler still use Cranelift.
- Passed bootstrap lint, 152 workspace tests, the legacy bridge and CLI checks,
  the LLVM checks and all 128 Parcel tests in 18 LLVM suites. Compared output
  from 34 native programs against the seed in normal and optimized LLVM builds.
  The standalone MVP printed 35 without a shared library dependency.
- The LLVM compiler rebuilt itself without Cargo or the Rust bridge. Two
  successive LLVM builds and the installed target/llvm/parcel matched byte
  for byte. Its dynamic dependencies were libLLVM, libm and libc. Artifact
  checksums, LLVM smoke checks and 128 tests passed after the rebuild.
  It matched 522 ownership traces and rejected 207 invalid moves.
- The source audit passed all 41 compiler files, including the LLVM backend.
  The default compiler passed all 128 tests. GitHub lint, Linux packaging
  and native jobs on Linux, Windows and macOS passed. LLVM verification
  was local on x86-64 Linux. Other LLVM targets remain untested.

## LLVM CI and child borrows across reference rebinding

- Added an x86-64 Linux LLVM job to native CI. It builds from the Rust seed,
  compares successive LLVM self-builds, checks the manifest and runs backend
  checks, Parcel suites and the independent ownership model.
- Aligned the self-hosted MIR checker with §9 and the Rust seed. Rebinding a
  parent reference leaves its child on the original target. Added cross-compiler
  diagnostics and [native tests](../examples/ownership_tests.parcel) for
  exclusive and shared children.
- Applied the same mutability and reference mode checks to calls returning
  references as to explicit borrows. Ten new Rust and Parcel comparison cases
  passed, including same-target conflicts, branch joins and loop back edges.
- Reproduced the false conflict on the previous self-hosted compiler. Both new
  native tests passed on the Rust seed. Workflow lint, shell checks, bootstrap
  lint and all 152 workspace tests passed after the fixes. LLVM verification
  is limited to x86-64 Linux. Other LLVM targets remain untested.
- Rebuilt both self-hosted compilers and verified their checksums. CLI and LLVM
  smoke checks passed. LLVM passed all 130 Parcel tests across 19 suites.
- Added `--self-hosted` to the ownership model for the Parcel CLI's stdout
  diagnostics. It checks E0382 and the first invalid access's exact byte range.
  The Rust seed retains its stderr binding-name check. All three compilers
  matched 522 native traces and rejected 207 invalid sequences.

## Self-hosted tools, reference assignment and incremental LLVM builds

- Implemented `doc`, `emit` and `bench` in the Parcel CLI for explicit files
  and package entries. Added [command checks](../tools/bootstrap/tooling.sh)
  for HTML escaping, visibility, stage diagnostics and benchmark failures.
  The Cranelift bridge prints verified functions before code generation.
  The LLVM compiler prints the shared instruction text it translates.
- Preserved the old loan until the right-hand side of a reference assignment
  finishes. The Rust seed already enforced this. Added nine comparison cases
  covering reborrows, moves, joins and loops, plus a native mutation test.
- Added [LLVM caching](../compiler/llvm/cache.cpp) for fresh executables and
  partitioned dev objects. Release builds retain whole-module optimization.
  The compiler build now needs matching LLVM headers and a C++17 compiler.
- Added a [release bootstrap](SELF_HOSTING.md#llvm-bootstrap) for LLVM on
  x86-64 Linux. The pinned release includes its own Cranelift bridge. Keep the
  Rust seed for independent source builds and Cranelift for the existing
  distribution, backend comparisons and reproducibility checks.
- Bootstrap lint, all 152 workspace tests, documentation link checks and
  whitespace checks passed. Both self-hosted compilers passed their checks,
  printed `35`, passed 131 tests across 19 individual suites and matched
  522 native traces with 207 invalid sequences rejected. The Rust seed
  matched the same sequence model. The packaged launcher passed the new
  command checks in a separate directory.
- An LLVM edit to one imported function recompiled one and reused 15.
  Checked fresh dev and release builds, changed debug lines, corrupted
  artifacts, failed links and cache bypass. Verified both BUILD manifests.
- The first release build exposed duplicate allocator imports in the old
  compiler. Using a paired libc allocation for the benchmark path resolved
  it. The checksum-verified bootstrap-0.1.0 archive built LLVM in a separate
  output directory without invoking Cargo. Its final compiler matched the
  local LLVM self-build byte for byte. Other host platforms remain untested.

## Parcel 0.2.0 preparation

- Both compilers check signatures on local borrowed closure literals while
  preserving the concrete environment. Added lifetime rules, native examples,
  MIR tests and cross-compiler acceptance and rejection cases.
- Replaced the Nix development shell with Docker. Added native seed archive
  builds for Linux ARM64, macOS ARM64 and Intel, and Windows x86-64.
  Self-hosted distribution remains Linux x86-64.
- Baseline lint and 152 workspace tests passed. Updated lint, whitespace
  checks and 36 self-hosted MIR tests passed. Full integration and native
  release checks pending. Docker is unavailable on the development host.

### Native verification and Linux ARM64 linking

- Lint and all 153 workspace tests passed. The rebuilt x86-64 Linux compiler
  printed 35, passed CLI checks and 133 tests across 19 suites, and matched
  522 ownership traces with 207 invalid sequences rejected. Verified the
  compiler manifest and ran the scoped closure example from the spec.
- Docker LLVM bootstrap and all five package builds passed on GitHub Actions.
  The broader Ubuntu ARM64 test exposed a GNU ld crash while linking the
  semantic checker. Selected LLD for Linux AArch64 final links and added it
  to the runner setup and installation requirements. Rechecking native CI.

### Standalone native packages

- The Linux ARM64 native suite and archive passed after selecting LLD.
  The workspace rerun passed all 153 tests and documentation links checked out.
- Added host runtime templates, in-process COFF, ELF and Mach-O relocation,
  ASLR fixups and ad hoc Mach-O signing for standalone seed packages. Added
  a separate x86-64 Linux seed archive. Packaging tests clear compiler
  settings and remove developer tools from PATH before compiling programs.
- Lint passed. Native verification is in progress. Custom native libraries
  and C shims still need the external driver. The self-hosted Linux archive
  retains its existing linker.

### ELF runtime labels

- Windows x86-64 and Apple silicon standalone archive tests passed with
  developer tools removed from PATH. Both Linux runs exposed an assembly
  label with ELF type STT_NOTYPE. Accept global symbols backed by a section,
  including these labels. The corrected linker produced an x86-64 executable
  that printed 35 with an empty PATH. Rechecking packages on native runners.
