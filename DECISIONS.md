# Decisions

One line per choice, with the reason.

## Setup

- Toolchain check: built a throwaway crate (tree-sitter 0.27.3, tree-sitter-python 0.25, tree-sitter-javascript 0.25, tree-sitter-typescript 0.23) in the session scratch folder, ran it, then deleted it. Reason: proves cargo, the MSVC linker and the C compiler work without touching the project.
- `fixtures/** -text` in `.gitattributes`. Reason: this machine has `core.autocrlf=true`, which would rewrite the CRLF fixtures on commit.
- Scratch work inside the project goes in `.work/` (git-ignored). Reason: the brief allows changes only inside the project folder.
