# The name Parcel

The language, compiler and `parcel` command are named Parcel. Source files
use the `.parcel` extension, which states the language plainly in imports,
editor associations and search results. Markdown files keep `.md`.

The package manifest is `package.parcel`. It shares the source extension but
has its own syntax, so compilers and editors never treat it as a module.

## Known collision

[Parcel](https://parceljs.org) is an established JavaScript build tool that
also installs a `parcel` command and writes a `.parcel-cache` directory. Both
can be installed on one machine, where `PATH` order decides which command
runs. The Linux installer refuses to replace an unrelated `parcel` at its
link location. Avoid sharing a build output directory between the two tools.
No trademark or uniqueness clearance has been done for this name.
