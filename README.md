# Keldro

A simple programming language 

> [!WARNING]
> Keldro is in the very early stages of development, do not use it for production code for now.

Keldro is a programming language, with the fundamentals of rust with the following new features:

- Proof checker: 
    ```
        @bake(std.compile)

        declare main() {
            var hi = 0
            proof {hi != 0} incorrect { compile.prevent () }
            -- ^prevents compiling

            return hi
        }
    ```

## Building the compiler

The Rust seed uses Logos and Chumsky. The Keldro compiler has its own frontend, ownership checker, MIR, native lowering and linker driver. Both use Cranelift. See the [language specification](keldro/docs/SPEC.md) and [isolated bootstrap procedure](keldro/docs/SELF_HOSTING.md#isolated-bootstrap).

On x86-64 Linux, run the following from the repository root with a fresh output directory.

```sh
nix develop ./nix
cd keldro
bash bootstrap/tools/bootstrap.sh target/abc-01
```

