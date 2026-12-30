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

the language is built on top of the cranelift framework + logos 

